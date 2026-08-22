use std::{sync::Arc, time::Duration};

use moo::{MooClient, MooConfig, Security};
use moo_daemon_core::daemon::{
    bounded_error, retry_delay_with_jitter, OpenDConnectionState, OpenDConnectionStatus,
    SupervisedOpendClient,
};
use moo_daemon_core::daemon::{DaemonRuntimeConfig, DaemonService};

use super::bootstrap::run_generation_bootstrap;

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
        let attempt_started = std::time::Instant::now();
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
            // R3M-006: invalidate Rolling 3-Minute history BEFORE the new
            // generation's client is installed, so no new-generation Basic
            // Quote can ever be processed against pre-gap history. Exactly
            // once per distinct generation (tracked daemon-side).
            let rolling_invalidated = service
                .invalidate_rolling_3m_for_generation(generation)
                .await;
            tracing::info!(
                generation,
                rolling_invalidated,
                "R3M rolling continuity policy applied"
            );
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
                connect_duration_ms = attempt_started.elapsed().as_millis(),
                "OpenD connection established"
            );
            // Shutdown-aware bootstrap: the generation bootstrap retries with
            // sleeps that do not observe the shutdown watch; a permanently
            // rate-limited or unavailable source would otherwise block graceful
            // shutdown until the stop timeout. Interrupt it here instead.
            tokio::select! {
                _ = shutdown.changed() => {
                    tracing::info!(generation, "shutdown interrupted generation bootstrap");
                    return;
                }
                () = async {
                    run_generation_bootstrap(&service, &runtime_config, &core_symbols, generation)
                        .await;
                    service.recover_timeline_after_generation().await;
                } => {}
            }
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
        let delay = retry_delay_with_jitter(initial, maximum, attempt, generation);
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
