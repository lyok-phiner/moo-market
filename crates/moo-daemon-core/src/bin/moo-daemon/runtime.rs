use std::{sync::Arc, time::Duration};

use moo::{load_app_config, MooConfig, MooError, Security};
use moo_daemon_core::daemon::{
    cleanup_socket_path, run_basic_quote_unsub_drain_loop, run_kline_unsub_drain_loop,
    run_order_book_unsub_drain_loop, run_ticker_unsub_drain_loop, run_timeline_unsub_drain_loop,
    OpenDConnectionState, OpenDConnectionStatus, SupervisedOpendClient,
};
use moo_daemon_core::daemon::{DaemonRuntimeConfig, DaemonService};
use moo_daemon_core::ipc::{IpcServer, IpcServerConfig};

use super::{
    state::RunState,
    supervisor::run_opend_supervisor,
    support::{init_logging, shutdown_signal},
};

pub struct DaemonStartup {
    pub(crate) opend_config: MooConfig,
    pub(crate) runtime_config: DaemonRuntimeConfig,
    core_symbols: Vec<Security>,
}

impl DaemonStartup {
    pub fn resolve() -> Result<Self, MooError> {
        let app_config = load_app_config()?;
        let opend_config = MooConfig {
            opend_host: app_config.daemon.opend_host.clone(),
            opend_port: app_config.daemon.opend_port,
            connect_timeout_ms: app_config.daemon.connect_timeout_ms,
            request_timeout_ms: app_config.daemon.request_timeout_ms,
        };
        let mut runtime_config = DaemonRuntimeConfig::from_env()?;
        if let Some(group) = app_config.daemon.watchlist_group.as_deref() {
            runtime_config.watchlist_group =
                Some(moo::WatchlistGroupName::new(group).map_err(|_| {
                    MooError::InvalidConfig("daemon.watchlist_group is not valid".into())
                })?);
        }
        runtime_config.ipc_socket_path = app_config.daemon.ipc_socket_path.clone();
        runtime_config.subscription_state_path = app_config.daemon.subscription_state_path.clone();
        runtime_config.log_level = app_config.daemon.log_level.clone();
        init_logging(&runtime_config.log_level)?;
        let core_symbols = app_config.core_symbols_securities();
        Ok(Self {
            opend_config,
            runtime_config,
            core_symbols,
        })
    }
}

