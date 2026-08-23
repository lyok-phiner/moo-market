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
        let symbols = snapshot.ordered_symbols.clone();
        self.active_custom_group_members = symbols.iter().cloned().collect();
        tracing::info!(
            target: "watchlist_source_trace",
            stage = "active_members_refresh",
            group = ?snapshot.group_name,
            symbols = ?symbols
                .iter()
                .map(moo::api::helpers::format_symbol)
                .collect::<Vec<_>>(),
            "WATCHLIST_SOURCE_STAGE"
        );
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
                .filter(|security| !snapshot.ordered_symbols.contains(*security))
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
            row_symbols = rows
                .iter()
                .map(|row| moo::api::helpers::format_symbol(&row.security))
                .collect();
            tracing::info!(
                target: "watchlist_source_trace",
                stage = "render_model_rows",
                group = ?snapshot.group_name,
                symbols = ?row_symbols,
                "WATCHLIST_SOURCE_STAGE"
            );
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
            watchlist_update_source = "membership_replace_preserving_member_quotes",
            membership_generation = snapshot.generation,
            security_count = symbols.len(),
            preserved_quote_count,
            new_quote_missing_count,
            removed_count,
            "merged authoritative Watchlist membership without resetting existing quotes"
        );
        // GOV-013: retain by canonical Security so still-member flashes
        // survive membership replacement (the old qualified-name strings
        // could never match the display-code flash keys).
        self.price_flash.retain_securities(symbols.clone());
        self.current_group = Some(snapshot.group_name.as_str().to_string());
        if let Some(index) = selected_symbol
            .as_ref()
            .and_then(|selected| symbols.iter().position(|symbol| symbol == selected))
        {
            self.watchlist_context.move_active_to(index, symbols.len());
        } else {
            self.clamp_selection_to_rows();
        }
        // P237 — single authoritative candle-universe reconciliation covering
        // the entire current watchlist plus any chart-bound extras. Runs after
        // rows and membership markers are rebuilt so that a live-session
        // restart inside the reconcile observes the final model.
        let candle_outcome = self.reconcile_candle_universe();
        tracing::info!(
            target = "candle.lifecycle",
            stage = "CANDLE_RECONCILE",
            desired_symbols = candle_outcome.diff.added.len() + candle_outcome.diff.retained.len(),
            added = candle_outcome.diff.added.len(),
            removed = candle_outcome.diff.removed.len(),
            "CANDLE_RECONCILE"
        );
        // Restart only when membership actually introduced or removed symbols,
        // or when candles were added and the reconcile did not already restart.
        if new_quote_missing_count > 0
            || removed_count > 0
            || (!candle_outcome.restarted
                && !candle_outcome.diff.added.is_empty()
                && self.initial_load_started
                && self.live_updates.is_some())
        {
            // Quote/membership changes still use the existing full-session
            // restart path. Candle-only additions are reconciled directly
            // above, without restarting an active live session.
            self.restart_live_updates_for_current_model();
        }
    }
}

fn pending_row(symbol: &moo::Security) -> WatchlistTableRow {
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
        rolling_3m_pct: None,
    }
}
fn pending_detail(symbol: &moo::Security) -> SelectedSymbolDetail {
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
