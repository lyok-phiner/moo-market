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
        let rows = symbols.iter().map(pending_row).collect::<Vec<_>>();
        let details = symbols.iter().map(pending_detail).collect::<Vec<_>>();
        let row_symbols: Vec<_> = rows.iter().map(|row| row.symbol.clone()).collect();
        tracing::info!(
            membership_generation = snapshot.generation,
            membership_member_count = snapshot.symbols.len(),
            members = ?symbols.iter().map(crate::api::helpers::format_symbol).collect::<Vec<_>>(),
            watchlist_row_count = rows.len(),
            rows = ?row_symbols,
            row_cache_generation = snapshot.generation,
            render_invalidated = true,
            "replacing Watchlist model from authoritative membership"
        );
        if let ScreenState::Loaded { model, .. } = &mut self.state {
            model.membership_generation = Some(snapshot.generation);
            model.rows = rows;
            model.details = details;
            model.data_state = if symbols.is_empty() {
                DataState::Empty
            } else {
                DataState::Partial
            };
            model.empty_message = symbols.is_empty().then(|| "No symbols in Watchlist".into());
        }
        debug_assert!(matches!(
            &self.state,
            ScreenState::Loaded { model, .. }
                if model.membership_generation == Some(snapshot.generation)
        ));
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
        self.restart_live_updates_for_current_model();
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
