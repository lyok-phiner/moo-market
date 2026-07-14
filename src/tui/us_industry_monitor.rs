use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::UsIndustryTop20Result;

pub const US_INDUSTRY_REFRESH_INTERVAL: Duration = Duration::from_secs(7);

#[derive(Debug, Clone, PartialEq, Default)]
pub enum IndustryMonitorState {
    #[default]
    Loading,
    Ready(UsIndustryTop20Result),
    Stale {
        result: UsIndustryTop20Result,
        error: String,
    },
    Error(String),
}

impl IndustryMonitorState {
    pub fn result(&self) -> Option<&UsIndustryTop20Result> {
        match self {
            Self::Ready(result) | Self::Stale { result, .. } => Some(result),
            Self::Loading | Self::Error(_) => None,
        }
    }

    pub fn is_stale(&self) -> bool {
        matches!(self, Self::Stale { .. })
    }
}

#[derive(Debug, Default)]
pub struct IndustryMonitorWorkflow {
    pub state: IndustryMonitorState,
    pub next_refresh_at: Option<Instant>,
    pub refresh_in_flight: bool,
    updated_at: Option<SystemTime>,
    had_failure: bool,
}

impl IndustryMonitorWorkflow {
    pub fn record_success(&mut self, result: UsIndustryTop20Result, now: Instant) -> bool {
        let recovered = self.had_failure;
        self.state = IndustryMonitorState::Ready(result);
        self.updated_at = Some(SystemTime::now());
        self.next_refresh_at = Some(now + US_INDUSTRY_REFRESH_INTERVAL);
        self.had_failure = false;
        recovered
    }

    pub fn record_error(&mut self, error: String, now: Instant) -> bool {
        let first_failure = !self.had_failure;
        self.state = match &self.state {
            IndustryMonitorState::Ready(result) | IndustryMonitorState::Stale { result, .. } => {
                IndustryMonitorState::Stale {
                    result: result.clone(),
                    error,
                }
            }
            IndustryMonitorState::Loading | IndustryMonitorState::Error(_) => {
                IndustryMonitorState::Error(error)
            }
        };
        self.next_refresh_at = Some(now + US_INDUSTRY_REFRESH_INTERVAL);
        self.had_failure = true;
        first_failure
    }

    pub fn title_suffix(&self, now: Instant) -> String {
        let updated = self
            .updated_at
            .map(format_local_hhmmss)
            .unwrap_or_else(|| "--:--:--".into());
        let next = self
            .next_refresh_at
            .map(|deadline| {
                deadline
                    .saturating_duration_since(now)
                    .as_secs()
                    .min(US_INDUSTRY_REFRESH_INTERVAL.as_secs())
            })
            .unwrap_or(0);
        let stale = if self.state.is_stale() {
            " · STALE"
        } else {
            ""
        };
        format!("Updated: {updated} · Next: {next}s{stale}")
    }
}

fn format_local_hhmmss(time: SystemTime) -> String {
    let secs = time
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    crate::tui::local_time::format_local_time(UNIX_EPOCH + Duration::from_secs(secs))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refresh_interval_is_exactly_seven_seconds() {
        assert_eq!(US_INDUSTRY_REFRESH_INTERVAL, Duration::from_secs(7));
    }
}
