use std::{
    collections::{HashMap, HashSet},
    time::Instant,
};

use crate::tui::local_time::format_local_now;
use moo::SymbolView;

const DEFAULT_GAP_VIOLATION_SECS: u64 = 120;

#[derive(Debug, Clone, Default)]
pub struct DataIntegritySnapshot {
    pub duplicate_events: u64,
    pub gap_violations: u64,
    pub integrity_alarm: Option<String>,
}

#[derive(Debug, Clone)]
pub struct DataIntegrity {
    duplicate_events: u64,
    gap_violations: u64,
    last_price_by_symbol: HashMap<String, String>,
    last_update_time_by_symbol: HashMap<String, String>,
    last_event_at_by_symbol: HashMap<String, Instant>,
    initial_handoff_by_symbol: HashSet<String>,
    gap_threshold_secs: u64,
    session_generation: u64,
    integrity_alarm: Option<String>,
}

impl Default for DataIntegrity {
    fn default() -> Self {
        Self {
            duplicate_events: 0,
            gap_violations: 0,
            last_price_by_symbol: HashMap::new(),
            last_update_time_by_symbol: HashMap::new(),
            last_event_at_by_symbol: HashMap::new(),
            initial_handoff_by_symbol: HashSet::new(),
            gap_threshold_secs: DEFAULT_GAP_VIOLATION_SECS,
            session_generation: 0,
            integrity_alarm: None,
        }
    }
}

impl DataIntegrity {
    pub fn begin_session(&mut self, generation: u64) {
        if self.session_generation != generation {
            self.session_generation = generation;
            self.last_price_by_symbol.clear();
            self.last_update_time_by_symbol.clear();
            self.last_event_at_by_symbol.clear();
            self.initial_handoff_by_symbol.clear();
        }
    }

    pub fn check_initial(&mut self, view: &SymbolView, now: Instant) -> bool {
        let symbol = crate::tui::display_code::display_security(&view.symbol);
        self.initial_handoff_by_symbol.insert(symbol);
        self.check(view, now)
    }

    /// Check a SymbolView for integrity violations. Returns whether the view caused a change.
    pub fn check(&mut self, view: &SymbolView, now: Instant) -> bool {
        let symbol = crate::tui::display_code::display_security(&view.symbol);
        let price = view.quote.as_ref().and_then(|q| q.last_price.as_deref());
        let update_time = match view.quote.as_ref().and_then(|q| q.update_time.as_deref()) {
            Some(t) => t,
            None => return false,
        };
        let mut changed = false;

        // --- Duplicate detection ---
        if let (Some(cur_price), Some(prev_price), Some(prev_time)) = (
            price,
            self.last_price_by_symbol.get(&symbol),
            self.last_update_time_by_symbol.get(&symbol),
        ) {
            if cur_price == prev_price
                && update_time == prev_time
                && !self.initial_handoff_by_symbol.remove(&symbol)
            {
                self.duplicate_events = self.duplicate_events.saturating_add(1);
                let local = format_local_now();
                self.integrity_alarm = Some(format!(
                    "duplicate tick {symbol} · market {update_time} · local {local}"
                ));
                changed = true;
            }
        }

        // --- Gap-violation detection ---
        let gap_violation = if let Some(last_event_at) = self.last_event_at_by_symbol.get(&symbol) {
            let gap = now.saturating_duration_since(*last_event_at).as_secs();
            gap > self.gap_threshold_secs
        } else {
            false
        };
        if gap_violation {
            self.gap_violations = self.gap_violations.saturating_add(1);
            if self.integrity_alarm.is_none() {
                let local = format_local_now();
                self.integrity_alarm = Some(format!(
                    "gap violation {symbol} >{}s · local {local}",
                    self.gap_threshold_secs
                ));
            }
            changed = true;
        }

        // Update per-symbol state
        if let Some(p) = price {
            self.last_price_by_symbol
                .insert(symbol.clone(), p.to_string());
        }
        self.last_update_time_by_symbol
            .insert(symbol.clone(), update_time.to_string());
        self.last_event_at_by_symbol.insert(symbol, now);

        changed
    }

