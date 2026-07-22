use std::time::Instant;

use super::{App, IndustryMonitorState};
#[cfg(test)]
use crate::tui::status_arbitration::UiMessageSeverity;

#[allow(dead_code)]
impl App {
    pub fn us_industry_state(&self) -> &IndustryMonitorState {
        &self.us_industry_monitor.state
    }

    pub fn us_industry_title_suffix(&self, now: Instant) -> String {
        self.us_industry_monitor.title_suffix(now)
    }

    #[allow(dead_code)]
    #[cfg(test)]
    pub(super) fn refresh_us_industry_now(&mut self) {
        if self.us_industry_monitor.refresh_in_flight {
            return;
        }
        let old_index = self.industry_selected_index();
        let old_selected = self.selected_industry_code.clone();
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
                self.reconcile_industry_selection_after_refresh(old_selected, old_index);
                if let (Ok(path), Some(code)) = (
                    std::env::var("MOO_TUI_DIAGNOSTICS_PATH"),
                    self.selected_industry_code.as_deref(),
                ) {
                    let idx = self.industry_selected_index();
                    if let Some(entry) = self.industry_selected_entry() {
                        let line = format!(
                            "industry_selection checkpoint=after_refresh code={} name={} logical_index={} focus={:?}",
                            code,
                            entry.plate_name,
                            idx.unwrap_or(usize::MAX),
                            self.main_panel_focus
                        );
                        let _ =
                            crate::security::append_private_bounded(path, &line, 1024 * 1024, 1024);
                    }
                }
            }
            Err(error) => {
                if self.us_industry_monitor.record_error(error, completed_at) {
                    self.set_status(UiMessageSeverity::Error, "US Industry refresh failed");
                }
            }
        }
    }

    #[allow(dead_code)]
    #[cfg(test)]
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

    pub fn selected_industry_for_detail(&self) -> Option<&crate::IndustryMonitorEntry> {
        let code = self.selected_industry_code.as_ref()?;
        self.flattened_industry_entries()
            .into_iter()
            .find(|entry| &entry.plate.code == code)
    }

    pub fn industry_selected_entry(&self) -> Option<&crate::IndustryMonitorEntry> {
        self.selected_industry_for_detail()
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

    fn reconcile_industry_selection_after_refresh(
        &mut self,
        previous: Option<String>,
        previous_index: Option<usize>,
    ) {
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
        let target = previous_index
            .map(|idx| idx.min(entries.len().saturating_sub(1)))
            .unwrap_or(0);
        self.selected_industry_code = Some(entries[target].plate.code.clone());
    }

    pub(super) fn ensure_industry_selection(&mut self) {
        if self.selected_industry_code.is_some() {
            return;
        }
        if let Some(first) = self.flattened_industry_entries().first() {
            self.selected_industry_code = Some(first.plate.code.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        tui::model::MainPanelFocus, IndustryMonitorEntry, Market, Security,
        UsIndustryDirectionalRankings,
    };
    use std::time::{Duration, Instant, UNIX_EPOCH};

    fn entry(code: &str, name: &str, cr: f64) -> IndustryMonitorEntry {
        IndustryMonitorEntry {
            plate: Security::new(Market::Us, code),
            plate_name: name.to_string(),
            last_price: Some(100.0),
            change_rate: cr,
            change_value: Some(1.0),
            raise_count: Some(1),
            fall_count: Some(2),
            equal_count: Some(3),
            market_update_time: Some("2026-07-14 11:00:00".into()),
        }
    }

    fn rankings_with(
        codes: &[(&str, &str, f64)],
        losers: &[(&str, &str, f64)],
    ) -> UsIndustryDirectionalRankings {
        UsIndustryDirectionalRankings {
            gainers: codes.iter().map(|(c, n, r)| entry(c, n, *r)).collect(),
            losers: losers.iter().map(|(c, n, r)| entry(c, n, *r)).collect(),
            fetched_at: UNIX_EPOCH + Duration::from_secs(1),
            source_count: 145,
            valid_count: 145,
            positive_count: codes.len(),
            negative_count: losers.len(),
        }
    }

    fn make_app(rankings: UsIndustryDirectionalRankings) -> App {
        let client = crate::tui::ipc::TuiIpcClient::new("/tmp/test.sock");
        let mut app = App::new(client);
        let now = Instant::now();
        app.us_industry_monitor.record_success(rankings, now);
        app.selected_industry_code = app
            .flattened_industry_entries()
            .first()
            .map(|e| e.plate.code.clone());
        app
    }

    fn apply_new_data(app: &mut App, rankings: UsIndustryDirectionalRankings) {
        let now = Instant::now();
        let old_index = app.industry_selected_index();
        let old_code = app.selected_industry_code.clone();
        app.us_industry_monitor.record_success(rankings, now);
        app.reconcile_industry_selection_after_refresh(old_code, old_index);
    }

    #[test]
    fn same_code_survives_reorder() {
        let initial = rankings_with(
            &[("A", "Alpha", 3.0), ("B", "Beta", 2.0), ("C", "Gamma", 1.0)],
            &[],
        );
        let mut app = make_app(initial);
        assert_eq!(app.selected_industry_code.as_deref(), Some("A"));
        // reorder: B, A, C
        let reordered = rankings_with(
            &[("B", "Beta", 4.0), ("A", "Alpha", 3.0), ("C", "Gamma", 1.0)],
            &[],
        );
        let old = app.selected_industry_code.clone();
        let old_idx = app.industry_selected_index();
        app.us_industry_monitor
            .record_success(reordered, Instant::now());
        app.reconcile_industry_selection_after_refresh(old, old_idx);
        assert_eq!(app.selected_industry_code.as_deref(), Some("A"));
    }

    #[test]
    fn removed_code_uses_same_logical_index() {
        let initial = rankings_with(
            &[
                ("A", "Alpha", 3.0),
                ("B", "Beta", 2.0),
                ("C", "Gamma", 1.0),
                ("D", "Delta", 0.5),
            ],
            &[],
        );
        let mut app = make_app(initial);
        // Select D (index 3)
        app.selected_industry_code = Some("D".to_string());
        app.move_industry_selection_next(); // stays at D
        assert_eq!(app.industry_selected_index(), Some(3));
        // Remove D and A (leaving B, C)
        let reduced = rankings_with(&[("B", "Beta", 2.0), ("C", "Gamma", 1.0)], &[]);
        apply_new_data(&mut app, reduced);
        assert_eq!(app.selected_industry_code.as_deref(), Some("C")); // old index 3 clamped to 1
        assert_eq!(app.industry_selected_index(), Some(1));
    }

    #[test]
    fn removed_first_row_selects_new_first() {
        let initial = rankings_with(&[("A", "Alpha", 3.0), ("B", "Beta", 2.0)], &[]);
        let mut app = make_app(initial);
        app.selected_industry_code = Some("A".to_string());
        let removed = rankings_with(&[("B", "Beta", 2.0)], &[]);
        apply_new_data(&mut app, removed);
        assert_eq!(app.selected_industry_code.as_deref(), Some("B"));
        assert_eq!(app.industry_selected_index(), Some(0));
    }

    #[test]
    fn removed_last_row_clamps_to_new_last() {
        let initial = rankings_with(
            &[("A", "Alpha", 3.0), ("B", "Beta", 2.0), ("C", "Gamma", 1.0)],
            &[],
        );
        let mut app = make_app(initial);
        app.selected_industry_code = Some("C".to_string()); // index 2
        let removed = rankings_with(&[("A", "Alpha", 3.0)], &[]); // len=1
        apply_new_data(&mut app, removed);
        assert_eq!(app.selected_industry_code.as_deref(), Some("A")); // clamped to 0
        assert_eq!(app.industry_selected_index(), Some(0));
    }

    #[test]
    fn empty_list_clears_selection() {
        let initial = rankings_with(&[("A", "Alpha", 3.0)], &[]);
        let mut app = make_app(initial);
        let empty = rankings_with(&[], &[]);
        apply_new_data(&mut app, empty);
        assert_eq!(app.selected_industry_code, None);
    }

    #[test]
    fn focus_round_trip_preserves_selection() {
        let initial = rankings_with(&[("A", "Alpha", 3.0), ("B", "Beta", 2.0)], &[]);
        let mut app = make_app(initial);
        assert_eq!(app.selected_industry_code.as_deref(), Some("A"));
        // Simulate: Tab to Industry, down, Tab away, Tab back
        app.main_panel_focus = MainPanelFocus::Watchlist;
        assert_eq!(app.selected_industry_code.as_deref(), Some("A"));
        app.main_panel_focus = MainPanelFocus::Industry;
        assert_eq!(app.selected_industry_code.as_deref(), Some("A"));
    }

    #[test]
    fn cross_gainer_loser_removal_preserves_index() {
        let initial = rankings_with(
            &[("A", "Alpha", 3.0), ("B", "Beta", 2.0)],
            &[("C", "Gamma", -1.0), ("D", "Delta", -2.0)],
        );
        let mut app = make_app(initial);
        app.selected_industry_code = Some("C".to_string()); // first loser, index 2 in flattened [A,B,C,D]
        assert_eq!(app.industry_selected_index(), Some(2));
        // Remove B and C
        let reduced = rankings_with(&[("A", "Alpha", 3.0)], &[("D", "Delta", -2.0)]);
        apply_new_data(&mut app, reduced);
        // old index 2 clamped to new last 1 => D (index 1)
        assert_eq!(app.selected_industry_code.as_deref(), Some("D"));
        assert_eq!(app.industry_selected_index(), Some(1));
    }
}
