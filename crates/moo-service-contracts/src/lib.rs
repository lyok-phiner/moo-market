use moo_domain::Security;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum FeedOwnership {
    StartupAuto,
    RuntimeRefreshAuto,
    Manual,
    PersistedIntent,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RefreshWatchlistDiff {
    pub added: Vec<Security>,
    pub removed: Vec<Security>,
    pub unchanged: Vec<Security>,
    pub retained_by_manual: Vec<Security>,
    pub retained_by_persisted: Vec<Security>,
    pub eligible_for_auto_release: Vec<Security>,
    pub auto_release_requested: Vec<Security>,
    pub auto_release_skipped: Vec<Security>,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RefreshWatchlistResult<G> {
    pub gating: G,
    pub diff: RefreshWatchlistDiff,
}

pub fn compute_refresh_diff(
    previous: &HashSet<Security>,
    current: &HashSet<Security>,
    owners: &HashMap<Security, HashSet<FeedOwnership>>,
) -> RefreshWatchlistDiff {
    let added = current.difference(previous).cloned().collect();
    let removed: Vec<_> = previous.difference(current).cloned().collect();
    let unchanged = current.intersection(previous).cloned().collect();
    let mut retained_by_manual = Vec::new();
    let mut retained_by_persisted = Vec::new();
    let mut eligible_for_auto_release = Vec::new();
    for symbol in &removed {
        let values = owners.get(symbol).cloned().unwrap_or_default();
        if values.contains(&FeedOwnership::Manual) {
            retained_by_manual.push(symbol.clone());
        } else if values.contains(&FeedOwnership::PersistedIntent) {
            retained_by_persisted.push(symbol.clone());
        } else {
            eligible_for_auto_release.push(symbol.clone());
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
