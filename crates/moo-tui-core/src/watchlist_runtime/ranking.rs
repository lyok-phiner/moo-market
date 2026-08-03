//! RS1m Phase 10.B — Ranking Engine.
//!
//! Consumes immutable WatchlistSnapshot and produces deterministic RS rankings.
//! No direct DataProvider or RSStore access.

use moo_domain::{Symbol, UtcMillis};

use crate::watchlist_runtime::{WatchlistEntry, WatchlistSnapshot};

/// A single ranked entry with computed rank and metadata.
#[derive(Debug, Clone, PartialEq)]
pub struct RankedEntry {
    pub symbol: Symbol,
    pub benchmark: Symbol,
    pub rank: u32,
    pub rs_value: Option<f64>,
}

/// Immutable ranking result.
#[derive(Debug, Clone, PartialEq)]
pub struct RankingResult {
    pub ranked: Vec<RankedEntry>,
    pub generated_at: UtcMillis,
    pub total_symbols: u32,
    pub ranked_symbols: u32,
}

/// Deterministic ranking engine. Consumes only WatchlistSnapshot.
/// No direct DataProvider or RSStore access.
#[derive(Debug, Clone, Copy)]
pub struct RankingEngine;

impl RankingEngine {
    /// Rank all entries in a snapshot by RS value descending.
    /// Ties are broken by symbol name (alphabetical) for determinism.
    pub fn rank(&self, snapshot: &WatchlistSnapshot) -> RankingResult {
        let mut entries: Vec<(usize, &WatchlistEntry)> =
            snapshot.entries.iter().enumerate().collect();

        // Sort by RS value descending, then by symbol for stable ties
        entries.sort_by(|&(_, a), &(_, b)| {
            let va = a
                .latest_rs
                .as_ref()
                .and_then(|s| s.value)
                .map(|v| v.as_decimal());
            let vb = b
                .latest_rs
                .as_ref()
                .and_then(|s| s.value)
                .map(|v| v.as_decimal());
            match (va, vb) {
                (Some(va), Some(vb)) if (va - vb).abs() > f64::EPSILON => {
                    vb.partial_cmp(&va).unwrap_or(std::cmp::Ordering::Equal)
                }
                _ => a.symbol.as_str().cmp(b.symbol.as_str()),
            }
        });

        let ranked: Vec<RankedEntry> = entries
            .into_iter()
            .enumerate()
            .map(|(rank, (_, entry))| RankedEntry {
                symbol: entry.symbol.clone(),
                benchmark: entry.benchmark.clone(),
                rank: (rank + 1) as u32,
                rs_value: entry
                    .latest_rs
                    .as_ref()
                    .and_then(|s| s.value)
                    .map(|v| v.as_decimal()),
            })
            .collect();

        let ranked_symbols = ranked.iter().filter(|e| e.rs_value.is_some()).count() as u32;

        RankingResult {
            generated_at: UtcMillis::from_unix_millis(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as i64,
            ),
            total_symbols: ranked.len() as u32,
            ranked_symbols,
            ranked,
        }
    }

    /// Rank only a subset of the snapshot by matching symbol names.
    pub fn rank_subset(&self, snapshot: &WatchlistSnapshot, symbols: &[Symbol]) -> RankingResult {
        let filtered = WatchlistSnapshot {
            entries: snapshot
                .entries
                .iter()
                .filter(|e| symbols.contains(&e.symbol))
                .cloned()
                .collect(),
            generated_at: snapshot.generated_at,
        };
        self.rank(&filtered)
    }

