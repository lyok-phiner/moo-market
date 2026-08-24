use std::time::Instant;

use super::{App, MainPanelFocus, ScreenState, UiMessageSeverity, UiMessageSource};

impl App {
    pub(super) fn reorder_selected_watchlist(&mut self, direction: moo::WatchlistMoveDirection) {
        let input_started = Instant::now();
        if self.main_panel_focus != MainPanelFocus::Watchlist {
            return;
        }
        if self.reorder_pending.is_some() {
            self.publish_status(
                UiMessageSeverity::Info,
                UiMessageSource::System,
                "Watchlist reorder already pending".into(),
            );
            return;
        }
        let Some(model) = self.current_model() else {
            return;
        };
        let old_index = self.selected();
        if model.rows.len() < 2
            || old_index >= model.rows.len()
            || matches!(direction, moo::WatchlistMoveDirection::Up) && old_index == 0
            || matches!(direction, moo::WatchlistMoveDirection::Down)
                && old_index + 1 == model.rows.len()
        {
            return;
        }
        let security = model.rows[old_index].security.clone();
        let base_order: Vec<_> = model.rows.iter().map(|row| row.security.clone()).collect();
        let new_index = match direction {
            moo::WatchlistMoveDirection::Up => old_index - 1,
            moo::WatchlistMoveDirection::Down => old_index + 1,
        };
        let mut target_order = base_order.clone();
        target_order.swap(old_index, new_index);
        let Some(group_name) = self.current_group.clone() else {
            return;
        };
        let request_id = self.wl_allocator.next_id();
        let mutation_id = request_id;
        let base_membership_generation = self.membership_generation;
        let base_connection_generation = self
            .daemon_status
            .as_ref()
            .map_or(0, |status| status.opend.generation);
        let optimistic_started = Instant::now();
        self.apply_confirmed_watchlist_order(&target_order, &security);
        let optimistic_us = optimistic_started.elapsed().as_micros();
        let command = crate::tui::reorder_worker::ReorderCommand {
            request_id,
            mutation_id,
            base_membership_generation,
            base_connection_generation,
            socket_path: self.client.socket_path().to_string(),
            group_name,
            security: security.clone(),
            direction,
        };
        if self.reorder_cmd_tx.send(command).is_err() {
            self.apply_confirmed_watchlist_order(&base_order, &security);
            self.publish_status(
                UiMessageSeverity::Error,
                UiMessageSource::System,
                "Watchlist reorder worker unavailable".into(),
            );
            return;
        }
        self.reorder_pending = Some(crate::tui::reorder_worker::PendingReorder {
            request_id,
            mutation_id,
            base_membership_generation,
            base_connection_generation,
            security,
            base_order,
            target_order,
            started_at: Instant::now(),
        });
        tracing::debug!(
            request_id,
            input_handler_duration_us = input_started.elapsed().as_micros(),
            optimistic_commit_duration_us = optimistic_us,
            "watchlist optimistic reorder dispatched"
        );
    }

    pub(super) fn drain_reorder_outcomes(&mut self) -> bool {
        let mut changed = false;
        while let Ok(outcome) = self.reorder_rx.try_recv() {
            let Some(pending) = self.reorder_pending.take() else {
                continue;
            };
            if pending.request_id != outcome.request_id {
                continue;
            }
            let current_connection_generation = self
                .daemon_status
                .as_ref()
                .map_or(0, |status| status.opend.generation);
            // Compare lifecycle freshness only; this is not a check that all
            // independent remote writes used the same connection generation.
            let stale = pending.base_membership_generation != self.membership_generation
                || current_connection_generation > pending.base_connection_generation
                    && outcome
                        .result
                        .as_ref()
                        .ok()
                        .and_then(|result| result.confirmed_connection_generation)
                        != Some(current_connection_generation);
            if stale {
                tracing::info!(
                    mutation_id = pending.mutation_id,
                    base_membership_generation = pending.base_membership_generation,
                    current_membership_generation = self.membership_generation,
                    base_connection_generation = pending.base_connection_generation,
                    current_connection_generation,
                    stale_response = true,
                    "ignored stale watchlist reorder completion"
                );
                changed = true;
                continue;
            }
            changed = true;
            let (severity, message) = match outcome.result {
                Ok(result)
                    if matches!(
                        result.outcome,
                        moo::WatchlistReorderOutcome::Succeeded
                            | moo::WatchlistReorderOutcome::SucceededAfterReconnectVerification
                    ) && result.confirmed_order == pending.target_order =>
                {
                    (
                        UiMessageSeverity::Success,
                        format!("Watchlist moved {}", pending.security.code),
                    )
                }
                Ok(result) => {
                    let order = if result.confirmed_order.is_empty() {
                        &pending.base_order
                    } else {
                        &result.confirmed_order
                    };
                    self.apply_confirmed_watchlist_order(order, &pending.security);
                    (
                        UiMessageSeverity::Error,
                        "Watchlist reorder reconciled to remote order".into(),
                    )
                }
                Err(error) => {
                    self.apply_confirmed_watchlist_order(&pending.base_order, &pending.security);
                    (
                        UiMessageSeverity::Error,
                        format!("Watchlist reorder failed: {error}"),
                    )
                }
            };
            tracing::debug!(
                request_id = outcome.request_id,
                background_transaction_duration_ms = outcome.duration.as_millis(),
                pending_duration_ms = pending.started_at.elapsed().as_millis(),
                "watchlist reorder background transaction completed"
            );
            self.publish_status(severity, UiMessageSource::System, message);
        }
        changed
    }

    fn apply_confirmed_watchlist_order(
        &mut self,
        confirmed: &[moo::Security],
        selected: &moo::Security,
    ) {
        let ScreenState::Loaded { model, .. } = &mut self.state else {
            return;
        };
        let mut rows = Vec::with_capacity(model.rows.len());
        let mut details = Vec::with_capacity(model.details.len());
        for security in confirmed {
            if let Some(index) = model
                .details
                .iter()
                .position(|detail| &detail.security == security)
            {
                rows.push(model.rows[index].clone());
                details.push(model.details[index].clone());
            }
        }
        if rows.len() != model.rows.len() {
            return;
        }
        model.rows = rows;
        model.details = details;
        if let Some(index) = confirmed.iter().position(|security| security == selected) {
            self.watchlist_context
                .move_active_to(index, confirmed.len());
        }
        self.detail_scroll.reset();
    }
}
