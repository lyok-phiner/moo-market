use std::time::{Duration, Instant};

use super::{App, PeriodRankPanelState, RankMovement, RANK_REFRESH_INTERVAL_MS};
use crate::{PeriodRankResult, Security};

impl App {
    pub fn period_rank(&self) -> &PeriodRankPanelState {
        &self.period_rank.panel
    }
    pub fn period_rank_selected(&self) -> Option<usize> {
        self.period_rank_selection_index
    }
    pub fn period_rank_movement(&self, security: &Security) -> RankMovement {
        self.period_rank.movement(security)
    }
    pub fn period_rank_title_suffix(&self, now: Instant) -> String {
        self.period_rank.panel.title_suffix_with_refresh(
            self.period_rank_next_refresh_at,
            now,
            self.period_rank_refresh_in_flight,
        )
    }
    pub fn rank_symbol_is_watchlist_member(&self, security: &Security) -> bool {
        let label = format_security(security);
        self.current_model()
            .is_some_and(|model| model.rows.iter().any(|row| row.symbol == label))
    }
    pub fn rank_symbol_is_live(&self, security: &Security) -> bool {
        let label = format_security(security);
        self.current_model().is_some_and(|model| {
            model.rows.iter().any(|row| {
                row.symbol == label && row.live_state == crate::tui::model::LiveRowState::Live
            })
        })
    }
    pub fn rank_symbol_is_current_detail(&self, security: &Security) -> bool {
        self.selected_security().as_ref() == Some(security)
    }
    pub(super) fn selected_rank_security(&self) -> Option<Security> {
        let selected = self.period_rank_selection.as_ref()?;
        self.period_rank
            .panel
            .result()?
            .entries
            .iter()
            .find(|entry| &entry.security == selected)
            .map(|entry| entry.security.clone())
    }
    pub(super) fn commit_period_rank_success(&mut self, result: PeriodRankResult, now: Instant) {
        let previous_index = self.period_rank_selection_index.unwrap_or(0);
        let resolved_index = self
            .period_rank_selection
            .as_ref()
            .and_then(|selected| {
                result
                    .entries
                    .iter()
                    .position(|entry| &entry.security == selected)
            })
            .or_else(|| {
                (!result.entries.is_empty())
                    .then(|| previous_index.min(result.entries.len().saturating_sub(1)))
            });
        let resolved_security = resolved_index
            .and_then(|index| result.entries.get(index))
            .map(|entry| entry.security.clone());

        // Selection and workflow are derived from one accepted response before either is exposed.
        self.period_rank.record_success(result, now);
        self.period_rank_selection = resolved_security;
        self.period_rank_selection_index = resolved_index;
    }
    pub(super) fn refresh_period_rank_now(&mut self) {
        // Synchronous IPC plus this guard provides a single authoritative in-flight request.
        if self.period_rank_refresh_in_flight {
            return;
        }
        self.period_rank_refresh_in_flight = true;
        let now = Instant::now();
        let response = self.client.load_us_five_minute_gainers();
        self.period_rank_refresh_in_flight = false;
        match response {
            Ok(result) => self.commit_period_rank_success(result, now),
            Err(error) => self.period_rank.record_error(error),
        }
        self.period_rank_next_refresh_at =
            Some(now + Duration::from_millis(RANK_REFRESH_INTERVAL_MS));
    }
    pub(super) fn refresh_period_rank_if_due(&mut self) {
        if !self.period_rank_refresh_in_flight
            && self
                .period_rank_next_refresh_at
                .is_none_or(|deadline| Instant::now() >= deadline)
        {
            self.refresh_period_rank_now();
        }
    }
}

fn format_security(security: &Security) -> String {
    let market = match &security.market {
        crate::Market::Us => "US",
        crate::Market::Hk => "HK",
        crate::Market::Cn => "CN",
        crate::Market::Unknown(value) => value,
    };
    format!("{market}.{}", security.code)
}
