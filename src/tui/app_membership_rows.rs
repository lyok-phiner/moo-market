use std::collections::HashMap;

use super::{App, ScreenState};
use crate::tui::model::{DataState, LiveRowState, SelectedSymbolDetail, WatchlistTableRow};

impl App {
    pub(super) fn replace_watchlist_from_membership(
        &mut self,
        snapshot: &crate::tui::watchlist_membership::WatchlistMembershipSnapshot,
    ) {
        let selected_symbol = self
            .current_model()
            .and_then(|model| model.details.get(self.selected()))
            .map(|detail| detail.security.clone());
        let mut symbols: Vec<_> = snapshot.symbols.iter().cloned().collect();
        symbols.sort_by_key(crate::api::helpers::format_symbol);
        let mut preserved_quote_count = 0usize;
        let mut new_quote_missing_count = 0usize;
        let mut removed_count = 0usize;
        let mut row_symbols = Vec::new();
        if let ScreenState::Loaded { model, .. } = &mut self.state {
            let old_rows: HashMap<_, _> = std::mem::take(&mut model.rows)
                .into_iter()
                .map(|row| (row.security.clone(), row))
                .collect();
            let old_details: HashMap<_, _> = std::mem::take(&mut model.details)
                .into_iter()
                .map(|detail| (detail.security.clone(), detail))
                .collect();
            removed_count = old_rows
                .keys()
                .filter(|security| !snapshot.symbols.contains(*security))
                .count();
            let mut rows = Vec::with_capacity(symbols.len());
            let mut details = Vec::with_capacity(symbols.len());
            for security in &symbols {
                if let (Some(row), Some(detail)) =
                    (old_rows.get(security), old_details.get(security))
                {
                    preserved_quote_count += usize::from(row.last != "--" && row.last != "-");
                    rows.push(row.clone());
                    details.push(detail.clone());
                } else {
                    new_quote_missing_count += 1;
                    rows.push(pending_row(security));
                    details.push(pending_detail(security));
                }
            }
            row_symbols = rows.iter().map(|row| row.symbol.clone()).collect();
            model.membership_generation = Some(snapshot.generation);
            model.rows = rows;
            model.details = details;
            model.data_state = if symbols.is_empty() {
                DataState::Empty
            } else if new_quote_missing_count == 0 {
                DataState::Ok
            } else {
                DataState::Partial
            };
            model.empty_message = symbols.is_empty().then(|| "No symbols in Watchlist".into());
        }
        tracing::debug!(
            watchlist_update_source = "membership_merge",
            membership_generation = snapshot.generation,
            security_count = symbols.len(),
            preserved_quote_count,
            new_quote_missing_count,
            removed_count,
            "merged authoritative Watchlist membership without resetting existing quotes"
        );
        self.price_flash.retain_symbols(row_symbols);
        self.current_group = Some(snapshot.group_name.as_str().to_string());
        if let Some(index) = selected_symbol
            .as_ref()
            .and_then(|selected| symbols.iter().position(|symbol| symbol == selected))
        {
            self.watchlist_context.move_active_to(index, symbols.len());
        } else {
            self.clamp_selection_to_rows();
        }
        // Restart only when membership actually introduced or removed symbols.
        if new_quote_missing_count > 0 || removed_count > 0 {
            self.restart_live_updates_for_current_model();
        }
    }
}

fn pending_row(symbol: &crate::Security) -> WatchlistTableRow {
    WatchlistTableRow {
        security: symbol.clone(),
        symbol: crate::tui::display_code::display_security(symbol),
        last: "--".into(),
        change: "--".into(),
        change_rate: "--".into(),
        snapshot_source: "pending".into(),
        min3: "-".into(),
        min15: "-".into(),
        min60: "-".into(),
        errors: "waiting".into(),
        live_state: LiveRowState::Pending,
    }
}
fn pending_detail(symbol: &crate::Security) -> SelectedSymbolDetail {
    SelectedSymbolDetail {
        security: symbol.clone(),
        symbol: crate::tui::display_code::display_security(symbol),
        name: symbol.code.clone(),
        snapshot: "-".into(),
        snapshot_source: "pending".into(),
        last: "--".into(),
        change: "--".into(),
        change_rate: "--".into(),
        open: "--".into(),
        high: "--".into(),
        low: "--".into(),
        prev_close: "--".into(),
        volume: "--".into(),
        turnover: "--".into(),
        turnover_rate: "--".into(),
        amplitude: "--".into(),
        updated_at: "pending".into(),
        candles: Vec::new(),
        errors: vec!["pending live BasicQuote".into()],
    }
}
