use std::{collections::HashMap, time::Duration, time::Instant};

use crate::{Market, Security, SymbolView};

const DEFAULT_STALL_THRESHOLD_MS: u64 = 5000;
const DEFAULT_RECOVERY_THRESHOLD_MS: u64 = 30000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LiveSessionHealth {
    #[default]
    Healthy,
    Reconnecting,
    Stalled,
    Recovering,
}

impl LiveSessionHealth {
    pub fn as_str(self) -> &'static str {
        match self {
            LiveSessionHealth::Healthy => "healthy",
            LiveSessionHealth::Reconnecting => "reconnecting",
            LiveSessionHealth::Stalled => "stalled",
            LiveSessionHealth::Recovering => "recovering",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LiveEventDiagnosticsSnapshot {
    pub total_symbol_updates: u64,
    pub reconnect_count: u64,
    pub non_monotonic_updates: u64,
    pub last_event_age_ms: Option<u128>,
    pub max_event_gap_ms: Option<u128>,
    pub last_reconnect_message: Option<String>,
    pub event_latency_min_ms: Option<u128>,
    pub event_latency_max_ms: Option<u128>,
    pub event_latency_avg_ms: Option<u128>,
    pub is_stalled: bool,
    pub stall_count: u64,
    pub stall_threshold_ms: u128,
    pub health: LiveSessionHealth,
    pub recovery_attempt_count: u64,
    pub recovery_threshold_ms: u128,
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
    latency_min_ms: Option<u128>,
    latency_max_ms: Option<u128>,
    latency_total_us: u128,
    latency_count: u64,
    stall_count: u64,
    was_stalled: bool,
    stall_threshold: Duration,
    health: LiveSessionHealth,
    recovery_threshold: Duration,
    recovery_attempt_count: u64,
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
            latency_min_ms: None,
            latency_max_ms: None,
            latency_total_us: 0,
            latency_count: 0,
            stall_count: 0,
            was_stalled: false,
            stall_threshold: Duration::from_millis(DEFAULT_STALL_THRESHOLD_MS),
            health: LiveSessionHealth::Healthy,
            recovery_threshold: Duration::from_millis(DEFAULT_RECOVERY_THRESHOLD_MS),
            recovery_attempt_count: 0,
        }
    }
}

impl LiveEventDiagnostics {
    pub fn record_connected(&mut self) {
        self.last_reconnect_message = None;
        if self.health == LiveSessionHealth::Reconnecting {
            self.health = LiveSessionHealth::Healthy;
        }
    }

    pub fn record_reconnecting(&mut self, message: &str) {
        self.reconnect_count = self.reconnect_count.saturating_add(1);
        self.last_reconnect_message = Some(message.to_string());
        self.last_event_at = None;
        self.was_stalled = false;
        self.health = LiveSessionHealth::Reconnecting;
    }

