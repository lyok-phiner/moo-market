use std::{collections::HashMap, time::Instant};

use crate::{Market, Security, SymbolView};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LiveEventDiagnosticsSnapshot {
    pub total_symbol_updates: u64,
    pub reconnect_count: u64,
    pub non_monotonic_updates: u64,
    pub last_event_age_ms: Option<u128>,
    pub max_event_gap_ms: Option<u128>,
    pub last_reconnect_message: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct LiveEventDiagnostics {
    total_symbol_updates: u64,
    reconnect_count: u64,
    non_monotonic_updates: u64,
    last_event_at: Option<Instant>,
    max_event_gap_ms: Option<u128>,
    last_reconnect_message: Option<String>,
    last_quote_time_by_symbol: HashMap<String, String>,
}

impl LiveEventDiagnostics {
    pub fn record_connected(&mut self) {
        self.last_reconnect_message = None;
    }

    pub fn record_reconnecting(&mut self, message: &str) {
        self.reconnect_count = self.reconnect_count.saturating_add(1);
        self.last_reconnect_message = Some(message.to_string());
    }

    pub fn record_symbol_view(&mut self, view: &SymbolView, now: Instant) {
        self.total_symbol_updates = self.total_symbol_updates.saturating_add(1);
        if let Some(previous) = self.last_event_at.replace(now) {
            let gap = now.saturating_duration_since(previous).as_millis();
            self.max_event_gap_ms = Some(self.max_event_gap_ms.unwrap_or(0).max(gap));
        }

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

    pub fn snapshot_at(&self, now: Instant) -> LiveEventDiagnosticsSnapshot {
        LiveEventDiagnosticsSnapshot {
            total_symbol_updates: self.total_symbol_updates,
            reconnect_count: self.reconnect_count,
            non_monotonic_updates: self.non_monotonic_updates,
            last_event_age_ms: self
                .last_event_at
                .map(|instant| now.saturating_duration_since(instant).as_millis()),
            max_event_gap_ms: self.max_event_gap_ms,
            last_reconnect_message: self.last_reconnect_message.clone(),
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
    use std::time::Duration;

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
        assert_eq!(snapshot.last_event_age_ms, Some(15));
        assert_eq!(snapshot.last_reconnect_message.as_deref(), Some("closed"));
        diagnostics.record_connected();
        assert_eq!(diagnostics.snapshot_at(start).last_reconnect_message, None);
    }
}
