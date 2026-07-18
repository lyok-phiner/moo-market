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

#[cfg(test)]
#[path = "rate_limit_state_tests.rs"]
mod deterministic_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    // Helper: create a rate_limit_state with a recorded rate limit at "now"
    fn state_with_rate_limit(group: &str, now: Instant) -> RateLimitState {
        let mut state = RateLimitState::default();
        state.record_rate_limit(group, now);
        state
    }

    #[test]
    fn test_record_rate_limit_sets_retry_eligible() {
        let now = Instant::now();
        let mut state = RateLimitState::default();
        state.record_rate_limit("test_group", now);
        let entry = state.groups.get("test_group").unwrap();
        assert!(entry.retry_eligible_at.is_some());
        // Should be approximately NOW + 31s (within a few ms tolerance)
        let expected = now + RETRY_ELIGIBILITY_WINDOW;
        let actual = entry.retry_eligible_at.unwrap();
        let diff = if actual >= expected {
            actual - expected
        } else {
            expected - actual
        };
        assert!(
            diff < Duration::from_millis(10),
            "retry_eligible_at should be ~31s after now, diff={:?}",
            diff
        );
    }

    #[test]
    fn test_is_rate_limited_before_eligible() {
        let now = Instant::now();
        let state = state_with_rate_limit("g", now);
        // Immediately after recording, should be rate-limited.
        assert!(state.is_rate_limited("g", now));
        // Just before eligibility.
        let before = now + RETRY_ELIGIBILITY_WINDOW - Duration::from_nanos(1);
        assert!(state.is_rate_limited("g", before));
    }

    #[test]
    fn test_not_rate_limited_at_eligible() {
        let now = Instant::now();
        let state = state_with_rate_limit("g", now);
        let eligible = now + RETRY_ELIGIBILITY_WINDOW;
        assert!(!state.is_rate_limited("g", eligible));
    }

    #[test]
    fn test_not_rate_limited_after_eligible() {
        let now = Instant::now();
        let state = state_with_rate_limit("g", now);
        let after = now + RETRY_ELIGIBILITY_WINDOW + Duration::from_secs(1);
        assert!(!state.is_rate_limited("g", after));
    }

    #[test]
    fn test_try_acquire_flight_before_eligible_denies() {
        let now = Instant::now();
        let mut state = state_with_rate_limit("g", now);
        assert!(!state.try_acquire_flight("g", now));
    }

    #[test]
    fn test_try_acquire_flight_at_eligible_allows() {
        let now = Instant::now();
        let mut state = state_with_rate_limit("g", now);
        let eligible = now + RETRY_ELIGIBILITY_WINDOW;
        assert!(state.try_acquire_flight("g", eligible));
        // After acquisition, in_flight is set.
        assert!(state.is_in_flight("g"));
    }

    #[test]
    fn test_try_acquire_flight_after_eligible_allows() {
        let now = Instant::now();
        let mut state = state_with_rate_limit("g", now);
        let after = now + RETRY_ELIGIBILITY_WINDOW + Duration::from_secs(1);
        assert!(state.try_acquire_flight("g", after));
    }

    #[test]
    fn test_concurrent_acquire_second_denied() {
        let now = Instant::now();
        let mut state = state_with_rate_limit("g", now);
        let eligible = now + RETRY_ELIGIBILITY_WINDOW;
        // First acquire succeeds.
        assert!(state.try_acquire_flight("g", eligible));
        // Second acquire (same group, concurrent) is denied.
        assert!(!state.try_acquire_flight("g", eligible));
    }

    #[test]
    fn test_release_flight_allows_next() {
        let now = Instant::now();
        let mut state = state_with_rate_limit("g", now);
        let eligible = now + RETRY_ELIGIBILITY_WINDOW;
        assert!(state.try_acquire_flight("g", eligible));
        state.release_flight("g");
        assert!(!state.is_in_flight("g"));
        // After release, can acquire again.
        assert!(state.try_acquire_flight("g", eligible));
    }

    #[test]
    fn test_complete_request_success_clears() {
        let now = Instant::now();
        let mut state = state_with_rate_limit("g", now);
        assert!(state.is_rate_limited("g", now));
        state.complete_request("g", now, false);
        assert!(!state.is_rate_limited("g", now));
    }

    #[test]
    fn test_complete_request_rate_limited_again_extends() {
        let now = Instant::now();
        let mut state = state_with_rate_limit("g", now);
        let eligible = now + RETRY_ELIGIBILITY_WINDOW;
        // Record another rate limit at the eligibility time.
        state.complete_request("g", eligible, true);
        // Should now be rate-limited again with new window.
        assert!(state.is_rate_limited("g", eligible));
        let new_eligible = eligible + RETRY_ELIGIBILITY_WINDOW;
        assert!(!state.is_rate_limited("g", new_eligible));
    }

    #[test]
    fn test_diagnostic_status_reflects_state() {
        let now = Instant::now();
        let mut state = state_with_rate_limit("g1", now);
        state.record_rate_limit("g2", now);
        let status = state.diagnostic_status();
        assert_eq!(status.len(), 2);
        assert!(!status[0].in_flight);
        assert_eq!(status[0].group_name, "g1");
        assert_eq!(status[1].group_name, "g2");
    }

    #[test]
    fn test_no_group_not_rate_limited() {
        let state = RateLimitState::default();
        assert!(!state.is_rate_limited("nonexistent", Instant::now()));
    }

    #[test]
    fn test_try_acquire_flight_no_group_succeeds() {
        let mut state = RateLimitState::default();
        assert!(state.try_acquire_flight("new_group", Instant::now()));
    }

    #[test]
    fn test_release_flight_no_group_no_panic() {
        let mut state = RateLimitState::default();
        state.release_flight("nonexistent"); // should not panic
    }
}

#[cfg(test)]
#[path = "../../tests/support/mod.rs"]
mod test_support;

#[cfg(test)]
mod integration {
    #[test]
    fn load_benchmark_config_with_overrides() {
        let fixture = super::test_support::FixtureLoader::new()
            .require("config/relative_strength_overrides.toml");
        let config = crate::load_app_config_from(
            Some(&fixture),
            true,
            crate::config::AppConfigOverrides::default(),
        )
        .unwrap();

        let indicator = &config.indicators.relative_strength;
        assert_eq!(indicator.benchmark, "US.QQQ");
        assert!(indicator.benchmark_overrides.is_some());
        let overrides = indicator.benchmark_overrides.as_ref().unwrap();
        assert_eq!(overrides.get("US.GTLB").unwrap(), "US.CIBR");

        let bm =
            crate::tui::relative_strength::benchmark::benchmark_config_from_indicator(indicator);
        assert!(bm.is_ok());
        let cfg = bm.unwrap();
        assert_eq!(cfg.overrides.len(), 1);
        assert_eq!(
            cfg.overrides.get("US.GTLB"),
            Some(&crate::Security::new(crate::Market::Us, "CIBR"))
        );
    }
}
