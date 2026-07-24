//! RS1m Phase 8.B — Live OpenD Wiring.
//!
//! Application-level OpenD lifecycle management.
//! Wires: ConnectionManager → CallbackAdapter → EventNormalizer

use std::sync::atomic::{AtomicBool, Ordering};

use crate::normalizer::{EventNormalizer, NormalizedMarketEvent};
use crate::opend_callback::CallbackAdapter;
use crate::opend_connection::ConnectionManager;
use crate::MooConfig;

/// Bounded ring buffer for diagnostic event capture.
#[derive(Debug, Clone)]
pub struct DiagnosticSink {
    capacity: usize,
    events: Vec<NormalizedMarketEvent>,
    dropped: u64,
    enabled: bool,
}

impl DiagnosticSink {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            events: Vec::with_capacity(capacity),
            dropped: 0,
            enabled: false,
        }
    }

    pub fn enable(&mut self) {
        self.enabled = true;
    }
    pub fn disable(&mut self) {
        self.enabled = false;
    }
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn record(&mut self, event: NormalizedMarketEvent) {
        if !self.enabled {
            return;
        }
        if self.events.len() >= self.capacity {
            self.dropped = self.dropped.saturating_add(1);
            self.events.remove(0); // drop oldest
        }
        self.events.push(event);
    }

    pub fn events(&self) -> &[NormalizedMarketEvent] {
        &self.events
    }
    pub fn dropped(&self) -> u64 {
        self.dropped
    }
    pub fn clear(&mut self) {
        self.events.clear();
        self.dropped = 0;
    }
    pub fn capacity(&self) -> usize {
        self.capacity
    }
}

/// Manages the OpenD connection lifecycle and callback routing.
pub struct OpenDLifecycle {
    pub connection: Option<ConnectionManager>,
    pub adapter: Option<CallbackAdapter>,
    pub normalizer: EventNormalizer,
    pub sink: DiagnosticSink,
    pub connected: AtomicBool,
}

impl OpenDLifecycle {
    pub fn new() -> Self {
        Self {
            connection: None,
            adapter: None,
            normalizer: EventNormalizer,
            sink: DiagnosticSink::new(1024),
            connected: AtomicBool::new(false),
        }
    }

    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::Relaxed)
    }

    pub fn init(&mut self, config: MooConfig) {
        self.connection = Some(ConnectionManager::new(config));
        self.adapter = Some(CallbackAdapter::new());
    }

    pub fn process_push_data(
        &self,
        security: &str,
        sub_type: &str,
        data: &[u8],
    ) -> Option<NormalizedMarketEvent> {
        let normalized = self.normalizer.normalize(security, sub_type, data).ok()?;
        Some(normalized)
    }

    pub fn shutdown(&mut self) {
        self.connection = None;
        self.adapter = None;
        self.sink.clear();
        self.connected.store(false, Ordering::Relaxed);
    }
}

impl Default for OpenDLifecycle {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::normalizer::NormalizedPayload;

    #[test]
    fn sink_bounded_capacity() {
        let mut sink = DiagnosticSink::new(3);
        sink.enable();
        for i in 0..5 {
            let event = NormalizedMarketEvent {
                security: format!("S{i}"),
                sub_type: "basicquote".into(),
                timestamp_ms: i * 60_000,
                payload: NormalizedPayload::Empty,
            };
            sink.record(event);
        }
        assert_eq!(sink.events().len(), 3);
        assert_eq!(sink.dropped(), 2);
    }

    #[test]
    fn sink_disabled_drops_all() {
        let mut sink = DiagnosticSink::new(10);
        let event = NormalizedMarketEvent {
            security: "AAPL".into(),
            sub_type: "basicquote".into(),
            timestamp_ms: 0,
            payload: NormalizedPayload::Empty,
        };
        sink.record(event);
        assert!(sink.events().is_empty());
    }

    #[test]
    fn lifecycle_init_creates_components() {
        let mut lifecycle = OpenDLifecycle::new();
        assert!(lifecycle.connection.is_none());
        let config = MooConfig::default();
        lifecycle.init(config);
        assert!(lifecycle.connection.is_some());
        assert!(lifecycle.adapter.is_some());
    }

    #[test]
    fn process_push_returns_normalized_event() {
        let lifecycle = OpenDLifecycle::new();
        let result = lifecycle.process_push_data("AAPL", "BasicQuote", b"quote:150.00|1000|+0.5%");
        assert!(result.is_some());
        let event = result.unwrap();
        assert_eq!(event.security, "AAPL");
        assert_eq!(event.sub_type, "basicquote");
    }

    #[test]
    fn process_invalid_push_returns_none() {
        let lifecycle = OpenDLifecycle::new();
        let result = lifecycle.process_push_data("", "invalid", b"bad");
        assert!(result.is_none());
    }

    #[test]
    fn shutdown_clears_components() {
        let mut lifecycle = OpenDLifecycle::new();
        lifecycle.init(MooConfig::default());
        assert!(lifecycle.connection.is_some());
        lifecycle.shutdown();
        assert!(lifecycle.connection.is_none());
    }

    #[test]
    fn sink_clear_resets_counters() {
        let mut sink = DiagnosticSink::new(10);
        sink.enable();
        let event = NormalizedMarketEvent {
            security: "T".into(),
            sub_type: "basicquote".into(),
            timestamp_ms: 0,
            payload: NormalizedPayload::Empty,
        };
        sink.record(event);
        assert_eq!(sink.events().len(), 1);
        sink.clear();
        assert!(sink.events().is_empty());
        assert_eq!(sink.dropped(), 0);
    }
}
