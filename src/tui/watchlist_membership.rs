use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

use crate::{Security, WatchlistGroupName, WatchlistModifyOperation};

pub const DEFAULT_MEMBERSHIP_TTL: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MembershipView {
    Member,
    NotMember,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MembershipRefreshReason {
    Startup,
    Manual,
    Mutation,
    Reconnect,
}

#[derive(Debug, Clone)]
pub struct WatchlistMembershipSnapshot {
    pub group_name: WatchlistGroupName,
    pub symbols: HashSet<Security>,
    pub loaded_at: Instant,
    pub generation: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatchlistMutationPreconditionError {
    Loading,
    Unconfigured,
    RefreshFailed,
}

impl std::fmt::Display for WatchlistMutationPreconditionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Loading => "Watchlist group is still loading",
            Self::Unconfigured => "No configured Watchlist group was found",
            Self::RefreshFailed => "Watchlist group refresh failed; retry with u",
        })
    }
}

#[derive(Debug, Clone)]
pub enum WatchlistMembershipState {
    Unconfigured,
    Loading {
        last_snapshot: Option<WatchlistMembershipSnapshot>,
    },
    Ready(WatchlistMembershipSnapshot),
    Stale(WatchlistMembershipSnapshot),
    Error {
        last_snapshot: Option<WatchlistMembershipSnapshot>,
        message: String,
    },
}

#[derive(Debug, Clone)]
pub struct PendingWatchlistMembershipRequest {
    pub request_id: u64,
    pub started_at: Instant,
    pub reason: MembershipRefreshReason,
}

#[derive(Debug)]
pub struct MembershipResponse {
    pub request_id: u64,
    pub result: Result<Option<(WatchlistGroupName, Vec<Security>)>, String>,
}

impl WatchlistMembershipState {
    pub fn view(&self, symbol: &Security) -> MembershipView {
        let symbol = membership_identity(symbol);
        match self {
            Self::Ready(snapshot) => {
                if snapshot.symbols.contains(&symbol) {
                    MembershipView::Member
                } else {
                    MembershipView::NotMember
                }
            }
            _ => MembershipView::Unknown,
        }
    }

    pub fn mutation_group(
        &self,
    ) -> Result<&WatchlistGroupName, WatchlistMutationPreconditionError> {
        match self {
            Self::Ready(snapshot) | Self::Stale(snapshot) => Ok(&snapshot.group_name),
            Self::Loading {
                last_snapshot: Some(snapshot),
            }
            | Self::Error {
                last_snapshot: Some(snapshot),
                ..
            } => Ok(&snapshot.group_name),
            Self::Loading {
                last_snapshot: None,
            } => Err(WatchlistMutationPreconditionError::Loading),
            Self::Unconfigured => Err(WatchlistMutationPreconditionError::Unconfigured),
            Self::Error {
                last_snapshot: None,
                ..
            } => Err(WatchlistMutationPreconditionError::RefreshFailed),
        }
    }

    pub fn ready_symbols(&self) -> Option<Vec<Security>> {
        match self {
            Self::Ready(snapshot) => Some(snapshot.symbols.iter().cloned().collect()),
            _ => None,
        }
    }

    pub fn snapshot(&self) -> Option<&WatchlistMembershipSnapshot> {
        match self {
            Self::Ready(s) | Self::Stale(s) => Some(s),
            Self::Loading { last_snapshot } | Self::Error { last_snapshot, .. } => {
                last_snapshot.as_ref()
            }
            Self::Unconfigured => None,
        }
    }

    pub fn mark_stale(&mut self) {
        if let Some(snapshot) = self.snapshot().cloned() {
            *self = Self::Stale(snapshot);
        }
    }

    pub fn expire_at(&mut self, now: Instant, ttl: Duration) -> bool {
        if matches!(self, Self::Ready(s) if now.duration_since(s.loaded_at) >= ttl) {
            self.mark_stale();
            true
        } else {
            false
        }
    }

    pub fn apply_confirmed_mutation(
        &mut self,
        group: &WatchlistGroupName,
        symbol: &Security,
        operation: WatchlistModifyOperation,
    ) -> bool {
        let Some(mut snapshot) = self.snapshot().cloned() else {
            return false;
        };
        if &snapshot.group_name != group {
            return false;
        }
        let symbol = membership_identity(symbol);
        match operation {
            WatchlistModifyOperation::Add => {
                snapshot.symbols.insert(symbol);
            }
            WatchlistModifyOperation::Delete | WatchlistModifyOperation::MoveOut => {
                snapshot.symbols.remove(&symbol);
            }
        }
        *self = Self::Stale(snapshot);
        true
    }
}

pub fn build_snapshot(
    group_name: WatchlistGroupName,
    symbols: Vec<Security>,
    loaded_at: Instant,
    generation: u64,
) -> Result<WatchlistMembershipSnapshot, String> {
    let expected = symbols.len();
    let symbols: HashSet<_> = symbols.iter().map(membership_identity).collect();
    if symbols.len() != expected {
        return Err("duplicate symbol in membership response".into());
    }
    Ok(WatchlistMembershipSnapshot {
        group_name,
        symbols,
        loaded_at,
        generation,
    })
}

fn membership_identity(symbol: &Security) -> Security {
    Security::new(symbol.market.clone(), symbol.code.clone())
}

#[cfg(test)]
#[path = "watchlist_membership_tests.rs"]
mod tests;
