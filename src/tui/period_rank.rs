use std::{
    collections::HashMap,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use crate::{PeriodRankResult, Security};

pub const RANK_REFRESH_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RankMovement {
    New { current: u32 },
    Up { previous: u32, current: u32 },
    Down { previous: u32, current: u32 },
    Unchanged { rank: u32 },
}

impl RankMovement {
    /// Compact presentation shared by Top30 and ETF Benchmark rows.
    pub(crate) fn indicator(self) -> Option<String> {
        match self {
            Self::New { .. } => Some("NEW".to_string()),
            Self::Up { previous, current } => Some(format!("▲{}", previous - current)),
            Self::Down { previous, current } => Some(format!("▼{}", current - previous)),
            Self::Unchanged { .. } => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub enum PeriodRankPanelState {
    #[default]
    Loading,
    Ready {
        result: PeriodRankResult,
        updated_at: Instant,
        updated_unix_secs: u64,
    },
    Stale {
        result: PeriodRankResult,
        updated_at: Instant,
        updated_unix_secs: u64,
        error: String,
    },
    Error(String),
}

#[derive(Debug, Default)]
pub struct PeriodRankWorkflow {
    pub panel: PeriodRankPanelState,
    previous_successful_ranks: HashMap<Security, u32>,
    movements: HashMap<Security, RankMovement>,
}

impl PeriodRankWorkflow {
    pub fn rows_len(&self) -> usize {
        self.panel.result().map_or(0, |r| r.entries.len())
    }
    pub fn movement(&self, security: &Security) -> RankMovement {
        self.movements
            .get(security)
            .copied()
            .unwrap_or(RankMovement::New { current: 0 })
    }
    pub fn record_success(&mut self, result: PeriodRankResult, now: Instant) {
        self.movements = result
            .entries
            .iter()
            .map(|entry| {
                let movement = match self.previous_successful_ranks.get(&entry.security) {
                    None => RankMovement::New {
                        current: entry.rank,
                    },
                    Some(previous) if *previous > entry.rank => RankMovement::Up {
                        previous: *previous,
                        current: entry.rank,
                    },
                    Some(previous) if *previous < entry.rank => RankMovement::Down {
                        previous: *previous,
                        current: entry.rank,
                    },
                    Some(_) => RankMovement::Unchanged { rank: entry.rank },
                };
                (entry.security.clone(), movement)
            })
            .collect();
        self.previous_successful_ranks = result
            .entries
            .iter()
            .map(|entry| (entry.security.clone(), entry.rank))
            .collect();
        self.panel = PeriodRankPanelState::Ready {
            result,
            updated_at: now,
            updated_unix_secs: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
        };
    }
    pub fn record_error(&mut self, error: String) {
        self.panel = match &self.panel {
            PeriodRankPanelState::Ready {
                result,
                updated_at,
                updated_unix_secs,
            }
            | PeriodRankPanelState::Stale {
                result,
                updated_at,
                updated_unix_secs,
                ..
            } => PeriodRankPanelState::Stale {
                result: result.clone(),
                updated_at: *updated_at,
                updated_unix_secs: *updated_unix_secs,
                error,
            },
            PeriodRankPanelState::Loading | PeriodRankPanelState::Error(_) => {
                PeriodRankPanelState::Error(error)
            }
        };
    }
}

impl PeriodRankPanelState {
    pub fn result(&self) -> Option<&PeriodRankResult> {
        match self {
            Self::Ready { result, .. } | Self::Stale { result, .. } => Some(result),
            _ => None,
        }
    }
    pub fn title_suffix_with_refresh(
        &self,
        next_refresh_at: Option<Instant>,
        now: Instant,
        _refresh_in_flight: bool,
    ) -> String {
        self.title_suffix(next_refresh_at, now)
    }
    pub fn title_suffix(&self, next_refresh_at: Option<Instant>, now: Instant) -> String {
        let updated = match self {
            Self::Ready {
                updated_unix_secs, ..
            }
            | Self::Stale {
                updated_unix_secs, ..
            } => hhmmss(*updated_unix_secs),
            Self::Loading | Self::Error(_) => "--:--:--".into(),
        };
        let next = if matches!(self, Self::Ready { .. } | Self::Stale { .. }) {
            format!("{}s", countdown(next_refresh_at, now))
        } else {
            "--".into()
        };
        format!("Updated: {updated} · Next: {next}")
    }
}

fn countdown(deadline: Option<Instant>, now: Instant) -> u64 {
    deadline.map_or(0, |d| {
        d.saturating_duration_since(now)
            .as_secs()
            .min(RANK_REFRESH_INTERVAL.as_secs())
    })
}
fn hhmmss(secs: u64) -> String {
    let time = UNIX_EPOCH + std::time::Duration::from_secs(secs);
    crate::tui::local_time::format_local_time(time)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Market, PeriodRankEntry};
    fn result(items: &[(&str, u32)]) -> PeriodRankResult {
        PeriodRankResult {
            all_count: items.len() as u32,
            entries: items
                .iter()
                .map(|(code, rank)| PeriodRankEntry {
                    rank: *rank,
                    security: Security::new(Market::Us, *code),
                    name: String::new(),
                    current_price: 1.0,
                    change_ratio: 1.0,
                })
                .collect(),
        }
    }
    #[test]
    fn movement_marks_new_up_down_and_unchanged() {
        let mut w = PeriodRankWorkflow::default();
        let now = Instant::now();
        w.record_success(result(&[("A", 1), ("B", 2), ("C", 3)]), now);
        w.record_success(result(&[("B", 1), ("A", 2), ("C", 3), ("D", 4)]), now);
        assert_eq!(
            w.movement(&Security::new(Market::Us, "B")),
            RankMovement::Up {
                previous: 2,
                current: 1
            }
        );
        assert_eq!(
            w.movement(&Security::new(Market::Us, "A")),
            RankMovement::Down {
                previous: 1,
                current: 2
            }
        );
        assert_eq!(
            w.movement(&Security::new(Market::Us, "C")),
            RankMovement::Unchanged { rank: 3 }
        );
        assert_eq!(
            w.movement(&Security::new(Market::Us, "D")),
            RankMovement::New { current: 4 }
        );
    }
    #[test]
    fn error_preserves_previous_comparison_baseline() {
        let mut w = PeriodRankWorkflow::default();
        let now = Instant::now();
        w.record_success(result(&[("A", 2)]), now);
        w.record_error("x".into());
        w.record_success(result(&[("A", 1)]), now);
        assert_eq!(
            w.movement(&Security::new(Market::Us, "A")),
            RankMovement::Up {
                previous: 2,
                current: 1
            }
        );
    }
    #[test]
    fn title_suffix_contains_only_updated_and_next_semantics() {
        let mut w = PeriodRankWorkflow::default();
        let now = Instant::now();
        let mut ranked = result(&[("A", 1)]);
        ranked.all_count = 6_429;
        w.record_success(ranked, now);
        let title = w
            .panel
            .title_suffix(Some(now + Duration::from_secs(5)), now);
        assert!(title.starts_with("Updated:"));
        assert!(title.ends_with("Next: 5s"));
        assert_eq!(title.matches("Updated").count(), 1);
        assert_eq!(title.matches("Next").count(), 1);
        assert!(!title.contains("Showing"));
        assert!(!title.contains("6429"));
    }

    #[test]
    fn unavailable_title_values_use_deterministic_sentinels() {
        let now = Instant::now();
        assert_eq!(
            PeriodRankPanelState::Loading.title_suffix(None, now),
            "Updated: --:--:-- · Next: --"
        );
        assert_eq!(
            PeriodRankPanelState::Error("offline".into()).title_suffix(None, now),
            "Updated: --:--:-- · Next: --"
        );
    }

    #[test]
    fn rank_refresh_still_5_seconds() {
        assert_eq!(RANK_REFRESH_INTERVAL, Duration::from_secs(5));
    }
}
