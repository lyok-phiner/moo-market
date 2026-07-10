use std::time::{Duration, Instant};

use super::{App, PeriodRankPanelState, RankMovement, RANK_REFRESH_INTERVAL_MS};

impl App {
    pub fn period_rank(&self) -> &PeriodRankPanelState {
        &self.period_rank.panel
    }
    pub fn period_rank_selected(&self) -> usize {
        self.period_rank_selection
    }
    pub fn period_rank_movement(&self, security: &crate::Security) -> RankMovement {
        self.period_rank.movement(security)
    }
    pub fn period_rank_title_suffix(&self, now: Instant) -> String {
        self.period_rank
            .panel
            .title_suffix(self.period_rank_next_refresh_at, now)
    }
    pub fn rank_symbol_is_watchlist_member(&self, security: &crate::Security) -> bool {
        let label = format_security(security);
        self.current_model()
            .is_some_and(|model| model.rows.iter().any(|row| row.symbol == label))
    }
    pub fn rank_symbol_is_live(&self, security: &crate::Security) -> bool {
        let label = format_security(security);
        self.current_model().is_some_and(|model| {
            model.rows.iter().any(|row| {
                row.symbol == label && row.live_state == crate::tui::model::LiveRowState::Live
            })
        })
    }
    pub fn rank_symbol_is_current_detail(&self, security: &crate::Security) -> bool {
        self.selected_security().as_ref() == Some(security)
    }
    pub(super) fn refresh_period_rank_now(&mut self) {
        let now = Instant::now();
        match self.client.load_us_five_minute_gainers() {
            Ok(result) => {
                let selected_security = self
                    .period_rank
                    .panel
                    .result()
                    .and_then(|old| old.entries.get(self.period_rank_selection))
                    .map(|entry| entry.security.clone());
                self.period_rank_selection = selected_security
                    .and_then(|selected| {
                        result
                            .entries
                            .iter()
                            .position(|entry| entry.security == selected)
                    })
                    .unwrap_or_else(|| {
                        self.period_rank_selection
                            .min(result.entries.len().saturating_sub(1))
                    });
                self.period_rank.record_success(result, now);
            }
            Err(error) => self.period_rank.record_error(error),
        }
        self.period_rank_next_refresh_at =
            Some(now + Duration::from_millis(RANK_REFRESH_INTERVAL_MS));
    }
    pub(super) fn refresh_period_rank_if_due(&mut self) {
        if self
            .period_rank_next_refresh_at
            .is_none_or(|deadline| Instant::now() >= deadline)
        {
            self.refresh_period_rank_now();
        }
    }
}

fn format_security(security: &crate::Security) -> String {
    let market = match &security.market {
        crate::Market::Us => "US",
        crate::Market::Hk => "HK",
        crate::Market::Cn => "CN",
        crate::Market::Unknown(value) => value,
    };
    format!("{market}.{}", security.code)
}
