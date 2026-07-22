/// Tracks per-group rate-limit state with autonomous retry eligibility timing.
///
/// The daemon independently enforces a 31-second quiet window after a rate
/// limit, then allows exactly one natural retry with single-flight semantics.
///
/// BOUNDARY: `schedule_retry_at()` and `clear_rate_limit()` remain available
/// for daemon-internal use but MUST NOT be called by the harness through IPC
/// or any test-only daemon API. The harness may only observe timestamps/status,
/// wait until `retry_eligible_at`, and trigger the normal bootstrap/request path.
use std::collections::HashMap;
use std::time::Instant;

/// Quiet window duration for 3213/3222 rate-limited requests.
/// The daemon will not allow any remote request for this duration after
/// a rate-limit response from OpenD.
pub const RETRY_ELIGIBILITY_WINDOW: std::time::Duration = std::time::Duration::from_secs(31);

#[derive(Clone, Debug)]
pub struct RateLimitEntry {
    pub rate_limited_at: Instant,
    pub last_request_at: Instant,
    pub retry_eligible_at: Option<Instant>,
    pub in_flight: bool,
}

impl RateLimitEntry {
    pub fn new(rate_limited_at: Instant) -> Self {
        Self {
            rate_limited_at,
            last_request_at: rate_limited_at,
            retry_eligible_at: Some(rate_limited_at + RETRY_ELIGIBILITY_WINDOW),
            in_flight: false,
        }
    }
}

/// Structured read-only diagnostic snapshot of per-group rate-limit state.
/// All timestamps are in milliseconds since Unix epoch.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RateLimitStatus {
    pub group_name: String,
    pub rate_limited_at_ms: u64,
    pub retry_eligible_at_ms: u64,
    pub in_flight: bool,
}

/// Convert an `Instant` to milliseconds since Unix epoch.
/// This is approximate but good enough for diagnostics.
pub fn instant_to_epoch_ms(instant: Instant) -> u64 {
    let now_instant = Instant::now();
    let now_system = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    let elapsed = now_instant.saturating_duration_since(instant);
    now_system.saturating_sub(elapsed.as_millis() as u64)
}

/// Per-group rate-limit tracking for 3213/3222 requests.
#[derive(Default)]
pub struct RateLimitState {
    groups: HashMap<String, RateLimitEntry>,
}

impl RateLimitState {
    /// Returns true if the group is currently rate-limited (before retry_eligible_at).
    pub fn is_rate_limited(&self, group: &str, now: Instant) -> bool {
        self.groups.get(group).is_some_and(|entry| {
            if let Some(eligible) = entry.retry_eligible_at {
                now < eligible
            } else {
                // No eligibility set means permanently blocked until cleared.
                true
            }
        })
    }

    /// Returns true if the group has a request in-flight (single-flight guard).
    pub fn is_in_flight(&self, group: &str) -> bool {
        self.groups.get(group).is_some_and(|entry| entry.in_flight)
    }

    /// Returns the retry_eligible_at timestamp for a group, if set.
    pub fn retry_eligible_at(&self, group: &str) -> Option<Instant> {
        self.groups
            .get(group)
            .and_then(|entry| entry.retry_eligible_at)
    }

    /// Returns the rate_limited_at timestamp for a group, if present.
    #[allow(dead_code)]
    pub fn rate_limited_at(&self, group: &str) -> Option<Instant> {
        self.groups.get(group).map(|entry| entry.rate_limited_at)
    }

    /// Record that a rate-limit response was received from OpenD.
    ///
    /// Automatically sets `retry_eligible_at` to `now + RETRY_ELIGIBILITY_WINDOW`
    /// so that the daemon independently enforces the quiet window.
    ///
    /// This is the only production path for entering rate-limit state.
    pub fn record_rate_limit(&mut self, group: &str, now: Instant) {
        let entry = self
            .groups
            .entry(group.to_string())
            .or_insert_with(|| RateLimitEntry::new(now));
        entry.last_request_at = now;
        entry.rate_limited_at = now;
        entry.retry_eligible_at = Some(now + RETRY_ELIGIBILITY_WINDOW);
        entry.in_flight = false;
    }

    /// Try to acquire the single-flight slot for a retry.
    ///
    /// Returns `true` if the caller should proceed with the remote request.
    /// Returns `false` if another caller is already in-flight (single-flight).
    ///
    /// Only succeeds if the group is not rate-limited (at/after retry_eligible_at).
    pub fn try_acquire_flight(&mut self, group: &str, now: Instant) -> bool {
        let entry = match self.groups.get_mut(group) {
            Some(entry) => entry,
            None => {
                // Not rate-limited at all: allow.
                return true;
            }
        };
        // Check if still rate-limited.
        if let Some(eligible) = entry.retry_eligible_at {
            if now < eligible {
                return false;
            }
        }
        if entry.in_flight {
            return false;
        }
        entry.in_flight = true;
        true
    }

    /// Complete a request — handles both success and failure cases.
    ///
    /// - On success: clears rate-limit state (removes the entry).
    /// - On rate-limited failure: records new rate limit (extends quiet window).
    pub fn complete_request(&mut self, group: &str, now: Instant, was_rate_limited: bool) {
        if was_rate_limited {
            self.record_rate_limit(group, now);
        } else {
            // Successful retry clears state.
            self.groups.remove(group);
        }
    }

    /// Release the in-flight flag without recording a new rate limit.
    /// Used when a request completes (success or not-rate-limited error).
    pub fn release_flight(&mut self, group: &str) {
        if let Some(entry) = self.groups.get_mut(group) {
            entry.in_flight = false;
        }
    }

    /// Read-only diagnostic snapshot of all rate-limited groups.
    pub fn diagnostic_status(&self) -> Vec<RateLimitStatus> {
        let mut result: Vec<RateLimitStatus> = self
            .groups
            .iter()
            .map(|(name, entry)| RateLimitStatus {
                group_name: name.clone(),
                rate_limited_at_ms: instant_to_epoch_ms(entry.rate_limited_at),
                retry_eligible_at_ms: entry
                    .retry_eligible_at
                    .map(instant_to_epoch_ms)
                    .unwrap_or(0),
                in_flight: entry.in_flight,
            })
            .collect();
        result.sort_by(|a, b| a.group_name.cmp(&b.group_name));
        result
    }

    // ------------------------------------------------------------------
    // Daemon-internal APIs — NOT for harness/IPC use
    // ------------------------------------------------------------------

    /// Schedule retry eligibility at a specific time.
    /// Daemon-internal only. Harness must not call this through IPC.
    #[doc(hidden)]
    #[allow(dead_code)]
    pub fn schedule_retry_at(&mut self, group: &str, eligible_at: Instant) {
        if let Some(entry) = self.groups.get_mut(group) {
            entry.retry_eligible_at = Some(eligible_at);
        }
    }

    /// Clear all rate-limit state for a group.
    /// Daemon-internal only. Harness must not call this through IPC.
    #[doc(hidden)]
    #[allow(dead_code)]
    pub fn clear_rate_limit(&mut self, group: &str) {
        self.groups.remove(group);
    }
}

/// Convert an `Instant` to a `SystemTime` for human-readable logging.
#[allow(dead_code)]
pub fn instant_to_system_time(instant: Instant) -> std::time::SystemTime {
    let now_instant = Instant::now();
    let now_system = std::time::SystemTime::now();
    let elapsed = now_instant.saturating_duration_since(instant);
    now_system.checked_sub(elapsed).unwrap_or(now_system)
}
