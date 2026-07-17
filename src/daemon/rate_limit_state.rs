/// Tracks per-group rate-limit state with retry eligibility timing.
///
/// The harness owns the single controlled retry after a 31-second quiet window.
/// This state ensures no daemon-internal retries fire during the quiet window.
use std::collections::HashMap;
use std::time::Instant;

#[derive(Clone, Debug)]
pub struct RateLimitEntry {
    pub last_request_at: Instant,
    pub retry_eligible_at: Option<Instant>,
    pub in_flight: bool,
}

impl RateLimitEntry {
    pub fn new(last_request_at: Instant) -> Self {
        Self {
            last_request_at,
            retry_eligible_at: None,
            in_flight: false,
        }
    }
}

/// Per-group rate-limit tracking for 3213/3222 requests.
#[derive(Default)]
pub struct RateLimitState {
    groups: HashMap<String, RateLimitEntry>,
}

#[allow(dead_code)]
impl RateLimitState {
    pub fn is_rate_limited(&self, group: &str, now: Instant) -> bool {
        self.groups.get(group).is_some_and(|entry| {
            if let Some(eligible) = entry.retry_eligible_at {
                now < eligible
            } else {
                true
            }
        })
    }

    pub fn record_rate_limit(&mut self, group: &str, now: Instant) {
        let entry = self
            .groups
            .entry(group.to_string())
            .or_insert_with(|| RateLimitEntry::new(now));
        entry.last_request_at = now;
        // retry_eligible_at stays None until explicitly set.
    }

    pub fn schedule_retry_at(&mut self, group: &str, eligible_at: Instant) {
        if let Some(entry) = self.groups.get_mut(group) {
            entry.retry_eligible_at = Some(eligible_at);
        }
    }

    pub fn is_in_flight(&self, group: &str) -> bool {
        self.groups.get(group).is_some_and(|entry| entry.in_flight)
    }

    pub fn set_in_flight(&mut self, group: &str, in_flight: bool) {
        if let Some(entry) = self.groups.get_mut(group) {
            entry.in_flight = in_flight;
        }
    }

    pub fn clear_rate_limit(&mut self, group: &str) {
        self.groups.remove(group);
    }
}
