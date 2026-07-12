use std::collections::{HashMap, HashSet};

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

/// Identifies the origin/ownership of a subscription feed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum FeedOwnership {
    /// Feed acquired during startup auto-subscribe.
    StartupAuto,
    /// Feed acquired during runtime RefreshWatchlist.
    RuntimeRefreshAuto,
    /// Feed acquired by explicit IPC client action (SubscribeEvents, EnsureSymbolFeeds).
    Manual,
    /// Feed candidate loaded from persisted subscription intent.
    PersistedIntent,
}

/// Diff of a runtime watchlist refresh: before vs after candidate universe.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RefreshWatchlistDiff {
    /// Symbols in new universe but not in previous.
    pub added: Vec<Security>,
    /// Symbols in previous universe but not in new.
    pub removed: Vec<Security>,
    /// Symbols present in both universes.
    pub unchanged: Vec<Security>,
    /// Symbols removed from universe but retained due to manual subscription.
    pub retained_by_manual: Vec<Security>,
    /// Symbols removed from universe but retained due to persisted intent.
    pub retained_by_persisted: Vec<Security>,
    /// Symbols removed from universe with no manual/persisted retention.
    /// Eligible for eventual release via delayed unsubscribe.
    pub eligible_for_auto_release: Vec<Security>,
    /// Auto-release was requested for these symbols via delayed unsubscribe.
    pub auto_release_requested: Vec<Security>,
    /// Eligible symbols where auto-release was skipped (with reason stored elsewhere).
    pub auto_release_skipped: Vec<Security>,
}

/// Combined result of a runtime watchlist refresh: gating decisions + diff.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RefreshWatchlistResult {
    /// Market-state gating result.
    pub gating: StartupFeedAcquisitionResult,
    /// Refresh diff.
    pub diff: RefreshWatchlistDiff,
}

/// Compute the diff between two candidate universes using feed ownership labels.
/// This is a standalone function to enable direct unit testing of diff classification.
pub fn compute_refresh_diff(
    previous_universe: &HashSet<Security>,
    new_universe: &HashSet<Security>,
    feed_owners: &HashMap<Security, HashSet<FeedOwnership>>,
) -> RefreshWatchlistDiff {
    let added: Vec<Security> = new_universe
        .difference(previous_universe)
        .cloned()
        .collect();
    let removed: Vec<Security> = previous_universe
        .difference(new_universe)
        .cloned()
        .collect();
    let unchanged: Vec<Security> = new_universe
        .intersection(previous_universe)
        .cloned()
        .collect();

    use FeedOwnership;
    let mut retained_by_manual: Vec<Security> = Vec::new();
    let mut retained_by_persisted: Vec<Security> = Vec::new();
    let mut eligible_for_auto_release: Vec<Security> = Vec::new();

    for sym in &removed {
        let owners = feed_owners.get(sym).cloned().unwrap_or_default();
        if owners.contains(&FeedOwnership::Manual) {
            retained_by_manual.push(sym.clone());
        } else if owners.contains(&FeedOwnership::PersistedIntent) {
            retained_by_persisted.push(sym.clone());
        } else if owners.contains(&FeedOwnership::StartupAuto)
            || owners.contains(&FeedOwnership::RuntimeRefreshAuto)
        {
            eligible_for_auto_release.push(sym.clone());
        } else {
            // No known owner — safe default: eligible for release
            eligible_for_auto_release.push(sym.clone());
        }
    }

    RefreshWatchlistDiff {
        added,
        removed,
        unchanged,
        retained_by_manual,
        retained_by_persisted,
        eligible_for_auto_release,
        auto_release_requested: Vec::new(),
        auto_release_skipped: Vec::new(),
    }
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
