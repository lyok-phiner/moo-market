//! RS1m Phase 10.E — Scanner & Filters.
//!
//! Scanner framework on top of RankingResult.
//! Stateless, deterministic, no direct access to services/stores.

use crate::watchlist_runtime::{RankedEntry, RankingResult};

/// A filter rule that selects entries from a RankingResult.
pub trait ScanFilter: std::fmt::Debug {
    /// Apply the filter to the ranking result, returning matching indices.
    fn apply(&self, result: &RankingResult) -> Vec<RankedEntry>;
}

/// Filter: top N entries by rank.
#[derive(Debug, Clone, Copy)]
pub struct TopFilter {
    pub count: usize,
}

impl ScanFilter for TopFilter {
    fn apply(&self, result: &RankingResult) -> Vec<RankedEntry> {
        result.ranked.iter().take(self.count).cloned().collect()
    }
}

/// Filter: bottom N entries by rank (worst RS).
#[derive(Debug, Clone, Copy)]
pub struct BottomFilter {
    pub count: usize,
}

impl ScanFilter for BottomFilter {
    fn apply(&self, result: &RankingResult) -> Vec<RankedEntry> {
        result
            .ranked
            .iter()
            .rev()
            .take(self.count)
            .cloned()
            .collect()
    }
}

/// Filter: entries where RS value crosses a threshold.
#[derive(Debug, Clone, Copy)]
pub struct ThresholdFilter {
    pub min_rs: Option<f64>,
    pub max_rs: Option<f64>,
}

impl ScanFilter for ThresholdFilter {
    fn apply(&self, result: &RankingResult) -> Vec<RankedEntry> {
        result
            .ranked
            .iter()
            .filter(|e| {
                e.rs_value.is_some_and(|v| {
                    let above_min = self.min_rs.is_none_or(|min| v >= min);
                    let below_max = self.max_rs.is_none_or(|max| v <= max);
                    above_min && below_max
                })
            })
            .cloned()
            .collect()
    }
}

/// Filter: entries with positive RS (outperformance).
#[derive(Debug, Clone, Copy)]
pub struct PositiveRSFilter;

impl ScanFilter for PositiveRSFilter {
    fn apply(&self, result: &RankingResult) -> Vec<RankedEntry> {
        result
            .ranked
            .iter()
            .filter(|e| e.rs_value.is_some_and(|v| v > 0.0))
            .cloned()
            .collect()
    }
}

/// Filter: entries with negative RS (underperformance).
#[derive(Debug, Clone, Copy)]
pub struct NegativeRSFilter;

impl ScanFilter for NegativeRSFilter {
    fn apply(&self, result: &RankingResult) -> Vec<RankedEntry> {
        result
            .ranked
            .iter()
            .filter(|e| e.rs_value.is_some_and(|v| v < 0.0))
            .cloned()
            .collect()
    }
}

/// Filter: entries matching a specific benchmark.
#[derive(Debug, Clone)]
pub struct BenchmarkFilter {
    pub benchmark: String,
}

impl ScanFilter for BenchmarkFilter {
    fn apply(&self, result: &RankingResult) -> Vec<RankedEntry> {
        result
            .ranked
            .iter()
            .filter(|e| e.benchmark.as_str() == self.benchmark)
            .cloned()
            .collect()
    }
}

/// Composite filter: combines multiple filters (AND logic).
#[derive(Debug)]
pub struct AndFilter {
    pub filters: Vec<Box<dyn ScanFilter>>,
}

impl ScanFilter for AndFilter {
    fn apply(&self, result: &RankingResult) -> Vec<RankedEntry> {
        let mut filtered: Vec<RankedEntry> = result.ranked.clone();
        for f in &self.filters {
            let interim = RankingResult {
                ranked: filtered,
                ..result.clone()
            };
            filtered = f.apply(&interim);
        }
        filtered
    }
}

/// Stateless scanner engine. Consumes only RankingResult.
/// No direct access to WatchlistService, DataProvider, SessionCache, or RSStore.
#[derive(Debug, Clone, Copy)]
pub struct ScannerEngine;

impl ScannerEngine {
    /// Execute a single filter against a ranking result.
    pub fn scan(&self, result: &RankingResult, filter: &dyn ScanFilter) -> Vec<RankedEntry> {
        filter.apply(result)
    }

