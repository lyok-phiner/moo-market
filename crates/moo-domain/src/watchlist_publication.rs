//! 000S.18 — shared watchlist membership publication contract.
//!
//! Pure data contract used across the daemon/service boundary (warm bootstrap
//! and IPC). The commit logic is a domain rule: it owns version/epoch fencing
//! and duplicate rejection; the daemon owns the actual membership runtime.

use std::sync::atomic::{AtomicU64, Ordering};

use crate::{Security, WatchlistGroupName};

/// The daemon/trading date string (UTC) used as a represented-date contract.
pub fn today_date_string() -> String {
    chrono::Utc::now().format("%Y-%m-%d").to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum WatchlistPublicationSource {
    Bootstrap,
    Refresh,
    Add,
    Delete,
    Reorder,
    Rollback,
    Divergence,
}

static NEXT_EPOCH_SEQUENCE: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WatchlistMembershipPublication {
    pub daemon_epoch: u64,
    pub version: u64,
    pub group: Option<WatchlistGroupName>,
    pub ordered_members: Vec<Security>,
    /// Connection lifecycle generation current when this local membership was
    /// confirmed and published. It is freshness metadata, not a MOOMOO remote
    /// transaction ID or proof that every underlying request used this value.
    pub connection_generation: u64,
    pub source: Option<WatchlistPublicationSource>,
}

impl WatchlistMembershipPublication {
    pub fn new_process() -> Self {
        let sequence = NEXT_EPOCH_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let epoch = (u64::from(std::process::id()) << 32) | sequence;
        Self {
            daemon_epoch: epoch,
            version: 0,
            group: None,
            ordered_members: Vec::new(),
            connection_generation: 0,
            source: None,
        }
    }

    pub fn commit(
        &mut self,
        expected_version: u64,
        group: WatchlistGroupName,
        ordered_members: Vec<Security>,
        connection_generation: u64,
        source: WatchlistPublicationSource,
    ) -> Option<u64> {
        if self.version != expected_version || has_duplicates(&ordered_members) {
            return None;
        }
        if self.group.as_ref() == Some(&group)
            && self.ordered_members == ordered_members
            && self.connection_generation == connection_generation
        {
            self.source = Some(source);
            return Some(self.version);
        }
        self.version = self.version.saturating_add(1).max(1);
        self.group = Some(group);
        self.ordered_members = ordered_members;
        self.connection_generation = connection_generation;
        self.source = Some(source);
        Some(self.version)
    }
}

fn has_duplicates(members: &[Security]) -> bool {
    let mut seen = std::collections::HashSet::new();
    members.iter().any(|member| !seen.insert(member.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commit_fences_version_and_rejects_duplicates() {
        let mut p = WatchlistMembershipPublication::new_process();
        let v = p
            .commit(
                0,
                WatchlistGroupName::new("Custom").unwrap(),
                vec![Security::new(crate::Market::Us, "AAPL")],
                1,
                WatchlistPublicationSource::Bootstrap,
            )
            .unwrap();
        assert!(v >= 1);
        assert_eq!(
            p.commit(
                v,
                WatchlistGroupName::new("Custom").unwrap(),
                vec![
                    Security::new(crate::Market::Us, "AAPL"),
                    Security::new(crate::Market::Us, "AAPL")
                ],
                1,
                WatchlistPublicationSource::Refresh,
            ),
            None
        );
    }
}