    pub fn record_symbol_view(&mut self, view: &SymbolView, now: Instant) {
        self.total_symbol_updates = self.total_symbol_updates.saturating_add(1);
        if let Some(previous) = self.last_event_at.replace(now) {
            let gap = now.saturating_duration_since(previous).as_millis();
            self.max_event_gap_ms = Some(self.max_event_gap_ms.unwrap_or(0).max(gap));
        }
        self.was_stalled = false;
        if self.health == LiveSessionHealth::Stalled || self.health == LiveSessionHealth::Recovering
        {
            self.health = LiveSessionHealth::Healthy;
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

    pub fn update_stall_state(&mut self, now: Instant) {
        let is_stalled = self
            .last_event_at
            .map(|last| now.saturating_duration_since(last) > self.stall_threshold)
            .unwrap_or(false);
        if is_stalled && !self.was_stalled {
            self.stall_count = self.stall_count.saturating_add(1);
        }
        self.was_stalled = is_stalled;
        if is_stalled && self.health == LiveSessionHealth::Healthy {
            self.health = LiveSessionHealth::Stalled;
        }
    }

    pub fn should_attempt_recovery(&self, now: Instant) -> bool {
        if self.health != LiveSessionHealth::Stalled {
            return false;
        }
        let stalled_duration = self
            .last_event_at
            .map(|last| now.saturating_duration_since(last));
        match stalled_duration {
            Some(duration) => duration >= self.recovery_threshold,
            None => false,
        }
    }

    pub fn record_recovery_attempt(&mut self) {
        self.recovery_attempt_count = self.recovery_attempt_count.saturating_add(1);
        self.health = LiveSessionHealth::Recovering;
        self.last_event_at = None;
        self.was_stalled = false;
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
            health: self.health,
            recovery_attempt_count: self.recovery_attempt_count,
            recovery_threshold_ms: self.recovery_threshold.as_millis(),
            event_latency_min_ms: self.latency_min_ms,
            event_latency_max_ms: self.latency_max_ms,
            event_latency_avg_ms: if self.latency_count > 0 {
                Some(self.latency_total_us / 1000 / self.latency_count as u128)
            } else {
                None
            },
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
        let mut d = LiveEventDiagnostics::default();
        let start = Instant::now();
        d.record_symbol_view(&view("2026-07-10 10:00:02"), start);
        d.record_symbol_view(
            &view("2026-07-10 10:00:01"),
            start + Duration::from_millis(25),
        );
        d.record_reconnecting("closed");
        let snap = d.snapshot_at(start + Duration::from_millis(40));
        assert_eq!(snap.total_symbol_updates, 2);
        assert_eq!(snap.non_monotonic_updates, 1);
        assert_eq!(snap.reconnect_count, 1);
        assert_eq!(snap.max_event_gap_ms, Some(25));
        assert_eq!(snap.last_event_age_ms, None);
        assert_eq!(snap.last_reconnect_message.as_deref(), Some("closed"));
        d.record_connected();
        assert_eq!(d.snapshot_at(start).last_reconnect_message, None);
    }

    #[test]
    fn stall_detection_counts_stall_transitions() {
        let mut d = LiveEventDiagnostics::default();
        let start = Instant::now();
        d.record_symbol_view(&view("2026-07-10 10:00:00"), start);
        d.update_stall_state(start);
        assert_eq!(d.stall_count, 0);
        d.update_stall_state(start + Duration::from_millis(4000));
        assert_eq!(d.stall_count, 0);
        assert!(
            !d.snapshot_at(start + Duration::from_millis(4000))
                .is_stalled
        );
        d.update_stall_state(start + Duration::from_millis(6000));
        assert_eq!(d.stall_count, 1);
        assert!(
            d.snapshot_at(start + Duration::from_millis(6000))
                .is_stalled
        );
        d.update_stall_state(start + Duration::from_millis(7000));
        assert_eq!(d.stall_count, 1);
        d.record_symbol_view(
            &view("2026-07-10 10:00:10"),
            start + Duration::from_millis(7000),
        );
        d.update_stall_state(start + Duration::from_millis(7000));
        assert!(
            !d.snapshot_at(start + Duration::from_millis(7000))
                .is_stalled
        );
        assert_eq!(d.stall_count, 1);
        d.update_stall_state(start + Duration::from_millis(13000));
        assert_eq!(d.stall_count, 2);
    }

    #[test]
    fn reconnect_resets_stall_state() {
        let mut d = LiveEventDiagnostics::default();
        let start = Instant::now();
        d.record_symbol_view(&view("2026-07-10 10:00:00"), start);
        d.update_stall_state(start + Duration::from_millis(6000));
        assert_eq!(d.stall_count, 1);
        d.record_reconnecting("closed");
        d.update_stall_state(start + Duration::from_millis(6000));
        assert!(
            !d.snapshot_at(start + Duration::from_millis(6000))
                .is_stalled
        );
        assert_eq!(d.stall_count, 1);
    }

    #[test]
    fn snapshot_reflects_stall_threshold() {
        let mut d = LiveEventDiagnostics::default();
        let start = Instant::now();
        d.record_symbol_view(&view("2026-07-10 10:00:00"), start);
        d.update_stall_state(start + Duration::from_millis(50000));
        let snap = d.snapshot_at(start + Duration::from_millis(50000));
        assert!(snap.is_stalled);
        assert_eq!(snap.stall_count, 1);
        assert_eq!(snap.stall_threshold_ms, 5000);
    }

    #[test]
    fn health_state_transitions_healthy_to_stalled_to_healthy() {
        let mut d = LiveEventDiagnostics::default();
        let start = Instant::now();
        assert_eq!(d.health, LiveSessionHealth::Healthy);
        d.record_symbol_view(&view("2026-07-10 10:00:00"), start);
        assert_eq!(d.health, LiveSessionHealth::Healthy);
        d.update_stall_state(start + Duration::from_millis(6000));
        assert_eq!(d.health, LiveSessionHealth::Stalled);
        d.record_symbol_view(
            &view("2026-07-10 10:00:10"),
            start + Duration::from_millis(6000),
        );
        assert_eq!(d.health, LiveSessionHealth::Healthy);
    }

    #[test]
    fn health_state_transitions_healthy_to_reconnecting_to_healthy() {
        let mut d = LiveEventDiagnostics::default();
        let start = Instant::now();
        d.record_symbol_view(&view("2026-07-10 10:00:00"), start);
        d.record_reconnecting("closed");
        assert_eq!(d.health, LiveSessionHealth::Reconnecting);
        d.record_connected();
        assert_eq!(d.health, LiveSessionHealth::Healthy);
    }

    #[test]
    fn health_state_stalled_to_recovering_via_recovery_attempt() {
        let mut d = LiveEventDiagnostics::default();
        let start = Instant::now();
        d.record_symbol_view(&view("2026-07-10 10:00:00"), start);
        d.update_stall_state(start + Duration::from_millis(6000));
        assert!(d.should_attempt_recovery(start + Duration::from_millis(35000)));
        d.record_recovery_attempt();
        assert_eq!(d.health, LiveSessionHealth::Recovering);
        assert_eq!(d.recovery_attempt_count, 1);
        d.record_symbol_view(
            &view("2026-07-10 10:00:36"),
            start + Duration::from_millis(36000),
        );
        assert_eq!(d.health, LiveSessionHealth::Healthy);
    }

    #[test]
    fn health_state_no_recovery_before_threshold() {
        let mut d = LiveEventDiagnostics::default();
        let start = Instant::now();
        d.record_symbol_view(&view("2026-07-10 10:00:00"), start);
        d.update_stall_state(start + Duration::from_millis(6000));
        assert!(!d.should_attempt_recovery(start + Duration::from_millis(10000)));
    }

    #[test]
    fn snapshot_includes_health_and_recovery_fields() {
        let mut d = LiveEventDiagnostics::default();
        let start = Instant::now();
        d.record_symbol_view(&view("2026-07-10 10:00:00"), start);
        d.update_stall_state(start + Duration::from_millis(6000));
        d.record_recovery_attempt();
        let snap = d.snapshot_at(start + Duration::from_millis(6000));
        assert_eq!(snap.health, LiveSessionHealth::Recovering);
        assert_eq!(snap.recovery_attempt_count, 1);
        assert_eq!(snap.recovery_threshold_ms, 30000);
    }
}