impl DaemonStartup {
    pub async fn run(self) -> Result<(), MooError> {
        let Self {
            opend_config,
            runtime_config,
            core_symbols,
        } = self;

        // Diagnostic/test hook: delay startup before binding the IPC socket so
        // lifecycle timeout and partial-state cleanup paths are deterministic.
        if let Ok(ms) = std::env::var("MOO_DAEMON_STARTUP_DELAY_MS") {
            if let Ok(ms) = ms.parse::<u64>() {
                tokio::time::sleep(Duration::from_millis(ms)).await;
            }
        }

        // S10: the daemon process owns lock, PID identity, and startup status.
        let lifecycle = RunState::acquire(
            &runtime_config.ipc_socket_path.display().to_string(),
            &moo_daemon_core::daemon::resolve_log_path()
                .display()
                .to_string(),
        )?;
        tracing::info!(
            pid = lifecycle.identity.pid,
            runtime_dir = %lifecycle.paths.runtime_dir.display(),
            "daemon runtime state acquired"
        );

        tracing::info!(
            process_id = std::process::id(),
            package_version = moo::release::BUILD_IDENTITY.package_version,
            build_commit = moo::release::BUILD_IDENTITY.build_commit,
            build_timestamp = moo::release::BUILD_IDENTITY.build_timestamp,
            build_rustc = moo::release::BUILD_IDENTITY.rustc_version,
            build_target = moo::release::BUILD_IDENTITY.target_triple,
            "moo daemon starting"
        );
        tracing::info!(
            opend_host = %opend_config.opend_host,
            opend_port = opend_config.opend_port,
            ipc_socket_path = %runtime_config.ipc_socket_path.display(),
            subscription_state_path = %runtime_config.subscription_state_path.display(),
            bootstrap_source = ?runtime_config.bootstrap_source,
            watchlist_bootstrap_mode = ?runtime_config.watchlist_bootstrap_mode,
            watchlist_groups = ?runtime_config.watchlist_groups,
            watchlist_max_groups = runtime_config.watchlist_max_groups,
            configured_watchlist_group = ?runtime_config.watchlist_group,
            basic_quote_unsub_delay_ms = runtime_config.basic_quote_unsub_delay_ms,
            basic_quote_unsub_drain_interval_ms = runtime_config.basic_quote_unsub_drain_interval_ms,
            order_book_unsub_delay_ms = runtime_config.order_book_unsub_delay_ms,
            order_book_unsub_drain_interval_ms = runtime_config.order_book_unsub_drain_interval_ms,
            ticker_unsub_delay_ms = runtime_config.ticker_unsub_delay_ms,
            ticker_unsub_drain_interval_ms = runtime_config.ticker_unsub_drain_interval_ms,
            kline_unsub_delay_ms = runtime_config.kline_unsub_delay_ms,
            kline_unsub_drain_interval_ms = runtime_config.kline_unsub_drain_interval_ms,
            timeline_unsub_delay_ms = runtime_config.timeline_unsub_delay_ms,
            timeline_unsub_drain_interval_ms = runtime_config.timeline_unsub_drain_interval_ms,
            startup_feed_force_fail = runtime_config.startup_feed_force_fail,
            core_symbol_count = core_symbols.len(),
            core_symbols = ?core_symbols,
            "daemon configuration loaded"
        );

        let supervised = Arc::new(SupervisedOpendClient::new());
        let service = Arc::new(DaemonService::with_quote_client_and_timeline_unsub_delay(
            supervised.clone(),
            runtime_config.subscription_state_path.clone(),
            Duration::from_secs(60),
            Duration::from_millis(runtime_config.basic_quote_unsub_delay_ms),
            Duration::from_millis(runtime_config.order_book_unsub_delay_ms),
            Duration::from_millis(runtime_config.ticker_unsub_delay_ms),
            Duration::from_millis(runtime_config.kline_unsub_delay_ms),
            Duration::from_millis(runtime_config.timeline_unsub_delay_ms),
        ));
        service
            .configure_watchlist(
                runtime_config.watchlist_groups.clone(),
                runtime_config.watchlist_max_groups,
                runtime_config.watchlist_bootstrap_mode.clone(),
                runtime_config.custom_group_cache_ttl_ms,
            )
            .await;

        service
            .set_watchlist_group_config(runtime_config.watchlist_group.clone())
            .await;
        // Set diagnostic override flags from daemon config for status visibility.
        service
            .set_diagnostics(moo_daemon_core::daemon::DaemonDiagnosticsStatus {
                process_id: std::process::id(),
                build_commit: moo::release::BUILD_IDENTITY.build_commit.into(),
                build_timestamp: moo::release::BUILD_IDENTITY.build_timestamp.into(),
                hello: moo_daemon_core::daemon::DaemonHello {
                    protocol_major: 1,
                    protocol_minor: 0,
                    schema_versions: vec!["ipc-v1".into(), "timeline-v2".into()],
                    capabilities: vec![
                        "timeline-snapshot-replay".into(),
                        "selected-symbol-rs-benchmark-policy".into(),
                        "cumulative-rs-v2".into(),
                        "subscription-lease-semantics".into(),
                    ],
                    build_version: moo::release::BUILD_IDENTITY.package_version.into(),
                    build_commit: moo::release::BUILD_IDENTITY.build_commit.into(),
                    build_timestamp: moo::release::BUILD_IDENTITY.build_timestamp.into(),
                    build_identity: moo::release::version_line("moo-daemon"),
                },
                ipc_socket_path: runtime_config.ipc_socket_path.display().to_string(),
                opend_host: opend_config.opend_host.clone(),
                opend_port: opend_config.opend_port,
                configured_watchlist_group: runtime_config.watchlist_group.clone(),
                config_path: moo::config::resolve_config_path()?
                    .map(|path| path.display().to_string()),
                startup_feed_force_fail: runtime_config.startup_feed_force_fail,
                core_symbols: core_symbols.clone(),
                watchlist_group_configured: runtime_config.watchlist_group.is_some(),
            })
            .await;

        let push_routers = service
            .start_push_routers()
            .await
            .ok_or_else(|| MooError::Internal("push routers already started".into()))?;

        let (basic_quote_unsub_shutdown_tx, basic_quote_unsub_shutdown_rx) =
            tokio::sync::watch::channel(false);
        let basic_quote_unsub_task = tokio::spawn(run_basic_quote_unsub_drain_loop(
            Arc::clone(&service),
            Duration::from_millis(runtime_config.basic_quote_unsub_drain_interval_ms),
            basic_quote_unsub_shutdown_rx,
        ));
        tracing::info!(
            interval_ms = runtime_config.basic_quote_unsub_drain_interval_ms,
            "BasicQuote delayed unsubscribe drain loop started"
        );

        let (order_book_unsub_shutdown_tx, order_book_unsub_shutdown_rx) =
            tokio::sync::watch::channel(false);
        let order_book_unsub_task = tokio::spawn(run_order_book_unsub_drain_loop(
            Arc::clone(&service),
            Duration::from_millis(runtime_config.order_book_unsub_drain_interval_ms),
            order_book_unsub_shutdown_rx,
        ));
        tracing::info!(
            interval_ms = runtime_config.order_book_unsub_drain_interval_ms,
            "OrderBook delayed unsubscribe drain loop started"
        );

        let (ticker_unsub_shutdown_tx, ticker_unsub_shutdown_rx) =
            tokio::sync::watch::channel(false);
        let ticker_unsub_task = tokio::spawn(run_ticker_unsub_drain_loop(
            Arc::clone(&service),
            Duration::from_millis(runtime_config.ticker_unsub_drain_interval_ms),
            ticker_unsub_shutdown_rx,
        ));
        tracing::info!(
            interval_ms = runtime_config.ticker_unsub_drain_interval_ms,
            "Ticker delayed unsubscribe drain loop started"
        );

        let (kline_unsub_shutdown_tx, kline_unsub_shutdown_rx) = tokio::sync::watch::channel(false);
        let kline_unsub_task = tokio::spawn(run_kline_unsub_drain_loop(
            Arc::clone(&service),
            Duration::from_millis(runtime_config.kline_unsub_drain_interval_ms),
            kline_unsub_shutdown_rx,
        ));
        tracing::info!(
            interval_ms = runtime_config.kline_unsub_drain_interval_ms,
            "Kline delayed unsubscribe drain loop started"
        );

        let (timeline_unsub_shutdown_tx, timeline_unsub_shutdown_rx) =
            tokio::sync::watch::channel(false);
        let timeline_unsub_task = tokio::spawn(run_timeline_unsub_drain_loop(
            Arc::clone(&service),
            Duration::from_millis(runtime_config.timeline_unsub_drain_interval_ms),
            timeline_unsub_shutdown_rx,
        ));
        tracing::info!(
            interval_ms = runtime_config.timeline_unsub_drain_interval_ms,
            "Timeline delayed unsubscribe drain loop started"
        );

        let server = IpcServer::new(
            Arc::clone(&service),
            IpcServerConfig {
                socket_path: runtime_config.ipc_socket_path.clone(),
            },
        );
        let socket_path = runtime_config.ipc_socket_path.clone();
        let mut server_task = tokio::spawn(async move { server.run().await });

        // S10 readiness: mark startup-status ready once the real IPC socket is
        // probeable, bounded to 10s. This is not a sleep-based readiness.
        let readiness_handle = lifecycle.handle();
        let ready_socket = runtime_config.ipc_socket_path.clone();
        let readiness_task = tokio::spawn(async move {
            for _ in 0..200 {
                if tokio::net::UnixStream::connect(&ready_socket).await.is_ok() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            let _ = readiness_handle.mark_ready("connecting");
        });
        let replay_task = std::env::var("MOO_REPLAY_JSONL").ok().map(|path| {
            let service = Arc::clone(&service);
            tokio::spawn(async move {
                // Allow the normal TUI startup to acquire keyed baselines and
                // leases before replay packets enter the production fanout path.
                tokio::time::sleep(Duration::from_secs(20)).await;
                match moo_daemon_core::daemon::replay::replay_jsonl(&service, &path).await {
                    Ok(count) => {
                        tracing::info!(path = %path, packets = count, "Timeline replay completed")
                    }
                    Err(error) => {
                        tracing::error!(path = %path, error = %error, "Timeline replay failed")
                    }
                }
            })
        });
        let (supervisor_shutdown_tx, supervisor_shutdown_rx) = tokio::sync::watch::channel(false);
        let supervisor_task = tokio::spawn(run_opend_supervisor(
            Arc::clone(&service),
            supervised,
            opend_config,
            runtime_config.clone(),
            core_symbols,
            supervisor_shutdown_rx,
        ));

        tokio::select! {
            signal = shutdown_signal() => {
                signal?;
                tracing::info!("termination signal received");
                server_task.abort();
            }
            result = &mut server_task => {
                match result {
                    Ok(Ok(())) => tracing::info!("IPC server exited"),
                    Ok(Err(err)) => return Err(err),
                    Err(err) if err.is_cancelled() => tracing::info!("IPC server task cancelled"),
                    Err(err) => return Err(MooError::Internal(format!("IPC server task failed: {err}"))),
                }
            }
        }

        tracing::info!("shutdown started");
        service
            .set_opend_status(OpenDConnectionStatus {
                state: OpenDConnectionState::ShuttingDown,
                generation: service.opend_status().await.generation,
            })
            .await;
        let _ = supervisor_shutdown_tx.send(true);
        let _ = supervisor_task.await;
        if let Some(task) = replay_task {
            task.abort();
            let _ = task.await;
        }
        push_routers.stop().await;
        tracing::info!("OpenD push routers stopped");
        stop_drain_task(
            "BasicQuote",
            basic_quote_unsub_shutdown_tx,
            basic_quote_unsub_task,
        )
        .await;
        stop_drain_task(
            "OrderBook",
            order_book_unsub_shutdown_tx,
            order_book_unsub_task,
        )
        .await;
        stop_drain_task("Ticker", ticker_unsub_shutdown_tx, ticker_unsub_task).await;
        stop_drain_task("Kline", kline_unsub_shutdown_tx, kline_unsub_task).await;
        stop_drain_task("Timeline", timeline_unsub_shutdown_tx, timeline_unsub_task).await;
        service.persist_current_subscriptions().await?;
        tracing::info!(status = ?service.status().await, "subscription state persisted");
        // Diagnostic/test hook: hold shutdown so stop-timeout behavior is
        // deterministic in tests; normal operation has no delay.
        if let Ok(ms) = std::env::var("MOO_DAEMON_SHUTDOWN_DELAY_MS") {
            if let Ok(ms) = ms.parse::<u64>() {
                tokio::time::sleep(Duration::from_millis(ms)).await;
            }
        }
        cleanup_socket_path(&socket_path)?;
        tracing::info!(socket_path = %socket_path.display(), "IPC socket cleaned up");
        readiness_task.abort();
        let _ = readiness_task.await;
        lifecycle.cleanup();
        tracing::info!("daemon runtime state cleaned up");
        tokio::time::sleep(Duration::from_millis(50)).await;
        tracing::info!("shutdown complete");
        Ok(())
    }
}

async fn stop_drain_task(
    name: &str,
    shutdown: tokio::sync::watch::Sender<bool>,
    mut task: tokio::task::JoinHandle<()>,
) {
    let _ = shutdown.send(true);
    match tokio::time::timeout(Duration::from_secs(1), &mut task).await {
        Ok(Ok(())) => tracing::info!(task = name, "delayed unsubscribe drain loop stopped"),
        Ok(Err(err)) if err.is_cancelled() => {
            tracing::info!(task = name, "delayed unsubscribe drain loop cancelled")
        }
        Ok(Err(err)) => {
            tracing::warn!(task = name, error = %err, "delayed unsubscribe drain loop failed")
        }
        Err(_) => {
            task.abort();
            tracing::warn!(
                task = name,
                "delayed unsubscribe drain loop did not stop in time; aborted"
            );
        }
    }
}
