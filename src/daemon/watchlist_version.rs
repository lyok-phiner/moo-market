use std::sync::atomic::{AtomicU64, Ordering};

use crate::{Security, WatchlistGroupName};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchlistMembershipPublication {
    pub daemon_epoch: u64,
    pub version: u64,
    pub group: Option<WatchlistGroupName>,
    pub ordered_members: Vec<Security>,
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
    let unique: std::collections::HashSet<_> = members.iter().collect();
    unique.len() != members.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn group() -> WatchlistGroupName {
        WatchlistGroupName::new("RustTest").unwrap()
    }
    fn security(code: &str) -> Security {
        Security::new(crate::Market::Us, code)
    }

    #[test]
    fn version_zero_means_not_yet_loaded_and_commits_are_monotonic() {
        let mut state = WatchlistMembershipPublication::new_process();
        assert_eq!(state.version, 0);
        assert_eq!(
            state.commit(
                0,
                group(),
                vec![security("NOW")],
                1,
                WatchlistPublicationSource::Refresh
            ),
            Some(1)
        );
        assert_eq!(
            state.commit(
                1,
                group(),
                vec![security("NOW"), security("PATH")],
                1,
                WatchlistPublicationSource::Refresh
            ),
            Some(2)
        );
    }

    #[test]
    fn stale_and_malformed_commits_do_not_issue_versions() {
        let mut state = WatchlistMembershipPublication::new_process();
        state
            .commit(
                0,
                group(),
                vec![security("NOW")],
                1,
                WatchlistPublicationSource::Refresh,
            )
            .unwrap();
        assert_eq!(
            state.commit(
                0,
                group(),
                vec![security("PATH")],
                1,
                WatchlistPublicationSource::Refresh
            ),
            None
        );
        assert_eq!(
            state.commit(
                1,
                group(),
                vec![security("NOW"), security("NOW")],
                1,
                WatchlistPublicationSource::Refresh
            ),
            None
        );
        assert_eq!(state.version, 1);
    }

    #[test]
    fn identical_confirmation_preserves_version() {
        let mut state = WatchlistMembershipPublication::new_process();
        state
            .commit(
                0,
                group(),
                vec![security("NOW")],
                1,
                WatchlistPublicationSource::Refresh,
            )
            .unwrap();
        assert_eq!(
            state.commit(
                1,
                group(),
                vec![security("NOW")],
                1,
                WatchlistPublicationSource::Refresh
            ),
            Some(1)
        );
    }
}
