//! Feed lease / refcount foundation.
//!
//! Tracks per-owner feed leases for `MarketDataFeed` intents.
//! Each lease is identified by `(owner, symbol, feed)`.
//!
//! Semantics:
//! - Ensure is idempotent: duplicate ensure from the same owner for the same
//!   `(symbol, feed)` does not increase the aggregate count.
//! - Release is safe: releasing a feed that is not leased by the given owner
//!   is a no-op (does not panic).
//! - Release only removes the calling owner's lease; other owners are unaffected.
//! - Disconnect cleanup removes all leases for a given owner.
//!
//! The aggregate status projection:
//! - `has_active_lease(symbol, feed) == true` → `SubscribedNoData`
//! - `has_active_lease(symbol, feed) == false` → `NotRequested`

use std::collections::{HashMap, HashSet};

use crate::subscription_table::SubscriberId;
use moo_domain::{MarketDataFeed, Security};

/// Observable daemon-internal BasicQuote policy state.
///
/// This is intentionally not exposed through IPC. Service tests use it to
/// verify that GUI feed lease intent, cache availability, and future OpenD
/// subscription policy remain separate concepts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BasicQuoteFeedPolicyState {
    NoActiveGuiLease { cache_present: bool },
    ActiveGuiLeaseCacheMissRefreshAttempted,
    ActiveGuiLeaseCacheHit,
    RefreshFailedLeaseRemains,
    ReleaseRemovedOwnerOthersRemain,
    AllOwnersReleasedIntentInactive { cache_present: bool },
}

/// Owner of a set of feed leases. System ownership is independent of IPC cleanup.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FeedLeaseOwner {
    Session(SubscriberId),
    CoreSymbols,
    EtfRemoteGroup,
}

impl FeedLeaseOwner {
    pub fn session(subscriber: SubscriberId) -> Self {
        Self::Session(subscriber)
    }
}

// ---------------------------------------------------------------------------
// FeedLeaseTable
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FeedKey {
    pub security: Security,
    pub feed: MarketDataFeed,
}

