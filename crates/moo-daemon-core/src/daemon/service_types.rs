use tokio::sync::mpsc;

use crate::daemon::SubscriberId;
use moo::api::BasicQuote;

pub use moo_daemon_models::{
    RefreshStatus, RefreshWatchlistResult, StartupFeedAcquisitionResult, StartupFeedAction,
    StartupFeedDecision, StartupFeedFailure, StartupFeedFailureKind, StartupFeedStatus,
};

#[derive(Debug, Clone)]
pub enum DaemonEvent {
    BasicQuote(BasicQuote),
    Ipc(Box<moo_daemon_models::IpcEvent>),
}

pub struct SubscriptionLease {
    pub subscriber_id: SubscriberId,
    pub receiver: mpsc::Receiver<DaemonEvent>,
    pub initial_snapshot: Option<BasicQuote>,
}

pub use moo_service_contracts::{compute_refresh_diff, FeedOwnership, RefreshWatchlistDiff};
