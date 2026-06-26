use std::{sync::Arc, time::Duration};

use moo::{
    daemon::{
        cleanup_socket_path, load_persisted_subscriptions_for_startup,
        run_basic_quote_unsub_drain_loop, run_kline_unsub_drain_loop,
        run_order_book_unsub_drain_loop, run_ticker_unsub_drain_loop,
        run_timeline_unsub_drain_loop,
    },
    DaemonRuntimeConfig, DaemonService, IpcServer, IpcServerConfig, MooClient, MooConfig, MooError,
};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt, EnvFilter};

#[tokio::main]
async fn main() {
    if let Err(err) = run().await {
        eprintln!("moo-daemon failed: {err}");
        std::process::exit(1);
    }
}

async fn run() -> Result<(), MooError> {
    let opend_config = MooConfig::from_env()?;
    let runtime_config = DaemonRuntimeConfig::from_env()?;
    init_logging(&runtime_config.log_level)?;

    tracing::info!("moo daemon starting");
    tracing::info!(
        opend_host = %opend_config.opend_host,
        opend_port = opend_config.opend_port,
        ipc_socket_path = %runtime_config.ipc_socket_path.display(),
        subscription_state_path = %runtime_config.subscription_state_path.display(),
        bootstrap_source = ?runtime_config.bootstrap_source,
        watchlist_bootstrap_mode = ?runtime_config.watchlist_bootstrap_mode,
        watchlist_groups = ?runtime_config.watchlist_groups,
        watchlist_max_groups = runtime_config.watchlist_max_groups,
        enable_watchlist_write = runtime_config.enable_watchlist_write,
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
            runtime_config.enable_watchlist_write,
            runtime_config.watchlist_bootstrap_mode.clone(),
            runtime_config.custom_group_cache_ttl_ms,
        )
        .await;

    // Set diagnostic override flags from daemon config for status visibility.
    service
        .set_diagnostics(moo::daemon::DaemonDiagnosticsStatus {
            startup_feed_force_fail: runtime_config.startup_feed_force_fail,
        })
        .await;

    // Load persisted subscription intent (works for all bootstrap modes)
    let persisted_candidates: Vec<moo::Security> = {
        let persisted =
            match load_persisted_subscriptions_for_startup(&runtime_config.subscription_state_path)
            {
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

    // Step 1: Refresh watchlist (Watchlist mode) or load nothing (State/None mode)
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

    // Step 2: Market-state-driven feed acquisition with combined candidates
    // (watchlist snapshot + persisted subscription intent)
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
            // Diagnostic force-fail: overwrite Success with Failed for runtime verification.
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

    service.start_push_router();
    tracing::info!("L4 push router started");

    let (basic_quote_unsub_shutdown_tx, basic_quote_unsub_shutdown_rx) =
        tokio::sync::watch::channel(false);
    let mut basic_quote_unsub_task = tokio::spawn(run_basic_quote_unsub_drain_loop(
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
    let mut order_book_unsub_task = tokio::spawn(run_order_book_unsub_drain_loop(
        Arc::clone(&service),
        Duration::from_millis(runtime_config.order_book_unsub_drain_interval_ms),
        order_book_unsub_shutdown_rx,
    ));
    tracing::info!(
        interval_ms = runtime_config.order_book_unsub_drain_interval_ms,
        "OrderBook delayed unsubscribe drain loop started"
    );

    let (ticker_unsub_shutdown_tx, ticker_unsub_shutdown_rx) = tokio::sync::watch::channel(false);
    let mut ticker_unsub_task = tokio::spawn(run_ticker_unsub_drain_loop(
        Arc::clone(&service),
        Duration::from_millis(runtime_config.ticker_unsub_drain_interval_ms),
        ticker_unsub_shutdown_rx,
    ));
    tracing::info!(
        interval_ms = runtime_config.ticker_unsub_drain_interval_ms,
        "Ticker delayed unsubscribe drain loop started"
    );

    let (kline_unsub_shutdown_tx, kline_unsub_shutdown_rx) = tokio::sync::watch::channel(false);
    let mut kline_unsub_task = tokio::spawn(run_kline_unsub_drain_loop(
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
    let mut timeline_unsub_task = tokio::spawn(run_timeline_unsub_drain_loop(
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
    let _ = basic_quote_unsub_shutdown_tx.send(true);
    match tokio::time::timeout(Duration::from_secs(1), &mut basic_quote_unsub_task).await {
        Ok(Ok(())) => tracing::info!("BasicQuote delayed unsubscribe drain loop stopped"),
        Ok(Err(err)) if err.is_cancelled() => {
            tracing::info!("BasicQuote delayed unsubscribe drain loop cancelled")
        }
        Ok(Err(err)) => {
            tracing::warn!(error = %err, "BasicQuote delayed unsubscribe drain loop failed")
        }
        Err(_) => {
            basic_quote_unsub_task.abort();
            tracing::warn!(
                "BasicQuote delayed unsubscribe drain loop did not stop in time; aborted"
            );
        }
    }
    let _ = order_book_unsub_shutdown_tx.send(true);
    match tokio::time::timeout(Duration::from_secs(1), &mut order_book_unsub_task).await {
        Ok(Ok(())) => tracing::info!("OrderBook delayed unsubscribe drain loop stopped"),
        Ok(Err(err)) if err.is_cancelled() => {
            tracing::info!("OrderBook delayed unsubscribe drain loop cancelled")
        }
        Ok(Err(err)) => {
            tracing::warn!(error = %err, "OrderBook delayed unsubscribe drain loop failed")
        }
        Err(_) => {
            order_book_unsub_task.abort();
            tracing::warn!(
                "OrderBook delayed unsubscribe drain loop did not stop in time; aborted"
            );
        }
    }
    let _ = ticker_unsub_shutdown_tx.send(true);
    match tokio::time::timeout(Duration::from_secs(1), &mut ticker_unsub_task).await {
        Ok(Ok(())) => tracing::info!("Ticker delayed unsubscribe drain loop stopped"),
        Ok(Err(err)) if err.is_cancelled() => {
            tracing::info!("Ticker delayed unsubscribe drain loop cancelled")
        }
        Ok(Err(err)) => {
            tracing::warn!(error = %err, "Ticker delayed unsubscribe drain loop failed")
        }
        Err(_) => {
            ticker_unsub_task.abort();
            tracing::warn!("Ticker delayed unsubscribe drain loop did not stop in time; aborted");
        }
    }
    let _ = kline_unsub_shutdown_tx.send(true);
    match tokio::time::timeout(Duration::from_secs(1), &mut kline_unsub_task).await {
        Ok(Ok(())) => tracing::info!("Kline delayed unsubscribe drain loop stopped"),
        Ok(Err(err)) if err.is_cancelled() => {
            tracing::info!("Kline delayed unsubscribe drain loop cancelled")
        }
        Ok(Err(err)) => {
            tracing::warn!(error = %err, "Kline delayed unsubscribe drain loop failed")
        }
        Err(_) => {
            kline_unsub_task.abort();
            tracing::warn!("Kline delayed unsubscribe drain loop did not stop in time; aborted");
        }
    }
    let _ = timeline_unsub_shutdown_tx.send(true);
    match tokio::time::timeout(Duration::from_secs(1), &mut timeline_unsub_task).await {
        Ok(Ok(())) => tracing::info!("Timeline delayed unsubscribe drain loop stopped"),
        Ok(Err(err)) if err.is_cancelled() => {
            tracing::info!("Timeline delayed unsubscribe drain loop cancelled")
        }
        Ok(Err(err)) => {
            tracing::warn!(error = %err, "Timeline delayed unsubscribe drain loop failed")
        }
        Err(_) => {
            timeline_unsub_task.abort();
            tracing::warn!("Timeline delayed unsubscribe drain loop did not stop in time; aborted");
        }
    }
    service.persist_current_subscriptions().await?;
    tracing::info!(status = ?service.status().await, "subscription state persisted");
    cleanup_socket_path(&socket_path)?;
    tracing::info!(socket_path = %socket_path.display(), "IPC socket cleaned up");
    tokio::time::sleep(Duration::from_millis(50)).await;
    tracing::info!("shutdown complete");
    Ok(())
}

fn init_logging(log_level: &str) -> Result<(), MooError> {
    let filter = EnvFilter::try_new(log_level)
        .map_err(|err| MooError::InvalidConfig(format!("invalid log filter {log_level}: {err}")))?;
    tracing_subscriber::registry()
        .with(filter)
        .with(tracing_subscriber::fmt::layer())
        .try_init()
        .map_err(|err| MooError::Internal(format!("failed to initialize logging: {err}")))
}

async fn shutdown_signal() -> Result<(), MooError> {
    #[cfg(unix)]
    {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .map_err(|err| {
                MooError::Internal(format!("failed to install SIGTERM handler: {err}"))
            })?;
        tokio::select! {
            result = tokio::signal::ctrl_c() => {
                result.map_err(|err| MooError::Internal(format!("failed to wait for ctrl-c: {err}")))?;
            }
            _ = term.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        tokio::signal::ctrl_c()
            .await
            .map_err(|err| MooError::Internal(format!("failed to wait for ctrl-c: {err}")))?;
    }
    Ok(())
}
