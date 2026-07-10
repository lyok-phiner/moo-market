use std::{collections::HashMap, time::Duration, time::Instant};

use crate::{Market, Security, SymbolView};

const DEFAULT_STALL_THRESHOLD_MS: u64 = 5000;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LiveEventDiagnosticsSnapshot {
    pub total_symbol_updates: u64,
    pub reconnect_count: u64,
    pub non_monotonic_updates: u64,
    pub last_event_age_ms: Option<u128>,
    pub max_event_gap_ms: Option<u128>,
    pub last_reconnect_message: Option<String>,
    pub is_stalled: bool,
    pub stall_count: u64,
    pub stall_threshold_ms: u128,
}

#[derive(Debug, Clone)]
pub struct LiveEventDiagnostics {
    total_symbol_updates: u64,
    reconnect_count: u64,
    non_monotonic_updates: u64,
    last_event_at: Option<Instant>,
    max_event_gap_ms: Option<u128>,
    last_reconnect_message: Option<String>,
    last_quote_time_by_symbol: HashMap<String, String>,
    stall_count: u64,
    was_stalled: bool,
    stall_threshold: Duration,
}

impl Default for LiveEventDiagnostics {
    fn default() -> Self {
        Self {
            total_symbol_updates: 0,
            reconnect_count: 0,
            non_monotonic_updates: 0,
            last_event_at: None,
            max_event_gap_ms: None,
            last_reconnect_message: None,
            last_quote_time_by_symbol: HashMap::new(),
            stall_count: 0,
            was_stalled: false,
            stall_threshold: Duration::from_millis(DEFAULT_STALL_THRESHOLD_MS),
        }
    }
}

impl LiveEventDiagnostics {
    pub fn record_connected(&mut self) {
        self.last_reconnect_message = None;
    }

    pub fn record_reconnecting(&mut self, message: &str) {
        self.reconnect_count = self.reconnect_count.saturating_add(1);
        self.last_reconnect_message = Some(message.to_string());
        // Reset event timer: during transport failure, no events expected.
        self.last_event_at = None;
        self.was_stalled = false;
    }

    pub fn record_symbol_view(&mut self, view: &SymbolView, now: Instant) {
        self.total_symbol_updates = self.total_symbol_updates.saturating_add(1);
        if let Some(previous) = self.last_event_at.replace(now) {
            let gap = now.saturating_duration_since(previous).as_millis();
            self.max_event_gap_ms = Some(self.max_event_gap_ms.unwrap_or(0).max(gap));
        }
        self.was_stalled = false;

        let Some(update_time) = view
            .quote
            .as_ref()
            .and_then(|quote| quote.update_time.as_ref())
        else {
            return;
        };
        let symbol = format_symbol(&view.symbol);
        if let Some(previous) = self.last_quote_time_by_symbol.get(&symbol) {
            if update_time < previous {
                self.non_monotonic_updates = self.non_monotonic_updates.saturating_add(1);
            }
        }
        self.last_quote_time_by_symbol
            .insert(symbol, update_time.clone());
    }

    /// Evaluate stall state based on elapsed time since last event.
    /// Increments stall_count on transition to stalled.
    pub fn update_stall_state(&mut self, now: Instant) {
        let is_stalled = self
            .last_event_at
            .map(|last| now.saturating_duration_since(last) > self.stall_threshold)
            .unwrap_or(false);
        if is_stalled && !self.was_stalled {
            self.stall_count = self.stall_count.saturating_add(1);
        }
        self.was_stalled = is_stalled;
    }

    pub fn snapshot_at(&self, now: Instant) -> LiveEventDiagnosticsSnapshot {
        let last_event_age_ms = self
            .last_event_at
            .map(|instant| now.saturating_duration_since(instant).as_millis());
        let is_stalled = last_event_age_ms
            .map(|age| age > self.stall_threshold.as_millis())
            .unwrap_or(false);
        LiveEventDiagnosticsSnapshot {
            total_symbol_updates: self.total_symbol_updates,
            reconnect_count: self.reconnect_count,
            non_monotonic_updates: self.non_monotonic_updates,
            last_event_age_ms,
            max_event_gap_ms: self.max_event_gap_ms,
            last_reconnect_message: self.last_reconnect_message.clone(),
            is_stalled,
            stall_count: self.stall_count,
            stall_threshold_ms: self.stall_threshold.as_millis(),
        }
    }
}

