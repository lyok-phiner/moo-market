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
        let chart_symbols = symbols.iter().take(4).cloned().collect::<Vec<_>>();
        let chart_diff = self.candle_universe.transition(chart_symbols);
        let candle_resources_changed =
            !chart_diff.added.is_empty() || !chart_diff.removed.is_empty();
        // Candle feeds are owned by the persistent live-session connection.
        // Do not open a short-lived EnsureSymbolFeeds connection here: its
        // session owner is released on disconnect, which immediately drops
        // the Min3 lease and can race the quote/RS session handshake.
        tracing::info!(
            target = "live.runtime",
            stage = "candle_plan_changed",
            added = chart_diff.added.len(),
            removed = chart_diff.removed.len(),
            "live.runtime.resource_plan"
        );
        tracing::info!(
            target = "candle_lifecycle",
            generation = self.candle_universe.generation,
            added = ?chart_diff.added.iter().map(moo::api::helpers::format_symbol).collect::<Vec<_>>(),
            removed = ?chart_diff.removed.iter().map(moo::api::helpers::format_symbol).collect::<Vec<_>>(),
            order_changed = chart_diff.order_changed,
            "CANDLE_TOP4_UNIVERSE_TRANSITION"
        );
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
        if new_quote_missing_count > 0 || removed_count > 0 || candle_resources_changed {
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
