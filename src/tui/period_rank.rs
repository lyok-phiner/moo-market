use std::time::Instant;

use crate::PeriodRankResult;

pub const RANK_REFRESH_INTERVAL_MS: u64 = 5_000;

#[derive(Debug, Clone, PartialEq, Default)]
pub enum PeriodRankPanelState {
    #[default]
    Loading,
    Ready {
        result: PeriodRankResult,
        updated_at: Instant,
    },
    Stale {
        result: PeriodRankResult,
        updated_at: Instant,
        error: String,
    },
    Error(String),
}

impl PeriodRankPanelState {
    pub fn rows_len(&self) -> usize {
        match self {
            Self::Ready { result, .. } | Self::Stale { result, .. } => result.entries.len(),
            Self::Loading | Self::Error(_) => 0,
        }
    }

    pub fn title_suffix(&self) -> String {
        match self {
            Self::Loading => "loading".to_string(),
            Self::Ready { result, .. } => format!("{} shown", result.entries.len()),
            Self::Stale { error, .. } => format!("stale: {error}"),
            Self::Error(error) => format!("error: {error}"),
        }
    }
}