impl FeedKey {
    pub fn new(security: Security, feed: MarketDataFeed) -> Self {
        Self { security, feed }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct OwnedFeedKey {
    owner: FeedLeaseOwner,
    feed_key: FeedKey,
}

/// A table of per-owner feed leases with aggregate status queries.
///
/// Each lease is a triple `(owner, symbol, feed)` stored in a set.
/// Ensures are idempotent; releases are safe for non-owned leases.
#[derive(Debug, Clone)]
pub struct FeedLeaseTable {
    /// Set of all active leases.
    leases: HashSet<OwnedFeedKey>,
    /// Per-feed-key count of distinct owners for fast aggregate lookup.
    aggregate_counts: HashMap<FeedKey, usize>,
}

impl FeedLeaseTable {
    /// Create a new empty lease table.
    pub fn new() -> Self {
        Self {
            leases: HashSet::new(),
            aggregate_counts: HashMap::new(),
        }
    }

    /// Ensure a feed lease for an owner.
    ///
    /// Idempotent: if the same `(owner, symbol, feed)` already exists,
    /// this is a no-op and returns `false`.
    ///
    /// Returns `true` if a new lease was created.
    pub fn ensure(
        &mut self,
        owner: FeedLeaseOwner,
        security: Security,
        feed: MarketDataFeed,
    ) -> bool {
        let feed_key = FeedKey::new(security, feed);
        let owned_key = OwnedFeedKey {
            owner,
            feed_key: feed_key.clone(),
        };
        if !self.leases.insert(owned_key) {
            return false;
        }
        *self.aggregate_counts.entry(feed_key).or_insert(0) += 1;
        true
    }

    /// Release a feed lease for an owner.
    ///
    /// Safe: if the `(owner, symbol, feed)` does not exist, this is a no-op
    /// and returns `false`.
    ///
    /// Returns `true` if a lease was removed.
    pub fn release(
        &mut self,
        owner: FeedLeaseOwner,
        security: &Security,
        feed: &MarketDataFeed,
    ) -> bool {
        let feed_key = FeedKey::new(security.clone(), feed.clone());
        let owned_key = OwnedFeedKey {
            owner,
            feed_key: feed_key.clone(),
        };
        if !self.leases.remove(&owned_key) {
            return false;
        }
        if let Some(count) = self.aggregate_counts.get_mut(&feed_key) {
            *count -= 1;
            if *count == 0 {
                self.aggregate_counts.remove(&feed_key);
            }
        }
        true
    }

    /// Release all feed leases for a given owner (e.g., on IPC disconnect).
    ///
    /// Returns the list of `(Security, MarketDataFeed)` pairs that were
    /// released, so the caller can inspect what changed.
    pub fn release_all_for_owner(
        &mut self,
        owner: FeedLeaseOwner,
    ) -> Vec<(Security, MarketDataFeed)> {
        let to_remove: Vec<OwnedFeedKey> = self
            .leases
            .iter()
            .filter(|key| key.owner == owner)
            .cloned()
            .collect();

        let released: Vec<(Security, MarketDataFeed)> = to_remove
            .iter()
            .map(|key| (key.feed_key.security.clone(), key.feed_key.feed.clone()))
            .collect();

        // Deduplicate aggregate counts for each unique (symbol, feed) that was removed
        let mut seen: HashSet<FeedKey> = HashSet::new();
        for (security, feed) in &released {
            let feed_key = FeedKey::new(security.clone(), feed.clone());
            if seen.insert(feed_key.clone()) {
                if let Some(count) = self.aggregate_counts.get_mut(&feed_key) {
                    // Count how many of this (security, feed) are owned by this owner
                    let owned_by_owner = to_remove
                        .iter()
                        .filter(|key| {
                            key.owner == owner
                                && &key.feed_key.security == security
                                && &key.feed_key.feed == feed
                        })
                        .count();
                    *count -= owned_by_owner;
                    if *count == 0 {
                        self.aggregate_counts.remove(&feed_key);
                    }
                }
            }
        }

        for key in to_remove {
            self.leases.remove(&key);
        }

        released
    }

    /// Returns `true` if any owner has an active lease for this `(symbol, feed)`.
    pub fn has_active_lease(&self, security: &Security, feed: &MarketDataFeed) -> bool {
        self.aggregate_counts
            .contains_key(&FeedKey::new(security.clone(), feed.clone()))
    }

    /// Returns the number of distinct owners with an active lease for `(symbol, feed)`.
    pub fn owner_count(&self, security: &Security, feed: &MarketDataFeed) -> usize {
        self.aggregate_counts
            .get(&FeedKey::new(security.clone(), feed.clone()))
            .copied()
            .unwrap_or(0)
    }

    /// Returns the total number of leases across all owners for a feed.
    pub fn lease_count_for_feed(&self, feed: &MarketDataFeed) -> usize {
        self.leases
            .iter()
            .filter(|key| &key.feed_key.feed == feed)
            .count()
    }

    /// Returns the number of distinct symbols with an active lease for a feed.
    pub fn active_symbol_count_for_feed(&self, feed: &MarketDataFeed) -> usize {
        self.aggregate_counts
            .keys()
            .filter(|key| &key.feed == feed)
            .map(|key| &key.security)
            .collect::<HashSet<_>>()
            .len()
    }

    /// Returns the total number of leases across all owners, symbols, and feeds.
    pub fn total_leases(&self) -> usize {
        self.leases.len()
    }

    /// Returns the number of Kline leases across all periods.
    pub fn kline_lease_count(&self) -> usize {
        self.leases
            .iter()
            .filter(|key| matches!(key.feed_key.feed, MarketDataFeed::Kline { .. }))
            .count()
    }

    /// Returns the set of distinct symbols with any Kline lease.
    pub fn kline_active_symbols(&self) -> std::collections::HashSet<Security> {
        self.leases
            .iter()
            .filter(|key| matches!(key.feed_key.feed, MarketDataFeed::Kline { .. }))
            .map(|key| key.feed_key.security.clone())
            .collect()
    }

    /// Returns the distinct symbols with an active lease for `feed`.
    pub fn active_symbols_for_feed(&self, feed: &MarketDataFeed) -> Vec<Security> {
        self.aggregate_counts
            .keys()
            .filter(|key| &key.feed == feed)
            .map(|key| key.security.clone())
            .collect()
    }
}

impl Default for FeedLeaseTable {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
#[path = "feed_lease_tests.rs"]
mod feed_lease_tests;