    /// Clear the integrity alarm (e.g., on manual reload).
    pub fn clear_alarm(&mut self) {
        self.integrity_alarm = None;
    }

    pub fn snapshot(&self) -> DataIntegritySnapshot {
        DataIntegritySnapshot {
            duplicate_events: self.duplicate_events,
            gap_violations: self.gap_violations,
            integrity_alarm: self.integrity_alarm.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moo::{FeedDataStatus, Market, QuoteView, Security, SymbolDisplay, SymbolFeedStatus};

    fn view(symbol: &str, price: &str, time: &str) -> SymbolView {
        let parts: Vec<&str> = symbol.splitn(2, '.').collect();
        let (market, code) = if parts.len() == 2 {
            (parts[0], parts[1])
        } else {
            ("US", symbol)
        };
        SymbolView {
            symbol: Security::new(Market::Us, code),
            display: SymbolDisplay {
                market: market.to_string(),
                code: code.to_string(),
                name: Some(code.to_string()),
                label: symbol.to_string(),
            },
            quote: Some(QuoteView {
                last_price: Some(price.to_string()),
                update_time: Some(time.to_string()),
                open_price: None,
                high_price: None,
                low_price: None,
                prev_close_price: None,
                volume: None,
                turnover: None,
                change: None,
                change_rate: None,
            }),
            feed_status: SymbolFeedStatus {
                basic_quote: FeedDataStatus::Live,
                order_book: FeedDataStatus::NotRequested,
                ticker: FeedDataStatus::NotRequested,
                timeline: FeedDataStatus::NotRequested,
                kline: Vec::new(),
            },
            freshness: None,
            warnings: Vec::new(),
            rolling_3m_pct: None,
        }
    }

    #[test]
    fn same_timestamp_new_session_resets_baseline() {
        let mut state = DataIntegrity::default();
        let now = Instant::now();
        state.begin_session(1);
        state.check(&view("US.AAPL", "100", "t1"), now);
        state.begin_session(2);
        assert!(!state.check(&view("US.AAPL", "100", "t1"), now));
        assert_eq!(state.snapshot().duplicate_events, 0);
    }

    #[test]
    fn duplicate_detection_same_price_and_time() {
        let mut integrity = DataIntegrity::default();
        let start = Instant::now();
        integrity.check(&view("US.AAPL", "100.00", "2026-07-10 10:00:00"), start);
        integrity.check(&view("US.AAPL", "100.00", "2026-07-10 10:00:00"), start);
        let snap = integrity.snapshot();
        assert_eq!(snap.duplicate_events, 1);
        assert!(snap.integrity_alarm.unwrap().contains("duplicate"));
    }

    #[test]
    fn gap_violation_detected_after_threshold() {
        let mut integrity = DataIntegrity::default();
        let start = Instant::now();
        integrity.check(&view("US.AAPL", "100.00", "2026-07-10 10:00:00"), start);
        integrity.check(
            &view("US.AAPL", "101.00", "2026-07-10 10:02:01"),
            start + std::time::Duration::from_secs(121),
        );
        let snap = integrity.snapshot();
        assert_eq!(snap.gap_violations, 1);
        assert!(snap.integrity_alarm.unwrap().contains("gap violation"));
    }

    #[test]
    fn no_false_gap_violation_within_threshold() {
        let mut integrity = DataIntegrity::default();
        let start = Instant::now();
        integrity.check(&view("US.AAPL", "100.00", "2026-07-10 10:00:00"), start);
        let changed = integrity.check(
            &view("US.AAPL", "101.00", "2026-07-10 10:01:00"),
            start + std::time::Duration::from_secs(59),
        );
        assert!(!changed);
        assert_eq!(integrity.snapshot().gap_violations, 0);
    }

    #[test]
    fn clear_alarm_resets_state() {
        let mut integrity = DataIntegrity::default();
        let start = Instant::now();
        integrity.check(&view("US.AAPL", "100.00", "2026-07-10 10:00:00"), start);
        integrity.check(&view("US.AAPL", "100.00", "2026-07-10 10:00:00"), start);
        assert!(integrity.snapshot().integrity_alarm.is_some());
        integrity.clear_alarm();
        assert!(integrity.snapshot().integrity_alarm.is_none());
    }
}
