use std::time::Instant;

use super::{App, IndustryMonitorState};
use crate::tui::status_arbitration::UiMessageSeverity;

impl App {
    pub fn us_industry_state(&self) -> &IndustryMonitorState {
        &self.us_industry_monitor.state
    }

    pub fn us_industry_title_suffix(&self, now: Instant) -> String {
        self.us_industry_monitor.title_suffix(now)
    }

    pub(super) fn refresh_us_industry_now(&mut self) {
        if self.us_industry_monitor.refresh_in_flight {
            return;
        }
        self.us_industry_monitor.refresh_in_flight = true;
        let result = self.client.load_us_industry_movers();
        let completed_at = Instant::now();
        self.us_industry_monitor.refresh_in_flight = false;
        match result {
            Ok(result) => {
                if self
                    .us_industry_monitor
                    .record_success(result, completed_at)
                {
                    self.set_status(UiMessageSeverity::Success, "US Industry monitor recovered");
                }
            }
            Err(error) => {
                if self.us_industry_monitor.record_error(error, completed_at) {
                    self.set_status(UiMessageSeverity::Error, "US Industry refresh failed");
                }
            }
        }
    }

    pub(super) fn refresh_us_industry_if_due(&mut self) {
        if !self.us_industry_monitor.refresh_in_flight
            && self
                .us_industry_monitor
                .next_refresh_at
                .is_none_or(|deadline| Instant::now() >= deadline)
        {
            self.refresh_us_industry_now();
        }
    }
}
