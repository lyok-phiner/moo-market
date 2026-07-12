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
    pub(super) fn clamp_selection_to_rows(&mut self) {
        self.watchlist_context
            .clamp_active_selection_to_len(self.visible_rows_len());
    }
}
