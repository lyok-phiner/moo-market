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

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BasicQuotePolicyStats {
    pub active_lease_count: usize,
    pub active_symbol_count: usize,
    pub opend_subscribed_count: usize,
    pub pending_unsubscribe_count: usize,
    pub subscribe_failed_count: usize,
    pub unsubscribe_failed_count: usize,
}

impl BasicQuotePolicyStats {
    pub fn new(
        active_lease_count: usize,
        active_symbol_count: usize,
        backend_subscribed_count: usize,
        pending_unsubscribe_count: usize,
        subscribe_failed_count: usize,
        unsubscribe_failed_count: usize,
    ) -> Self {
        Self {
            active_lease_count,
            active_symbol_count,
            opend_subscribed_count: backend_subscribed_count,
            pending_unsubscribe_count,
            subscribe_failed_count,
            unsubscribe_failed_count,
        }
    }

    pub fn backend_subscribed_count(&self) -> usize {
        self.opend_subscribed_count
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OrderBookPolicyStats {
    pub active_lease_count: usize,
    pub active_symbol_count: usize,
    pub backend_subscribed_count: usize,
    pub pending_unsubscribe_count: usize,
    pub subscribe_failed_count: usize,
    pub unsubscribe_failed_count: usize,
}

impl OrderBookPolicyStats {
    pub fn new(
        active_lease_count: usize,
        active_symbol_count: usize,
        backend_subscribed_count: usize,
        pending_unsubscribe_count: usize,
        subscribe_failed_count: usize,
        unsubscribe_failed_count: usize,
    ) -> Self {
        Self {
            active_lease_count,
            active_symbol_count,
            backend_subscribed_count,
            pending_unsubscribe_count,
            subscribe_failed_count,
            unsubscribe_failed_count,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TickerPolicyStats {
    pub active_lease_count: usize,
    pub active_symbol_count: usize,
    pub backend_subscribed_count: usize,
    pub pending_unsubscribe_count: usize,
    pub subscribe_failed_count: usize,
    pub unsubscribe_failed_count: usize,
}

impl TickerPolicyStats {
    pub fn new(
        active_lease_count: usize,
        active_symbol_count: usize,
        backend_subscribed_count: usize,
        pending_unsubscribe_count: usize,
        subscribe_failed_count: usize,
        unsubscribe_failed_count: usize,
    ) -> Self {
        Self {
            active_lease_count,
            active_symbol_count,
            backend_subscribed_count,
            pending_unsubscribe_count,
            subscribe_failed_count,
            unsubscribe_failed_count,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct KlinePolicyStats {
    pub active_lease_count: usize,
    pub active_symbol_count: usize,
    pub active_symbol_period_count: usize,
    pub backend_subscribed_count: usize,
    pub pending_unsubscribe_count: usize,
    pub subscribe_failed_count: usize,
    pub unsubscribe_failed_count: usize,
}

impl KlinePolicyStats {
    pub fn new(
        active_lease_count: usize,
        active_symbol_count: usize,
        active_symbol_period_count: usize,
        backend_subscribed_count: usize,
        pending_unsubscribe_count: usize,
        subscribe_failed_count: usize,
        unsubscribe_failed_count: usize,
    ) -> Self {
        Self {
            active_lease_count,
            active_symbol_count,
            active_symbol_period_count,
            backend_subscribed_count,
            pending_unsubscribe_count,
            subscribe_failed_count,
            unsubscribe_failed_count,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TimelinePolicyStats {
    pub active_lease_count: usize,
    pub active_symbol_count: usize,
    pub backend_subscribed_count: usize,
    pub pending_unsubscribe_count: usize,
    pub subscribe_failed_count: usize,
    pub unsubscribe_failed_count: usize,
}

impl TimelinePolicyStats {
    pub fn new(
        active_lease_count: usize,
        active_symbol_count: usize,
        backend_subscribed_count: usize,
        pending_unsubscribe_count: usize,
        subscribe_failed_count: usize,
        unsubscribe_failed_count: usize,
    ) -> Self {
        Self {
            active_lease_count,
            active_symbol_count,
            backend_subscribed_count,
            pending_unsubscribe_count,
            subscribe_failed_count,
            unsubscribe_failed_count,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DaemonStatus {
    pub stats: crate::daemon::DaemonStats,
    pub subscriber_count: usize,
    pub subscription_count: usize,
    pub pending_unsubscribe_count: usize,
    pub basic_quote_policy: BasicQuotePolicyStats,
    pub order_book_policy: OrderBookPolicyStats,
    pub ticker_policy: TickerPolicyStats,
    pub kline_policy: KlinePolicyStats,
    pub timeline_policy: TimelinePolicyStats,
    /// Startup feed acquisition status.
    pub startup_feed: crate::daemon::service::StartupFeedStatus,
    /// Diagnostic/override flags for operational safety visibility.
    pub diagnostics: DaemonDiagnosticsStatus,
    /// Most recent runtime watchlist refresh result.
    pub last_refresh: crate::daemon::service::RefreshStatus,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DaemonDiagnosticsStatus {
    /// Whether MOO_STARTUP_FEED_FORCE_FAIL was enabled at startup.
    pub startup_feed_force_fail: bool,
}

pub fn prepare_socket_path(path: impl AsRef<Path>) -> Result<(), MooError> {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|err| {
            MooError::Internal(format!(
                "failed to create IPC socket parent {}: {err}",
                parent.display()
            ))
        })?;
    }
    if !path.exists() {
        return Ok(());
    }
    let metadata = std::fs::symlink_metadata(path).map_err(|err| {
        MooError::Internal(format!(
            "failed to inspect existing IPC socket path {}: {err}",
            path.display()
        ))
    })?;
    if is_socket_file(&metadata) {
        std::fs::remove_file(path).map_err(|err| {
            MooError::Internal(format!(
                "failed to remove stale IPC socket {}: {err}",
                path.display()
            ))
        })?;
        Ok(())
    } else {
        Err(MooError::InvalidConfig(format!(
            "IPC socket path {} exists and is not a Unix socket; refusing to delete it",
            path.display()
        )))
    }
}

pub fn cleanup_socket_path(path: impl AsRef<Path>) -> Result<(), MooError> {
    let path = path.as_ref();
    if !path.exists() {
        return Ok(());
    }
    let metadata = std::fs::symlink_metadata(path).map_err(|err| {
        MooError::Internal(format!(
            "failed to inspect IPC socket path {} during cleanup: {err}",
            path.display()
        ))
    })?;
    if is_socket_file(&metadata) {
        std::fs::remove_file(path).map_err(|err| {
            MooError::Internal(format!(
                "failed to cleanup IPC socket {}: {err}",
                path.display()
            ))
        })?;
    }
    Ok(())
}

#[cfg(unix)]
fn is_socket_file(metadata: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::FileTypeExt;
    metadata.file_type().is_socket()
}

#[cfg(not(unix))]
fn is_socket_file(_metadata: &std::fs::Metadata) -> bool {
    false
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
