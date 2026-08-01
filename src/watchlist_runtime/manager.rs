//! RS1m Phase 10.D — Multi-Watchlist Support.
//!
//! WatchlistManager holds multiple independent WatchlistService instances.
//! Each watchlist has its own symbols and rankings.
//! Shared RS1m Core remains read-only.

use crate::tui_rs_data::RSCurveDataProvider;
use crate::watchlist_runtime::{WatchlistService, WatchlistSnapshot};

/// Named watchlist managed by the WatchlistManager.
#[derive(Debug, Clone)]
pub struct NamedWatchlist {
    pub name: String,
    pub service: WatchlistService,
}

impl NamedWatchlist {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            service: WatchlistService::new(),
        }
    }
}

/// Manages multiple independent watchlists.
/// Each watchlist has its own symbols and produces independent snapshots.
/// Shared RS1m Core is consumed read-only through the data provider.
#[derive(Debug, Clone)]
pub struct WatchlistManager {
    watchlists: Vec<NamedWatchlist>,
    active_index: usize,
}

impl WatchlistManager {
    pub fn new() -> Self {
        Self {
            watchlists: Vec::new(),
            active_index: 0,
        }
    }

    /// Create a new watchlist.
    pub fn create_watchlist(&mut self, name: impl Into<String>) -> usize {
        let idx = self.watchlists.len();
        self.watchlists.push(NamedWatchlist::new(name));
        idx
    }

    /// Remove a watchlist by index. Returns true if successful.
    pub fn remove_watchlist(&mut self, index: usize) -> bool {
        if index >= self.watchlists.len() {
            return false;
        }
        self.watchlists.remove(index);
        if self.active_index >= self.watchlists.len() && !self.watchlists.is_empty() {
            self.active_index = self.watchlists.len() - 1;
        }
        true
    }

    /// Get the number of watchlists.
    pub fn len(&self) -> usize {
        self.watchlists.len()
    }
    pub fn is_empty(&self) -> bool {
        self.watchlists.is_empty()
    }

    /// Access a watchlist by index.
    pub fn get(&self, index: usize) -> Option<&NamedWatchlist> {
        self.watchlists.get(index)
    }

    /// Access a watchlist mutably by index.
    pub fn get_mut(&mut self, index: usize) -> Option<&mut NamedWatchlist> {
        self.watchlists.get_mut(index)
    }

    /// Get the active watchlist index.
    pub fn active_index(&self) -> usize {
        self.active_index
            .min(self.watchlists.len().saturating_sub(1))
    }

    /// Set the active watchlist index.
    pub fn set_active(&mut self, index: usize) {
        if index < self.watchlists.len() {
            self.active_index = index;
        }
    }

    /// Get mutable access to the active watchlist.
    pub fn active_mut(&mut self) -> Option<&mut NamedWatchlist> {
        let idx = self.active_index();
        self.watchlists.get_mut(idx)
    }

    /// Generate snapshots for all watchlists using the same data provider.
    pub fn snapshots(&self, provider: &RSCurveDataProvider) -> Vec<WatchlistSnapshot> {
        self.watchlists
            .iter()
            .map(|wl| wl.service.snapshot(provider))
            .collect()
    }

    /// Generate a snapshot for the active watchlist.
    pub fn active_snapshot(&self, provider: &RSCurveDataProvider) -> Option<WatchlistSnapshot> {
        let idx = self.active_index();
        self.watchlists
            .get(idx)
            .map(|wl| wl.service.snapshot(provider))
    }

    /// Find a watchlist by name.
    pub fn find_by_name(&self, name: &str) -> Option<&NamedWatchlist> {
        self.watchlists.iter().find(|wl| wl.name == name)
    }

    /// Find a watchlist index by name.
    pub fn index_by_name(&self, name: &str) -> Option<usize> {
        self.watchlists.iter().position(|wl| wl.name == name)
    }

    /// List all watchlist names.
    pub fn names(&self) -> Vec<&str> {
        self.watchlists.iter().map(|wl| wl.name.as_str()).collect()
    }
}