    /// Get the top N ranked entries.
    pub fn top_n(&self, snapshot: &WatchlistSnapshot, n: usize) -> RankingResult {
        let mut result = self.rank(snapshot);
        result.ranked.truncate(n.min(result.ranked.len()));
        result.total_symbols = result.ranked.len() as u32;
        result.ranked_symbols = result.ranked_symbols.min(result.total_symbols);
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moo_domain::{RS1mSampleStatus, Rs1mValue};

    fn make_entry(symbol: &str, rs: Option<f64>) -> WatchlistEntry {
        WatchlistEntry {
            symbol: Symbol::parse(symbol).unwrap(),
            benchmark: Symbol::parse("QQQ").unwrap(),
            latest_rs: rs.map(|v| moo_domain::RS1mSample {
                symbol: Symbol::parse(symbol).unwrap(),
                benchmark: Symbol::parse("QQQ").unwrap(),
                minute_ts: UtcMillis::from_unix_millis(0),
                value: Some(Rs1mValue::try_new(v).unwrap()),
                symbol_return: Some(v),
                benchmark_return: Some(0.0),
                status: RS1mSampleStatus::Valid,
                quality: Default::default(),
            }),
            rank: None,
        }
    }

    fn make_snapshot(entries: Vec<WatchlistEntry>) -> WatchlistSnapshot {
        WatchlistSnapshot {
            generated_at: UtcMillis::from_unix_millis(0),
            entries,
        }
    }

    #[test]
    fn empty_snapshot_produces_empty_ranking() {
        let engine = RankingEngine;
        let snap = make_snapshot(vec![]);
        let result = engine.rank(&snap);
        assert!(result.ranked.is_empty());
        assert_eq!(result.total_symbols, 0);
    }

    #[test]
    fn ranking_orders_by_rs_descending() {
        let engine = RankingEngine;
        let snap = make_snapshot(vec![
            make_entry("AAPL", Some(0.005)),
            make_entry("SPY", Some(0.010)),
            make_entry("QQQ", Some(0.001)),
        ]);
        let result = engine.rank(&snap);
        assert_eq!(result.ranked.len(), 3);
        assert_eq!(result.ranked[0].symbol.as_str(), "SPY"); // highest RS
        assert_eq!(result.ranked[1].symbol.as_str(), "AAPL");
        assert_eq!(result.ranked[2].symbol.as_str(), "QQQ"); // lowest RS
    }

    #[test]
    fn tying_symbols_broken_by_symbol_name() {
        let engine = RankingEngine;
        let snap = make_snapshot(vec![
            make_entry("BBB", Some(0.005)),
            make_entry("AAA", Some(0.005)),
        ]);
        let result = engine.rank(&snap);
        assert_eq!(result.ranked[0].symbol.as_str(), "AAA"); // alphabetical tie-break
        assert_eq!(result.ranked[1].symbol.as_str(), "BBB");
    }

    #[test]
    fn symbols_without_rs_get_lowest_ranks() {
        let engine = RankingEngine;
        let snap = make_snapshot(vec![
            make_entry("AAPL", Some(0.005)),
            make_entry("MSFT", None),
        ]);
        let result = engine.rank(&snap);
        assert_eq!(result.ranked[0].symbol.as_str(), "AAPL");
        assert_eq!(result.ranked[1].symbol.as_str(), "MSFT");
        assert!(result.ranked[1].rs_value.is_none());
    }

    #[test]
    fn top_n_returns_correct_count() {
        let engine = RankingEngine;
        let snap = make_snapshot(vec![
            make_entry("A", Some(0.01)),
            make_entry("B", Some(0.02)),
            make_entry("C", Some(0.03)),
        ]);
        let result = engine.top_n(&snap, 2);
        assert_eq!(result.ranked.len(), 2);
    }

    #[test]
    fn rank_subset_filters_by_symbol() {
        let engine = RankingEngine;
        let snap = make_snapshot(vec![
            make_entry("AAPL", Some(0.005)),
            make_entry("MSFT", Some(0.010)),
            make_entry("SPY", Some(0.015)),
        ]);
        let subset = vec![
            Symbol::parse("AAPL").unwrap(),
            Symbol::parse("SPY").unwrap(),
        ];
        let result = engine.rank_subset(&snap, &subset);
        assert_eq!(result.ranked.len(), 2);
        assert!(result
            .ranked
            .iter()
            .all(|e| e.symbol.as_str() == "AAPL" || e.symbol.as_str() == "SPY"));
    }

    #[test]
    fn deterministic_across_runs() {
        let engine = RankingEngine;
        let snap = make_snapshot(vec![
            make_entry("B", Some(0.01)),
            make_entry("A", Some(0.02)),
            make_entry("C", Some(0.01)),
        ]);
        let r1 = engine.rank(&snap);
        let r2 = engine.rank(&snap);
        assert_eq!(r1.ranked, r2.ranked);
    }
}
