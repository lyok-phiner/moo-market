use tokio::sync::mpsc;

use crate::{
    api::BasicQuote,
    daemon::{
        runtime_policy::{MarketSessionDecisionSource, MarketSessionState},
        SubscriberId,
    },
    Security,
};

#[derive(Debug, Clone)]
pub enum DaemonEvent {
    BasicQuote(BasicQuote),
    Ipc(Box<crate::IpcEvent>),
}

pub struct SubscriptionLease {
    pub subscriber_id: SubscriberId,
    pub receiver: mpsc::Receiver<DaemonEvent>,
    pub initial_snapshot: Option<BasicQuote>,
}

// ---------------------------------------------------------------------------
// Startup feed acquisition result types
// ---------------------------------------------------------------------------

/// Action taken for a symbol during startup feed acquisition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum StartupFeedAction {
    SubscribeBasic,
    /// Symbol was skipped because OpenD/fallback classified market as closed.
    SkipClosed,
    /// Symbol was skipped because OpenD/fallback could not determine market state.
    SkipUnknown,
    /// Symbol was skipped — generic alias for auto-subscribe skip.
    SkipAutoSubscribe,
}

/// Decision for a single symbol during startup feed acquisition.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StartupFeedDecision {
    pub security: Security,
    pub state: MarketSessionState,
    pub source: MarketSessionDecisionSource,
    pub action: StartupFeedAction,
    pub reason: String,
    /// Raw OpenD market-state value, if available from OpenD response.
    pub raw_state: Option<i32>,
}

/// Structured result of a startup feed acquisition run.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StartupFeedAcquisitionResult {
    pub total_candidates: usize,
    pub watchlist_candidates: usize,
    pub restored_candidates: usize,
    pub open: usize,
    pub closed: usize,
    pub unknown: usize,
    pub fallback: usize,
    pub subscribed: usize,
    pub skipped: usize,
    pub decisions: Vec<StartupFeedDecision>,
}

/// Identifies the origin of a startup feed acquisition failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum StartupFeedFailureKind {
    /// Real acquisition error from OpenD or daemon service.
    RuntimeError,
    /// Diagnostic forced failure (e.g. MOO_STARTUP_FEED_FORCE_FAIL).
    DiagnosticForceFail,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StartupFeedFailure {
    pub kind: StartupFeedFailureKind,
    pub message: String,
    pub previous_result_present: bool,
    pub failed_at_unix_ms: Option<i64>,
}

pub use moo_service_contracts::{compute_refresh_diff, FeedOwnership, RefreshWatchlistDiff};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RefreshWatchlistResult {
    pub gating: StartupFeedAcquisitionResult,
    pub diff: RefreshWatchlistDiff,
}

/// Runtime watchlist refresh status: explicit state for IPC observability.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum RefreshStatus {
    NotRun,
    Success(RefreshWatchlistResult),
    Failed(StartupFeedFailure),
}

/// Startup feed acquisition status: explicit state for IPC observability.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum StartupFeedStatus {
    NotRun,
    Success(StartupFeedAcquisitionResult),
    Failed(StartupFeedFailure),
}