    /// Execute multiple filters and return named result sets.
    pub fn scan_many<'a>(
        &self,
        result: &RankingResult,
        filters: &[(&'a str, &'a dyn ScanFilter)],
    ) -> Vec<(&'a str, Vec<RankedEntry>)> {
        filters
            .iter()
            .map(|(name, filter)| (*name, filter.apply(result)))
            .collect()
    }

    /// Count entries matching a filter.
    pub fn count(&self, result: &RankingResult, filter: &dyn ScanFilter) -> usize {
        filter.apply(result).len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moo_domain::{Symbol, UtcMillis};

    fn result() -> RankingResult {
        let symbols = ["AAPL", "MSFT", "GOOG", "SPY", "QQQ"];
        let values = [0.005, -0.003, 0.010, -0.001, 0.002];
        let ranked: Vec<RankedEntry> = symbols
            .iter()
            .enumerate()
            .map(|(i, sym)| {
                let v = values[i];
                RankedEntry {
                    symbol: Symbol::parse(sym).unwrap(),
                    benchmark: Symbol::parse("QQQ").unwrap(),
                    rank: (i + 1) as u32,
                    rs_value: Some(v),
                }
            })
            .collect();
        RankingResult {
            generated_at: UtcMillis::from_unix_millis(0),
            total_symbols: symbols.len() as u32,
            ranked_symbols: symbols.len() as u32,
            ranked,
        }
    }

    #[test]
    fn top_filter_works() {
        let r = result();
        let e = ScannerEngine;
        assert_eq!(e.scan(&r, &TopFilter { count: 2 }).len(), 2);
    }
    #[test]
    fn top_filter_returns_highest_rank() {
        let r = result();
        let e = ScannerEngine;
        let res = e.scan(&r, &TopFilter { count: 1 });
        assert_eq!(res[0].symbol.as_str(), "AAPL");
    }
    #[test]
    fn bottom_filter_works() {
        let r = result();
        let e = ScannerEngine;
        let res = e.scan(&r, &BottomFilter { count: 2 });
        assert_eq!(res.len(), 2);
        assert_eq!(res[0].symbol.as_str(), "QQQ");
    } // last by rank
    #[test]
    fn positive_rs_filter() {
        let r = result();
        let e = ScannerEngine;
        let res = e.scan(&r, &PositiveRSFilter);
        assert_eq!(res.len(), 3);
        assert!(res.iter().all(|e| e.rs_value.unwrap() > 0.0));
    }
    #[test]
    fn negative_rs_filter() {
        let r = result();
        let e = ScannerEngine;
        let res = e.scan(&r, &NegativeRSFilter);
        assert_eq!(res.len(), 2);
        assert!(res.iter().all(|e| e.rs_value.unwrap() < 0.0));
    }
    #[test]
    fn threshold_filter() {
        let r = result();
        let e = ScannerEngine;
        let res = e.scan(
            &r,
            &ThresholdFilter {
                min_rs: Some(0.0),
                max_rs: None,
            },
        );
        assert!(res.iter().all(|e| e.rs_value.unwrap() >= 0.0));
    }
    #[test]
    fn benchmark_filter() {
        let r = result();
        let e = ScannerEngine;
        let res = e.scan(
            &r,
            &BenchmarkFilter {
                benchmark: "QQQ".into(),
            },
        );
        assert_eq!(res.len(), 5);
    }
    #[test]
    fn and_filter_combines() {
        let r = result();
        let e = ScannerEngine;
        let and = AndFilter {
            filters: vec![Box::new(PositiveRSFilter), Box::new(TopFilter { count: 2 })],
        };
        let res = e.scan(&r, &and);
        assert_eq!(res.len(), 2);
    }
    #[test]
    fn scan_many_returns_named_results() {
        let r = result();
        let e = ScannerEngine;
        let res = e.scan_many(
            &r,
            &[
                ("top3", &TopFilter { count: 3 } as &dyn ScanFilter),
                ("bottom2", &BottomFilter { count: 2 }),
            ],
        );
        assert_eq!(res.len(), 2);
        assert_eq!(res[0].0, "top3");
        assert_eq!(res[0].1.len(), 3);
    }
    #[test]
    fn count_matches_filtered() {
        let r = result();
        let e = ScannerEngine;
        assert_eq!(e.count(&r, &PositiveRSFilter), 3);
    }
    #[test]
    fn deterministic_across_runs() {
        let r = result();
        let e = ScannerEngine;
        let a = e.scan(&r, &TopFilter { count: 3 });
        let b = e.scan(&r, &TopFilter { count: 3 });
        assert_eq!(a, b);
    }
}
