use super::{App, ScreenState};
use crate::tui::model::{apply_filter, SelectedSymbolDetail, WatchlistTableRow};

impl App {
    pub fn current_detail(&self) -> Option<&SelectedSymbolDetail> {
        let model = self.current_model()?;
        if let Some(query) = &self.filter_query {
            if query.is_empty() {
                return model.details.get(self.selected());
            }
            let lower = query.to_lowercase();
            model
                .details
                .iter()
                .zip(model.rows.iter())
                .filter(|(detail, row)| {
                    let symbol_match = row.symbol.to_lowercase().contains(&lower);
                    let name_match = detail.name.to_lowercase().contains(&lower);
                    symbol_match || name_match
                })
                .nth(self.selected())
                .map(|(detail, _)| detail)
        } else {
            model.details.get(self.selected())
        }
    }

    pub fn filter_query(&self) -> Option<&str> {
        self.filter_query.as_deref()
    }

    pub fn filter_input_open(&self) -> bool {
        self.filter_input.is_some()
    }

    pub fn filter_input_value(&self) -> Option<&str> {
        self.filter_input.as_deref()
    }

    /// Number of visible (filtered) rows.
    pub fn visible_rows_len(&self) -> usize {
        self.visible_rows().len()
    }

    /// Returns visible rows (filtered or all).
    pub fn visible_rows(&self) -> Vec<WatchlistTableRow> {
        match &self.state {
            ScreenState::Loaded { model, .. } => {
                if let Some(query) = &self.filter_query {
                    let (filtered_rows, _) = apply_filter(&model.rows, &model.details, query);
                    filtered_rows
                } else {
                    model.rows.clone()
                }
            }
            _ => Vec::new(),
        }
    }

    pub(super) fn rows_len(&self) -> usize {
        self.visible_rows_len()
    }

    pub(super) fn clamp_selection_to_filtered(&mut self) {
        let previous = self.selected();
        self.watchlist_context
            .clamp_active_selection_to_len(self.visible_rows_len());
        if self.selected() != previous {
            self.clear_secondary_feeds();
        }
    }
}
