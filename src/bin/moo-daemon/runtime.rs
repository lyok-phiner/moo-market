use std::{sync::Arc, time::Duration};

use moo::{
    daemon::{
        cleanup_socket_path, load_persisted_subscriptions_for_startup,
        run_basic_quote_unsub_drain_loop, run_kline_unsub_drain_loop,
        run_order_book_unsub_drain_loop, run_ticker_unsub_drain_loop,
        run_timeline_unsub_drain_loop,
    },
    load_app_config, DaemonRuntimeConfig, DaemonService, IpcServer, IpcServerConfig, MooClient,
    MooConfig, MooError, Security,
};

use super::support::{init_logging, shutdown_signal};

pub struct DaemonStartup {
    opend_config: MooConfig,
    runtime_config: DaemonRuntimeConfig,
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

        tracing::info!(
            process_id = std::process::id(),
            build_commit = option_env!("MOO_BUILD_COMMIT").unwrap_or("unknown"),
            build_timestamp = option_env!("MOO_BUILD_TIMESTAMP").unwrap_or("unknown"),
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

        let client = Arc::new(
            MooClient::connect(opend_config.clone())
                .await
                .map_err(|err| {
                    MooError::ConnectFailed(format!(
                        "failed to connect OpenD at {}: {err}",
                        opend_config.address()
                    ))
                })?,
        );
        let init = client.init_connect().await?;
        tracing::info!(
            server_version = ?init.server_version,
            login_user_id = ?init.login_user_id,
            conn_id = ?init.conn_id,
            raw_proto_version = ?init.raw_proto_version,
            "OpenD InitConnect completed"
        );

        let service = Arc::new(DaemonService::with_quote_client_and_timeline_unsub_delay(
            client.clone(),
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

        let custom_groups = client
            .get_watchlist_groups(moo::WatchlistGroupFilter::Custom)
            .await?
            .groups;
        let resolved_group = moo::daemon::resolve_watchlist_target_group(
            &custom_groups,
            runtime_config.watchlist_group.as_ref(),
        )?;
        tracing::info!(
            watchlist_group = resolved_group.name.as_str(),
            resolution_source = ?resolved_group.source,
            custom_group_count = resolved_group.custom_group_count,
            "Watchlist target group resolved"
        );
        service
            .set_watchlist_group_config(runtime_config.watchlist_group.clone())
            .await;
        service
            .set_watchlist_group(Some(resolved_group.name.clone()))
            .await;
        // Set diagnostic override flags from daemon config for status visibility.
        service
            .set_diagnostics(moo::daemon::DaemonDiagnosticsStatus {
                process_id: std::process::id(),
                build_commit: option_env!("MOO_BUILD_COMMIT").unwrap_or("unknown").into(),
                build_timestamp: option_env!("MOO_BUILD_TIMESTAMP")
                    .unwrap_or("unknown")
                    .into(),
                ipc_socket_path: runtime_config.ipc_socket_path.display().to_string(),
                opend_host: opend_config.opend_host.clone(),
                opend_port: opend_config.opend_port,
                configured_watchlist_group: Some(resolved_group.name.clone()),
                config_path: moo::config::resolve_config_path()?
                    .map(|path| path.display().to_string()),
                startup_feed_force_fail: runtime_config.startup_feed_force_fail,
                core_symbols: core_symbols.clone(),
                watchlist_group_configured: runtime_config.watchlist_group.is_some(),
            })
            .await;

        // Load persisted subscription intent (works for all bootstrap modes)
        let persisted_candidates: Vec<moo::Security> = {
            let persisted = match load_persisted_subscriptions_for_startup(
                &runtime_config.subscription_state_path,
            ) {
                Ok(p) => p,
                Err(err) => {
                    tracing::warn!(
                        error = %err,
                        "failed to load persisted subscriptions; continuing without them"
                    );
                    Vec::new()
                }
            };
            if persisted.is_empty() {
                vec![]
            } else {
                tracing::info!(
                    count = persisted.len(),
                    "loaded persisted subscription intent"
                );
                persisted.into_iter().map(|ps| ps.security).collect()
            }
        };

        if matches!(
            runtime_config.bootstrap_source,
            moo::BootstrapSource::Watchlist
        ) {
            match service
                .refresh_watchlist_only(
                    &runtime_config.watchlist_groups,
                    runtime_config.watchlist_max_groups,
                    runtime_config.watchlist_bootstrap_mode.clone(),
                )
                .await
            {
                Ok(snapshot) => {
                    tracing::info!(
                        source = ?snapshot.source,
                        load_status = ?snapshot.load_status,
                        groups = snapshot.groups.len(),
                        items = snapshot.items.len(),
                        ignored = snapshot.ignored_for_subscription.len(),
                        warnings = snapshot.warnings.len(),
                        "watchlist bootstrap completed"
                    );
                }
                Err(err) => {
                    tracing::warn!(
                        error = %err,
                        "watchlist bootstrap failed; continuing with empty watchlist"
                    );
                }
            }
        }

        // Every startup subscription requires this readiness handle.
        let push_routers = service
            .start_push_routers()
            .await
            .ok_or_else(|| MooError::Internal("push routers already started".into()))?;

        match service
            .startup_feed_acquisition(&persisted_candidates)
            .await
        {
            Ok(result) => {
                tracing::info!(
                    total = result.total_candidates,
                    watchlist = result.watchlist_candidates,
                    restored = result.restored_candidates,
                    open = result.open,
                    closed = result.closed,
                    unknown = result.unknown,
                    fallback = result.fallback,
                    subscribed = result.subscribed,
                    skipped = result.skipped,
                    "Startup feed acquisition completed"
                );
                if runtime_config.startup_feed_force_fail {
                    tracing::warn!(
                    "MOO_STARTUP_FEED_FORCE_FAIL is set (diagnostic only); overwriting startup feed status with Failed"
                );
                    service
                        .set_startup_feed_failed(
                            moo::daemon::service::StartupFeedFailureKind::DiagnosticForceFail,
                            "diagnostic force fail (MOO_STARTUP_FEED_FORCE_FAIL)".into(),
                        )
                        .await;
                }
            }
            Err(err) => {
                tracing::warn!(
                    error = %err,
                    "startup feed acquisition failed; continuing without market-state filtering"
                );
                service
                    .set_startup_feed_failed(
                        moo::daemon::service::StartupFeedFailureKind::RuntimeError,
                        err.to_string(),
                    )
                    .await;
            }
        }

        let core_symbol_count = service.register_core_symbols(&core_symbols).await?;
        tracing::info!(
            core_symbol_count,
            "core_symbols registered through Live-First BasicQuote path"
        );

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
        cleanup_socket_path(&socket_path)?;
        tracing::info!(socket_path = %socket_path.display(), "IPC socket cleaned up");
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
