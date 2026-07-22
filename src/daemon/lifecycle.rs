use std::{path::Path, sync::Arc, time::Duration};

use tokio::sync::watch;

use crate::{
    daemon::{DaemonService, PersistedSubscription},
    MooError, Security, SubType,
};

pub async fn run_basic_quote_unsub_drain_loop(
    service: Arc<DaemonService>,
    interval: Duration,
    mut shutdown: watch::Receiver<bool>,
) {
    if interval.is_zero() {
        tracing::warn!(
            "BasicQuote delayed unsubscribe drain loop interval is zero; loop not started"
        );
        return;
    }
    loop {
        tokio::select! {
            changed = shutdown.changed() => {
                if changed.is_err() || *shutdown.borrow() {
                    tracing::debug!("BasicQuote delayed unsubscribe drain loop stopping");
                    return;
                }
            }
            _ = tokio::time::sleep(interval) => {
                service.drain_due_basic_quote_unsubscribes().await;
            }
        }
    }
}

pub async fn run_order_book_unsub_drain_loop(
    service: Arc<DaemonService>,
    interval: Duration,
    mut shutdown: watch::Receiver<bool>,
) {
    if interval.is_zero() {
        tracing::warn!(
            "OrderBook delayed unsubscribe drain loop interval is zero; loop not started"
        );
        return;
    }
    loop {
        tokio::select! {
            changed = shutdown.changed() => {
                if changed.is_err() || *shutdown.borrow() {
                    tracing::debug!("OrderBook delayed unsubscribe drain loop stopping");
                    return;
                }
            }
            _ = tokio::time::sleep(interval) => {
                service.drain_due_order_book_unsubscribes().await;
            }
        }
    }
}

pub async fn run_ticker_unsub_drain_loop(
    service: Arc<DaemonService>,
    interval: Duration,
    mut shutdown: watch::Receiver<bool>,
) {
    if interval.is_zero() {
        tracing::warn!("Ticker delayed unsubscribe drain loop interval is zero; loop not started");
        return;
    }
    loop {
        tokio::select! {
            changed = shutdown.changed() => {
                if changed.is_err() || *shutdown.borrow() {
                    tracing::debug!("Ticker delayed unsubscribe drain loop stopping");
                    return;
                }
            }
            _ = tokio::time::sleep(interval) => {
                service.drain_due_ticker_unsubscribes().await;
            }
        }
    }
}

pub async fn run_kline_unsub_drain_loop(
    service: Arc<DaemonService>,
    interval: Duration,
    mut shutdown: watch::Receiver<bool>,
) {
    if interval.is_zero() {
        tracing::warn!("Kline delayed unsubscribe drain loop interval is zero; loop not started");
        return;
    }
    loop {
        tokio::select! {
            changed = shutdown.changed() => {
                if changed.is_err() || *shutdown.borrow() {
                    tracing::debug!("Kline delayed unsubscribe drain loop stopping");
                    return;
                }
            }
            _ = tokio::time::sleep(interval) => {
                service.drain_due_kline_unsubscribes().await;
            }
        }
    }
}

pub async fn run_timeline_unsub_drain_loop(
    service: Arc<DaemonService>,
    interval: Duration,
    mut shutdown: watch::Receiver<bool>,
) {
    if interval.is_zero() {
        tracing::warn!(
            "Timeline delayed unsubscribe drain loop interval is zero; loop not started"
        );
        return;
    }
    loop {
        tokio::select! {
            changed = shutdown.changed() => {
                if changed.is_err() || *shutdown.borrow() {
                    tracing::debug!("Timeline delayed unsubscribe drain loop stopping");
                    return;
                }
            }
            _ = tokio::time::sleep(interval) => {
                service.drain_due_timeline_unsubscribes().await;
            }
        }
    }
}

pub use moo_daemon_models::{
    BasicQuotePolicyStats, DaemonStats, KlinePolicyStats, OpenDConnectionStatus,
    OrderBookPolicyStats, TickerPolicyStats, TimelinePolicyStats,
};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DaemonStatus {
    #[serde(default)]
    pub opend: crate::daemon::OpenDConnectionStatus,
    pub stats: crate::daemon::DaemonStats,
    pub subscriber_count: usize,
    pub subscription_count: usize,
    pub pending_unsubscribe_count: usize,
    pub basic_quote_policy: BasicQuotePolicyStats,
    pub order_book_policy: OrderBookPolicyStats,
    pub ticker_policy: TickerPolicyStats,
    pub kline_policy: KlinePolicyStats,
    pub timeline_policy: TimelinePolicyStats,
    pub startup_feed: crate::daemon::service::StartupFeedStatus,
    pub diagnostics: DaemonDiagnosticsStatus,
    pub last_refresh: crate::daemon::service::RefreshStatus,
    pub rate_limit_status: Vec<crate::daemon::rate_limit_state::RateLimitStatus>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct DaemonDiagnosticsStatus {
    pub process_id: u32,
    pub build_commit: String,
    pub build_timestamp: String,
    pub ipc_socket_path: String,
    pub opend_host: String,
    pub opend_port: u16,
    pub configured_watchlist_group: Option<crate::WatchlistGroupName>,
    pub config_path: Option<String>,
    pub startup_feed_force_fail: bool,
    pub core_symbols: Vec<crate::Security>,
    pub watchlist_group_configured: bool,
}

pub fn load_persisted_subscriptions_for_startup(
    path: impl AsRef<Path>,
) -> Result<Vec<PersistedSubscription>, MooError> {
    DaemonService::load_persisted_subscriptions(path)
}

pub async fn restore_persisted_subscriptions(
    service: &DaemonService,
    entries: Vec<PersistedSubscription>,
) -> Result<(), MooError> {
    let interests = entries
        .into_iter()
        .map(|entry| (entry.security, entry.sub_type))
        .collect::<Vec<(Security, SubType)>>();
    service.restore_global_subscriptions(interests).await
}
