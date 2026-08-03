//! 000S.21 — narrow daemon capability contracts (daemon-core owned).

use moo::DaemonStatus;

/// Status/Health capability: the GetStatus handler's actual compile-cluster
/// need. `opend_status()` belongs to the watchlist cluster (handlers_watchlist)
/// and `record_ipc_request()` is dispatch-level accounting (option B: it stays
/// a daemon-side hook in the dispatch, not part of this capability).
pub trait StatusHealthCapability: Send + Sync {
    fn status(
        &self,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = DaemonStatus> + Send + '_>>;
}
