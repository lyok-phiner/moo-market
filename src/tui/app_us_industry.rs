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
                let old_selected = self.selected_industry_code.clone();
                if self
                    .us_industry_monitor
                    .record_success(result, completed_at)
                {
                    self.set_status(UiMessageSeverity::Success, "US Industry monitor recovered");
                }
                self.reconcile_industry_selection_after_refresh(old_selected);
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

    pub fn industry_selected_index(&self) -> Option<usize> {
        let code = self.selected_industry_code.as_ref()?;
        self.flattened_industry_entries()
            .iter()
            .position(|entry| entry.plate.code == *code)
    }

    pub fn industry_selected_entry(&self) -> Option<&crate::IndustryMonitorEntry> {
        let code = self.selected_industry_code.as_ref()?;
        self.flattened_industry_entries()
            .into_iter()
            .find(|entry| &entry.plate.code == code)
    }

    pub(super) fn move_industry_selection_next(&mut self) {
        self.ensure_industry_selection();
        let entries = self.flattened_industry_entries();
        if entries.is_empty() {
            self.selected_industry_code = None;
            return;
        }
        let current = self.industry_selected_index().unwrap_or(usize::MAX);
        let next = current
            .saturating_add(1)
            .min(entries.len().saturating_sub(1));
        self.selected_industry_code = Some(entries[next].plate.code.clone());
    }

    pub(super) fn move_industry_selection_previous(&mut self) {
        self.ensure_industry_selection();
        let entries = self.flattened_industry_entries();
        if entries.is_empty() {
            self.selected_industry_code = None;
            return;
        }
        let current = self
            .industry_selected_index()
            .unwrap_or(0)
            .min(entries.len().saturating_sub(1));
        let prev = current.saturating_sub(1);
        self.selected_industry_code = Some(entries[prev].plate.code.clone());
    }

    pub fn flattened_industry_entries(&self) -> Vec<&crate::IndustryMonitorEntry> {
        match &self.us_industry_monitor.state {
            IndustryMonitorState::Ready(result) | IndustryMonitorState::Stale { result, .. } => {
                result.gainers.iter().chain(result.losers.iter()).collect()
            }
            IndustryMonitorState::Loading | IndustryMonitorState::Error(_) => Vec::new(),
        }
    }

    fn reconcile_industry_selection_after_refresh(&mut self, previous: Option<String>) {
        let entries = self.flattened_industry_entries();
        if entries.is_empty() {
            self.selected_industry_code = None;
            return;
        }
        if let Some(ref code) = previous {
            if entries.iter().any(|e| e.plate.code == *code) {
                self.selected_industry_code = previous;
                return;
            }
        }
        self.selected_industry_code = Some(entries[0].plate.code.clone());
    }

    fn ensure_industry_selection(&mut self) {
        if self.selected_industry_code.is_some() {
            return;
        }
        if let Some(first) = self.flattened_industry_entries().first() {
            self.selected_industry_code = Some(first.plate.code.clone());
        }
    }
}