fn format_symbol(security: &Security) -> String {
    let market = match &security.market {
        Market::Us => "US".to_string(),
        Market::Hk => "HK".to_string(),
        Market::Cn => "CN".to_string(),
        Market::Unknown(value) => value.clone(),
    };
    format!("{market}.{}", security.code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FeedDataStatus, QuoteView, SymbolDisplay, SymbolFeedStatus};

    fn view(update_time: &str) -> SymbolView {
        SymbolView {
            symbol: Security::new(Market::Us, "AAPL"),
            display: SymbolDisplay {
                market: "US".to_string(),
                code: "AAPL".to_string(),
                name: Some("AAPL".to_string()),
                label: "US.AAPL".to_string(),
            },
            quote: Some(QuoteView {
                last_price: Some("101.000000".to_string()),
                open_price: None,
                high_price: None,
                low_price: None,
                prev_close_price: None,
                volume: None,
                turnover: None,
                change: None,
                change_rate: None,
                update_time: Some(update_time.to_string()),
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
        }
    }

    #[test]
    fn diagnostics_track_gaps_reconnects_and_non_monotonic_updates() {
        let mut diagnostics = LiveEventDiagnostics::default();
        let start = Instant::now();
        diagnostics.record_symbol_view(&view("2026-07-10 10:00:02"), start);
        diagnostics.record_symbol_view(
            &view("2026-07-10 10:00:01"),
            start + Duration::from_millis(25),
        );
        diagnostics.record_reconnecting("closed");
        let snapshot = diagnostics.snapshot_at(start + Duration::from_millis(40));
        assert_eq!(snapshot.total_symbol_updates, 2);
        assert_eq!(snapshot.non_monotonic_updates, 1);
        assert_eq!(snapshot.reconnect_count, 1);
        assert_eq!(snapshot.max_event_gap_ms, Some(25));
        // last_event_age is None because record_reconnecting clears the event timer
        assert_eq!(snapshot.last_event_age_ms, None);
        assert_eq!(snapshot.last_reconnect_message.as_deref(), Some("closed"));
        diagnostics.record_connected();
        assert_eq!(diagnostics.snapshot_at(start).last_reconnect_message, None);
    }

    #[test]
    fn stall_detection_counts_stall_transitions() {
        let mut diagnostics = LiveEventDiagnostics::default();
        let start = Instant::now();

        // No events yet => no stall (was_stalled stays false)
        diagnostics.update_stall_state(start + Duration::from_millis(100));
        assert_eq!(diagnostics.stall_count, 0);
        assert!(
            !diagnostics
                .snapshot_at(start + Duration::from_millis(100))
                .is_stalled
        );

        // First event at t=0
        diagnostics.record_symbol_view(&view("2026-07-10 10:00:00"), start);
        diagnostics.update_stall_state(start);
        assert_eq!(diagnostics.stall_count, 0);

        // Still within threshold (4s < 5s)
        diagnostics.update_stall_state(start + Duration::from_millis(4000));
        assert_eq!(diagnostics.stall_count, 0);
        assert!(
            !diagnostics
                .snapshot_at(start + Duration::from_millis(4000))
                .is_stalled
        );

        // Exceed threshold (6s > 5s) => first stall
        diagnostics.update_stall_state(start + Duration::from_millis(6000));
        assert_eq!(diagnostics.stall_count, 1);
        assert!(
            diagnostics
                .snapshot_at(start + Duration::from_millis(6000))
                .is_stalled
        );

        // Still stalled => no new count
        diagnostics.update_stall_state(start + Duration::from_millis(7000));
        assert_eq!(diagnostics.stall_count, 1);

        // New event clears stall
        diagnostics.record_symbol_view(
            &view("2026-07-10 10:00:10"),
            start + Duration::from_millis(7000),
        );
        diagnostics.update_stall_state(start + Duration::from_millis(7000));
        assert!(
            !diagnostics
                .snapshot_at(start + Duration::from_millis(7000))
                .is_stalled
        );
        assert_eq!(diagnostics.stall_count, 1);

        // Stall again
        diagnostics.update_stall_state(start + Duration::from_millis(13000));
        assert_eq!(diagnostics.stall_count, 2);
        assert!(
            diagnostics
                .snapshot_at(start + Duration::from_millis(13000))
                .is_stalled
        );
    }

    #[test]
    fn reconnect_resets_stall_state() {
        let mut diagnostics = LiveEventDiagnostics::default();
        let start = Instant::now();

        diagnostics.record_symbol_view(&view("2026-07-10 10:00:00"), start);
        diagnostics.update_stall_state(start + Duration::from_millis(6000));
        assert_eq!(diagnostics.stall_count, 1);

        // Reconnecting resets stall tracking without increment
        diagnostics.record_reconnecting("closed");
        diagnostics.update_stall_state(start + Duration::from_millis(6000));
        assert!(
            !diagnostics
                .snapshot_at(start + Duration::from_millis(6000))
                .is_stalled
        );
        assert_eq!(diagnostics.stall_count, 1);
    }

    #[test]
    fn snapshot_reflects_stall_threshold() {
        let mut diagnostics = LiveEventDiagnostics::default();
        let start = Instant::now();
        diagnostics.record_symbol_view(&view("2026-07-10 10:00:00"), start);
        diagnostics.update_stall_state(start + Duration::from_millis(50000));
        let snap = diagnostics.snapshot_at(start + Duration::from_millis(50000));
        assert!(snap.is_stalled);
        assert_eq!(snap.stall_count, 1);
        assert_eq!(snap.stall_threshold_ms, 5000);
    }
}
