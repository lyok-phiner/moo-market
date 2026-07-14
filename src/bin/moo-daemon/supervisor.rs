use std::{sync::Arc, time::Duration};

use moo::{
    daemon::{
        bounded_error, retry_delay, OpenDConnectionState, OpenDConnectionStatus,
        SupervisedOpendClient,
    },
    DaemonRuntimeConfig, DaemonService, MooClient, MooConfig, Security,
};

pub(super) async fn run_opend_supervisor(
    service: Arc<DaemonService>,
    supervised: Arc<SupervisedOpendClient>,
    opend_config: MooConfig,
    runtime_config: DaemonRuntimeConfig,
    core_symbols: Vec<Security>,
    mut shutdown: tokio::sync::watch::Receiver<bool>,
) {
    let initial = Duration::from_millis(
        std::env::var("MOO_OPEND_RETRY_INITIAL_MS")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(1_000),
    );
    let maximum = Duration::from_millis(
        std::env::var("MOO_OPEND_RETRY_MAX_MS")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(30_000),
    );
    let mut attempt = 0_u32;
    let mut generation = 0_u64;
    loop {
        if *shutdown.borrow() {
            tracing::info!("shutdown interrupted OpenD reconnect loop");
            return;
        }
        attempt = attempt.saturating_add(1);
        service
            .set_opend_status(OpenDConnectionStatus {
                state: OpenDConnectionState::Connecting { attempt },
                generation,
            })
            .await;
        tracing::info!(attempt, generation, "OpenD connection attempt started");
        let connected = match MooClient::connect(opend_config.clone()).await {
            Ok(client) => match client.init_connect().await {
                Ok(init) => Some((Arc::new(client), init)),
                Err(error) => {
                    tracing::warn!(attempt, error = %bounded_error(&error), "OpenD InitConnect attempt failed");
                    None
                }
            },
            Err(error) => {
                tracing::warn!(attempt, error = %bounded_error(&error), "OpenD connection attempt failed");
                None
            }
        };
        if let Some((client, init)) = connected {
            generation = generation.saturating_add(1);
            supervised.install(generation, client).await;
            service
                .set_opend_status(OpenDConnectionStatus {
                    state: OpenDConnectionState::Ready {
                        server_version: init.server_version.clone(),
                        protocol_version: init.raw_proto_version,
                        connected_at: std::time::SystemTime::now(),
                    },
                    generation,
                })
                .await;
            tracing::info!(
                generation,
                server_version = ?init.server_version,
                protocol_version = ?init.raw_proto_version,
                "OpenD connection established"
            );
            initialize_connected_runtime(&service, &runtime_config, &core_symbols).await;
            attempt = 0;
            loop {
                tokio::select! {
                    _ = shutdown.changed() => return,
                    _ = tokio::time::sleep(Duration::from_millis(250)) => {}
                }
                let closed = supervised.current_generation().await.is_none_or(
                    |(current_generation, client)| {
                        current_generation != generation || client.is_transport_closed()
                    },
                );
                if closed {
                    supervised.clear_if_generation(generation).await;
                    service
                        .set_opend_status(OpenDConnectionStatus {
                            state: OpenDConnectionState::Disconnected,
                            generation,
                        })
                        .await;
                    tracing::warn!(generation, "OpenD connection lost");
                    break;
                }
            }
            continue;
        }
        let delay = retry_delay(initial, maximum, attempt);
        let retry_at = std::time::SystemTime::now() + delay;
        service
            .set_opend_status(OpenDConnectionStatus {
                state: OpenDConnectionState::Backoff {
                    attempt,
                    retry_at,
                    last_error: "OpenD connection or InitConnect failed".into(),
                },
                generation,
            })
            .await;
        tracing::warn!(
            attempt,
            delay_ms = delay.as_millis(),
            "OpenD retry scheduled"
        );
        tokio::select! {
            _ = shutdown.changed() => return,
            _ = tokio::time::sleep(delay) => {}
        }
    }
}

async fn initialize_connected_runtime(
    service: &DaemonService,
    runtime_config: &DaemonRuntimeConfig,
    core_symbols: &[Security],
) {
    tracing::info!("OpenD subscription restore started");
    if let Err(error) = service
        .restore_current_subscriptions_after_reconnect()
        .await
    {
        tracing::warn!(error = %error, "OpenD subscription restore failed");
    }
    if matches!(
        runtime_config.bootstrap_source,
        moo::BootstrapSource::Watchlist
    ) {
        if let Err(error) = service
            .refresh_watchlist_only(
                &runtime_config.watchlist_groups,
                runtime_config.watchlist_max_groups,
                runtime_config.watchlist_bootstrap_mode.clone(),
            )
            .await
        {
            tracing::warn!(error = %error, "watchlist bootstrap after OpenD connect failed");
        }
    }
    let persisted = moo::daemon::load_persisted_subscriptions_for_startup(
        &runtime_config.subscription_state_path,
    )
    .unwrap_or_default();
    let persisted_candidates: Vec<_> = persisted.into_iter().map(|value| value.security).collect();
    if let Err(error) = service
        .startup_feed_acquisition(&persisted_candidates)
        .await
    {
        tracing::warn!(error = %error, "subscription restore after OpenD connect failed");
    }
    if let Err(error) = service.register_core_symbols(core_symbols).await {
        tracing::warn!(error = %error, "core symbol restore after OpenD connect failed");
    }
}
