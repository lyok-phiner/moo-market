use std::{path::Path, sync::Arc, time::Duration};

use tokio::sync::watch;

use crate::daemon::{DaemonService, PersistedSubscription};
use moo::{MooError, Security, SubType};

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
    BasicQuotePolicyStats, DaemonDiagnosticsStatus, DaemonStats, DaemonStatus, KlinePolicyStats,
    OpenDConnectionStatus, OrderBookPolicyStats, StaticMetadataPersistenceStatus,
    TickerPolicyStats, TimelinePolicyStats,
};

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
