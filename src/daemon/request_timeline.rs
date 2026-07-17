/// Structured request timeline for 3213/3222 OpenD requests.
///
/// Every real 3213/3222 request emits a JSONL event containing:
/// - timestamp_ms
/// - protocol_id
/// - group_name
/// - daemon_pid
/// - connection_id
/// - harness_attempt_id (if provided)
/// - request_sequence
/// - rate_limit_state_before
/// - result
/// - retry_eligible_at
///
/// Local cache hits and local typed rejections (RateLimited) use separate
/// event kinds and are written to a different stream.
use std::time::Instant;

use serde::Serialize;

use super::rate_limit_state::{instant_to_epoch_ms, RateLimitState};

/// Unique sequence counter for request ordering.
static REQUEST_SEQUENCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Kind of timeline event.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TimelineEventKind {
    /// An actual 3213/3222 remote request was dispatched to OpenD.
    RemoteRequest,
    /// A local cache hit (no OpenD request was made).
    LocalCacheHit,
    /// A local typed rejection because of rate limiting.
    LocalRateLimited,
}

/// A single timeline entry for a 3213/3222 request.
#[derive(Debug, Clone, Serialize)]
pub struct RequestTimelineEntry {
    pub timestamp_ms: u64,
    pub kind: TimelineEventKind,
    pub protocol_id: u32,
    pub group_name: String,
    pub daemon_pid: u32,
    pub connection_id: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub harness_attempt_id: Option<String>,
    pub request_sequence: u64,
    pub rate_limit_state_before: RateLimitStateSnapshot,
    pub result: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_eligible_at_ms: Option<u64>,
}

/// Snapshot of rate-limit state at a point in time.
#[derive(Debug, Clone, Serialize)]
pub struct RateLimitStateSnapshot {
    pub is_rate_limited: bool,
    pub in_flight: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_eligible_at_ms: Option<u64>,
}

impl RateLimitStateSnapshot {
    pub fn from_state(state: &RateLimitState, group: &str, now: Instant) -> Self {
        Self {
            is_rate_limited: state.is_rate_limited(group, now),
            in_flight: state.is_in_flight(group),
            retry_eligible_at_ms: state.retry_eligible_at(group).map(instant_to_epoch_ms),
        }
    }
}

/// Writer for the request timeline JSONL file.
pub struct RequestTimeline {
    entries: Vec<RequestTimelineEntry>,
}

impl RequestTimeline {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    /// Record a remote 3213/3222 request event.
    #[allow(clippy::too_many_arguments)]
    pub fn record_remote_request(
        &mut self,
        protocol_id: u32,
        group_name: &str,
        connection_id: u64,
        harness_attempt_id: Option<String>,
        state_before: RateLimitStateSnapshot,
        result: String,
        retry_eligible_at: Option<Instant>,
    ) {
        let seq = REQUEST_SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let entry = RequestTimelineEntry {
            timestamp_ms: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64,
            kind: TimelineEventKind::RemoteRequest,
            protocol_id,
            group_name: group_name.to_string(),
            daemon_pid: std::process::id(),
            connection_id,
            harness_attempt_id,
            request_sequence: seq,
            rate_limit_state_before: state_before,
            result,
            retry_eligible_at_ms: retry_eligible_at.map(instant_to_epoch_ms),
        };
        // Emit as JSONL line
        if let Ok(json) = serde_json::to_string(&entry) {
            tracing::info!(target: "request_timeline", "{json}");
        }
        self.entries.push(entry);
    }

    /// Record a local cache hit (no remote request).
    pub fn record_local_cache_hit(&mut self, protocol_id: u32, group_name: &str) {
        let seq = REQUEST_SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let entry = RequestTimelineEntry {
            timestamp_ms: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64,
            kind: TimelineEventKind::LocalCacheHit,
            protocol_id,
            group_name: group_name.to_string(),
            daemon_pid: std::process::id(),
            connection_id: 0,
            harness_attempt_id: None,
            request_sequence: seq,
            rate_limit_state_before: RateLimitStateSnapshot {
                is_rate_limited: false,
                in_flight: false,
                retry_eligible_at_ms: None,
            },
            result: "cache_hit".to_string(),
            retry_eligible_at_ms: None,
        };
        if let Ok(json) = serde_json::to_string(&entry) {
            tracing::info!(target: "request_timeline", "{json}");
        }
        self.entries.push(entry);
    }

    /// Record a local rate-limited rejection (no remote request).
    pub fn record_local_rate_limited(
        &mut self,
        protocol_id: u32,
        group_name: &str,
        state_before: RateLimitStateSnapshot,
        connection_id: u64,
        harness_attempt_id: Option<String>,
    ) {
        let seq = REQUEST_SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let entry = RequestTimelineEntry {
            timestamp_ms: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64,
            kind: TimelineEventKind::LocalRateLimited,
            protocol_id,
            group_name: group_name.to_string(),
            daemon_pid: std::process::id(),
            connection_id,
            harness_attempt_id,
            request_sequence: seq,
            rate_limit_state_before: state_before,
            result: "RateLimited".to_string(),
            retry_eligible_at_ms: None,
        };
        if let Ok(json) = serde_json::to_string(&entry) {
            tracing::info!(target: "request_timeline", "{json}");
        }
        self.entries.push(entry);
    }

    /// Drain all recorded entries (for artifact collection).
    #[allow(dead_code)]
    pub fn drain(&mut self) -> Vec<RequestTimelineEntry> {
        std::mem::take(&mut self.entries)
    }
}

impl Default for RequestTimeline {
    fn default() -> Self {
        Self::new()
    }
}
