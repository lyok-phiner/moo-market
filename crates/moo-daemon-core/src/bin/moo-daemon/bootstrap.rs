use std::time::Duration;

use moo::Security;
use moo_daemon_core::daemon::{DaemonRuntimeConfig, DaemonService};

pub(super) async fn run_generation_bootstrap(
    service: &DaemonService,
    runtime_config: &DaemonRuntimeConfig,
    core_symbols: &[Security],
    generation: u64,
) {
    run_step("subscription_restore", generation, 1, || async {
        service
            .restore_current_subscriptions_after_reconnect()
            .await
            .map(|_| ())
    })
    .await;

    let watchlist_ready = retry_step("watchlist", generation, || async {
        let resolved = service.reresolve_watchlist_group().await?;
        tracing::info!(
            generation,
            group_name = resolved.name.as_str(),
            custom_group_count = resolved.custom_group_count,
            "configured Watchlist group resolved"
        );
        let membership = service
            .get_watchlist_securities_from_opend(resolved.name.clone())
            .await?;
        let current = service.watchlist_membership_publication().await;
        service
            .commit_configured_watchlist_membership(
                current.version,
                resolved.name.clone(),
                membership
                    .securities
                    .iter()
                    .map(|item| item.security.clone())
                    .collect(),
                generation,
                moo_daemon_core::daemon::watchlist_version::WatchlistPublicationSource::Bootstrap,
            )
            .await?;
        if matches!(
            runtime_config.bootstrap_source,
            moo_daemon_core::daemon::BootstrapSource::Watchlist
        ) {
            let snapshot = service
                .refresh_watchlist_only(
                    &runtime_config.watchlist_groups,
                    runtime_config.watchlist_max_groups,
                    runtime_config.watchlist_bootstrap_mode.clone(),
                )
                .await?;
            tracing::info!(
                generation,
                member_count = snapshot.items.len(),
                load_status = ?snapshot.load_status,
                "watchlist bootstrap populated"
            );
        }
        Ok(())
    })
    .await;

    retry_required_step("etf_group_quote", generation, || async {
        service
            .bootstrap_etf_remote_group(&runtime_config.etf_group_name)
            .await
            .map(|_| ())
    })
    .await;

    let persisted = moo_daemon_core::daemon::load_persisted_subscriptions_for_startup(
        &runtime_config.subscription_state_path,
    )
    .unwrap_or_default();
    let persisted_candidates: Vec<_> = persisted.into_iter().map(|value| value.security).collect();
    retry_step("startup_feeds", generation, || async {
        service
            .startup_feed_acquisition(&persisted_candidates)
            .await
            .map(|_| ())
    })
    .await;

    retry_step("core_symbols", generation, || async {
        service
            .register_core_symbols(core_symbols)
            .await
            .map(|_| ())
    })
    .await;

    if !watchlist_ready {
        tracing::warn!(
            generation,
            "watchlist remains unavailable after bounded bootstrap retries"
        );
    }
}

async fn retry_required_step<F, Fut>(name: &'static str, generation: u64, mut operation: F)
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<(), moo::MooError>>,
{
    while !retry_step(name, generation, &mut operation).await {
        tracing::error!(
            bootstrap_step = name,
            generation,
            "required bootstrap source not ready"
        );
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
}

async fn retry_step<F, Fut>(name: &'static str, generation: u64, mut operation: F) -> bool
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<(), moo::MooError>>,
{
    const DELAYS: [Duration; 5] = [
        Duration::ZERO,
        Duration::from_millis(500),
        Duration::from_secs(1),
        Duration::from_secs(2),
        Duration::from_secs(5),
    ];
    for (index, delay) in DELAYS.into_iter().enumerate() {
        if !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
        let attempt = index as u32 + 1;
        if run_step(name, generation, attempt, &mut operation).await {
            return true;
        }
    }
    false
}

async fn run_step<F, Fut>(name: &'static str, generation: u64, attempt: u32, operation: F) -> bool
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = Result<(), moo::MooError>>,
{
    let started = std::time::Instant::now();
    tracing::info!(
        bootstrap_step = name,
        generation,
        attempt,
        state = "running",
        "OpenD generation bootstrap step started"
    );
    match operation().await {
        Ok(()) => {
            tracing::info!(
                bootstrap_step = name,
                generation,
                attempt,
                state = "ready",
                duration_ms = started.elapsed().as_millis(),
                "OpenD generation bootstrap step completed"
            );
            true
        }
        Err(error) => {
            tracing::warn!(bootstrap_step = name, generation, attempt, state = "failed", duration_ms = started.elapsed().as_millis(), error = %error, "OpenD generation bootstrap step failed");
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };

    #[tokio::test(start_paused = true)]
    async fn transient_step_retries_without_real_sleep() {
        let attempts = Arc::new(AtomicUsize::new(0));
        let value = Arc::clone(&attempts);
        let task = tokio::spawn(async move {
            retry_step("test", 1, || {
                let value = Arc::clone(&value);
                async move {
                    if value.fetch_add(1, Ordering::SeqCst) < 2 {
                        Err(moo::MooError::OpendUnavailable)
                    } else {
                        Ok(())
                    }
                }
            })
            .await
        });
        tokio::time::advance(Duration::from_secs(2)).await;
        assert!(task.await.unwrap());
        assert_eq!(attempts.load(Ordering::SeqCst), 3);
    }
}