impl Default for WatchlistManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rs_store::RSStore;
    use moo_domain::Symbol;
    use moo_domain::{MinuteIndex, RS1mSampleStatus, Rs1mValue, UtcMillis};

    fn provider() -> RSCurveDataProvider {
        let mut store = RSStore::new();
        let sym = Symbol::parse("AAPL").unwrap();
        let qqq = Symbol::parse("QQQ").unwrap();
        let m = MinuteIndex::try_new(389).unwrap();
        store.insert_sample(
            sym,
            m,
            moo_domain::RS1mSample {
                symbol: Symbol::parse("AAPL").unwrap(),
                benchmark: qqq,
                minute_ts: UtcMillis::from_unix_millis(389 * 60_000),
                value: Some(Rs1mValue::try_new(0.005).unwrap()),
                symbol_return: Some(0.005),
                benchmark_return: Some(0.0),
                status: RS1mSampleStatus::Valid,
                quality: Default::default(),
            },
        );
        RSCurveDataProvider::new(store)
    }

    #[test]
    fn new_manager_is_empty() {
        let m = WatchlistManager::new();
        assert!(m.is_empty());
    }
    #[test]
    fn create_watchlist_increases_count() {
        let mut m = WatchlistManager::new();
        m.create_watchlist("Tech");
        assert_eq!(m.len(), 1);
    }
    #[test]
    fn remove_watchlist_decreases_count() {
        let mut m = WatchlistManager::new();
        m.create_watchlist("Tech");
        m.create_watchlist("Energy");
        assert!(m.remove_watchlist(0));
        assert_eq!(m.len(), 1);
        assert_eq!(m.get(0).unwrap().name, "Energy");
    }
    #[test]
    fn remove_invalid_returns_false() {
        let mut m = WatchlistManager::new();
        assert!(!m.remove_watchlist(0));
    }
    #[test]
    fn add_symbol_to_specific_watchlist() {
        let mut m = WatchlistManager::new();
        m.create_watchlist("Tech");
        m.create_watchlist("Energy");
        if let Some(ref mut wl) = m.get_mut(0) {
            wl.service.add_symbol(
                Symbol::parse("AAPL").unwrap(),
                Symbol::parse("QQQ").unwrap(),
            );
        }
        let p = provider();
        let snaps = m.snapshots(&p);
        assert_eq!(snaps[0].entries.len(), 1); // Tech has AAPL
        assert_eq!(snaps[1].entries.len(), 0); // Energy is empty
    }
    #[test]
    fn watchlists_are_isolated() {
        let mut m = WatchlistManager::new();
        let idx1 = m.create_watchlist("WL1");
        let idx2 = m.create_watchlist("WL2");
        m.get_mut(idx1).unwrap().service.add_symbol(
            Symbol::parse("AAPL").unwrap(),
            Symbol::parse("QQQ").unwrap(),
        );
        m.get_mut(idx2).unwrap().service.add_symbol(
            Symbol::parse("MSFT").unwrap(),
            Symbol::parse("QQQ").unwrap(),
        );
        let p = provider();
        let snaps = m.snapshots(&p);
        assert_eq!(snaps[0].entries.len(), 1);
        assert_eq!(snaps[0].entries[0].symbol.as_str(), "AAPL");
        assert_eq!(snaps[1].entries.len(), 1);
        assert_eq!(snaps[1].entries[0].symbol.as_str(), "MSFT");
    }
    #[test]
    fn set_active_changes_active() {
        let mut m = WatchlistManager::new();
        m.create_watchlist("A");
        m.create_watchlist("B");
        assert_eq!(m.active_index(), 0);
        m.set_active(1);
        assert_eq!(m.active_index(), 1);
    }
    #[test]
    fn active_mut_modifies_active() {
        let mut m = WatchlistManager::new();
        m.create_watchlist("A");
        m.create_watchlist("B");
        m.set_active(1);
        if let Some(ref mut wl) = m.active_mut() {
            wl.service.add_symbol(
                Symbol::parse("AAPL").unwrap(),
                Symbol::parse("QQQ").unwrap(),
            );
        }
        let p = provider();
        let snap = m.active_snapshot(&p).unwrap();
        assert_eq!(snap.entries.len(), 1);
    }
    #[test]
    fn find_by_name_works() {
        let mut m = WatchlistManager::new();
        m.create_watchlist("Tech");
        assert!(m.find_by_name("Tech").is_some());
        assert!(m.find_by_name("Other").is_none());
    }
    #[test]
    fn names_returns_all() {
        let mut m = WatchlistManager::new();
        m.create_watchlist("A");
        m.create_watchlist("B");
        assert_eq!(m.names(), vec!["A", "B"]);
    }
}
