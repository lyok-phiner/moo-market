use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::UsIndustryDirectionalRankings;

pub const US_INDUSTRY_REFRESH_INTERVAL: Duration = Duration::from_secs(7);

#[derive(Debug, Clone, PartialEq, Default)]
pub enum IndustryMonitorState {
    #[default]
    Loading,
    Ready(UsIndustryDirectionalRankings),
    Stale {
        result: UsIndustryDirectionalRankings,
        error: String,
    },
    Error(String),
}

impl IndustryMonitorState {
    pub fn result(&self) -> Option<&UsIndustryDirectionalRankings> {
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
    pub fn record_success(&mut self, result: UsIndustryDirectionalRankings, now: Instant) -> bool {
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
    use crate::{IndustryMonitorEntry, Market, Security};

    fn result(generation: u64) -> UsIndustryDirectionalRankings {
        UsIndustryDirectionalRankings {
            gainers: vec![IndustryMonitorEntry {
                plate: Security::new(Market::Us, format!("LIST{generation}")),
                plate_name: format!("Industry {generation}"),
                last_price: Some(101.0),
                change_rate: 1.0,
                change_value: Some(1.0),
                raise_count: Some(1),
                fall_count: Some(2),
                equal_count: Some(3),
                market_update_time: Some("2026-07-14 11:00:00".into()),
            }],
            losers: Vec::new(),
            fetched_at: UNIX_EPOCH + Duration::from_secs(generation),
            source_count: 145,
            valid_count: 145,
            positive_count: 1,
            negative_count: 0,
        }
    }

    #[test]
    fn refresh_interval_is_exactly_seven_seconds() {
        assert_eq!(US_INDUSTRY_REFRESH_INTERVAL, Duration::from_secs(7));
    }

    #[test]
    fn ready_failure_retains_result_and_suppresses_repeated_episode_publication() {
        let now = Instant::now();
        let accepted = result(1);
        let mut workflow = IndustryMonitorWorkflow::default();
        assert!(!workflow.record_success(accepted.clone(), now));

        assert!(workflow.record_error("timeout".into(), now));
        assert!(matches!(
            &workflow.state,
            IndustryMonitorState::Stale { result, error }
                if result == &accepted && error == "timeout"
        ));

        assert!(!workflow.record_error("unavailable".into(), now));
        assert!(matches!(
            &workflow.state,
            IndustryMonitorState::Stale { result, error }
                if result == &accepted && error == "unavailable"
        ));
    }

    #[test]
    fn recovery_publication_occurs_once_and_new_result_replaces_stale_generation() {
        let now = Instant::now();
        let mut workflow = IndustryMonitorWorkflow::default();
        workflow.record_success(result(1), now);
        workflow.record_error("timeout".into(), now);

        let recovered = result(2);
        assert!(workflow.record_success(recovered.clone(), now));
        assert_eq!(workflow.state, IndustryMonitorState::Ready(recovered));
        assert!(!workflow.record_success(result(3), now));
    }

    #[test]
    fn cold_failures_remain_typed_error_until_success() {
        let now = Instant::now();
        let mut workflow = IndustryMonitorWorkflow::default();
        assert!(workflow.record_error("timeout".into(), now));
        assert!(
            matches!(&workflow.state, IndustryMonitorState::Error(error) if error == "timeout")
        );
        assert!(!workflow.record_error("unavailable".into(), now));
        assert!(
            matches!(&workflow.state, IndustryMonitorState::Error(error) if error == "unavailable")
        );
        assert!(workflow.record_success(result(1), now));
        assert!(matches!(workflow.state, IndustryMonitorState::Ready(_)));
    }

    #[test]
    fn scheduler_deadline_is_based_on_request_completion() {
        let started = Instant::now();
        let completed = started + Duration::from_secs(3);
        let mut workflow = IndustryMonitorWorkflow::default();
        workflow.record_success(result(1), completed);
        assert_eq!(
            workflow.next_refresh_at,
            Some(completed + US_INDUSTRY_REFRESH_INTERVAL)
        );
    }
}
