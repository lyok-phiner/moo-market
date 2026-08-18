use crate::{
    aggregate_session, AggregatedCandle, CandleIntervalMinutes, CanonicalCandle, DomainError,
    Security,
};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CandleDataStatus {
    Loading,
    Ready,
    Stale,
    Error,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CanonicalCandleSnapshot {
    pub symbol: Security,
    pub session: String,
    pub generation: u64,
    pub revision: u64,
    pub status: CandleDataStatus,
    pub candles: Vec<CanonicalCandle>,
    pub blank_minutes: Vec<u16>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CanonicalCandleUpdate {
    pub symbol: Security,
    pub session: String,
    pub generation: u64,
    pub revision: u64,
    pub candle: Option<CanonicalCandle>,
    pub blank_minute: Option<u16>,
}

#[derive(Debug, Clone, PartialEq)]
/// Generation-fenced authoritative chart universe. The caller supplies the
/// shared Watchlist Top-4 order; this type owns only candle-resource identity.
pub struct CandleChartUniverse {
    pub generation: u64,
    pub symbols: Vec<Security>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CandleResourceDiff {
    pub retained: Vec<Security>,
    pub added: Vec<Security>,
    pub removed: Vec<Security>,
    pub order_changed: bool,
    pub generation_advanced: bool,
}

impl CandleChartUniverse {
    pub fn new(symbols: Vec<Security>) -> Self {
        Self {
            generation: 1,
            symbols,
        }
    }

    pub fn transition(&mut self, symbols: Vec<Security>) -> CandleResourceDiff {
        let old = self.symbols.clone();
        let retained: Vec<_> = old
            .iter()
            .filter(|s| symbols.contains(s))
            .cloned()
            .collect();
        let added: Vec<_> = symbols
            .iter()
            .filter(|s| !old.contains(s))
            .cloned()
            .collect();
        let removed: Vec<_> = old
            .iter()
            .filter(|s| !symbols.contains(s))
            .cloned()
            .collect();
        let order_changed = old != symbols && added.is_empty() && removed.is_empty();
        let generation_advanced = old != symbols;
        if generation_advanced {
            self.generation = self.generation.wrapping_add(1).max(1);
        }
        self.symbols = symbols;
        CandleResourceDiff {
            retained,
            added,
            removed,
            order_changed,
            generation_advanced,
        }
    }

    pub fn accepts(&self, symbol: &Security, generation: u64) -> bool {
        generation == self.generation && self.symbols.contains(symbol)
    }
}

pub fn aggregate_snapshot(
    snapshot: &CanonicalCandleSnapshot,
    interval: CandleIntervalMinutes,
) -> Result<Vec<AggregatedCandle>, DomainError> {
    aggregate_session(&snapshot.candles, interval)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn security(code: &str) -> Security {
        Security::new(crate::Market::Us, code)
    }

    #[test]
    fn top4_diff_retain_add_remove_and_order_only_without_churn() {
        let mut universe =
            CandleChartUniverse::new(["A", "B", "C", "D"].into_iter().map(security).collect());
        let first_generation = universe.generation;
        let diff = universe.transition(["A", "B", "C", "E"].into_iter().map(security).collect());
        assert_eq!(diff.retained.len(), 3);
        assert_eq!(diff.added, vec![security("E")]);
        assert_eq!(diff.removed, vec![security("D")]);
        assert!(diff.generation_advanced);
        let generation = universe.generation;
        let order = universe.transition(["C", "A", "B", "E"].into_iter().map(security).collect());
        assert!(order.order_changed);
        assert!(order.added.is_empty() && order.removed.is_empty());
        assert_eq!(universe.generation, generation + 1);
        let noop = universe.transition(["C", "A", "B", "E"].into_iter().map(security).collect());
        assert!(!noop.generation_advanced);
        assert_eq!(universe.generation, generation + 1);
        assert!(!universe.accepts(&security("D"), first_generation));
        assert!(universe.accepts(&security("C"), universe.generation));
    }
}
