use super::{App, ScreenState};
use crate::tui::model::WatchlistTableRow;

impl App {
    pub fn current_detail(&self) -> Option<&crate::tui::model::SelectedSymbolDetail> {
        self.current_model()?.details.get(self.selected())
    }
    pub fn visible_rows_len(&self) -> usize {
        self.visible_rows().len()
    }
    pub fn visible_rows(&self) -> Vec<WatchlistTableRow> {
        match &self.state {
            ScreenState::Loaded { model, .. } => model.rows.clone(),
            _ => Vec::new(),
        }
    }
    pub(super) fn rows_len(&self) -> usize {
        self.visible_rows_len()
    }
    /// P199 — the security of the currently selected Watchlist row, if any.
    /// This drives the dedicated Candle/RS chart area (charts are no longer
    /// bound to individual rows).
    pub fn selected_row_security(&self) -> Option<moo::Security> {
        self.visible_rows()
            .get(self.selected())
            .map(|row| row.security.clone())
    }
    /// P200 — (re)initialize/reconcile dual chart-slot bindings from the current
    /// authoritative Watchlist order. On first load (or after a reset) the slots
    /// are initialized deterministically; on later refresh, existing valid
    /// bindings are preserved and only invalid slots are re-resolved.
    pub(super) fn reconcile_chart_bindings(&mut self) {
        let rows: Vec<moo::Security> = self
            .visible_rows()
            .iter()
            .map(|row| row.security.clone())
            .collect();
        if self.chart_view.is_empty() {
            self.chart_view.init_from_rows(&rows, self.selected());
        } else {
            self.chart_view.reconcile(&rows);
        }
    }
    pub fn detail_total_rows(&self) -> Option<usize> {
        let detail = self.current_detail()?;
        let fields: usize = 17;
        let candle_rows = detail.candles.len() * 6;
        let error_rows = if detail.errors.is_empty() {
            0
        } else {
            detail.errors.len() + 2
        };
        Some(fields + candle_rows + error_rows)
    }
    pub(super) fn detail_visible_rows(&self) -> usize {
        self.detail_visible_body_rows.get().max(1)
    }
    pub(super) fn clamp_detail_scroll(&mut self) {
        let total = self.detail_total_rows().unwrap_or(0);
        let visible = self.detail_visible_body_rows.get().max(1);
        let max = crate::tui::model::max_detail_scroll_offset(total, visible);
        if self.detail_scroll.offset > max {
            self.detail_scroll.offset = max;
        }
    }
    pub(super) fn clamp_selection_to_rows(&mut self) {
        self.watchlist_context
            .clamp_active_selection_to_len(self.visible_rows_len());
    }
}
