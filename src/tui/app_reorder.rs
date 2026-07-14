use super::{App, MainPanelFocus, ScreenState, UiMessageSeverity, UiMessageSource};

impl App {
    pub(super) fn reorder_selected_watchlist(&mut self, direction: crate::WatchlistMoveDirection) {
        if self.main_panel_focus != MainPanelFocus::Watchlist {
            return;
        }
        let Some(model) = self.current_model() else {
            return;
        };
        let old_index = self.selected();
        if model.rows.len() < 2
            || old_index >= model.rows.len()
            || matches!(direction, crate::WatchlistMoveDirection::Up) && old_index == 0
            || matches!(direction, crate::WatchlistMoveDirection::Down)
                && old_index + 1 == model.rows.len()
        {
            return;
        }
        let security = model.rows[old_index].security.clone();
        let Some(group_name) = self.current_group.clone() else {
            return;
        };
        match self
            .client
            .move_watchlist_item(&group_name, security.clone(), direction)
        {
            Ok(result) => {
                let word = match direction {
                    crate::WatchlistMoveDirection::Up => "up",
                    crate::WatchlistMoveDirection::Down => "down",
                };
                let (severity, message) = match result.outcome {
                    crate::WatchlistReorderOutcome::Succeeded
                    | crate::WatchlistReorderOutcome::SucceededAfterReconnectVerification => {
                        self.apply_confirmed_watchlist_order(&result.confirmed_order, &security);
                        (
                            UiMessageSeverity::Success,
                            format!("Watchlist moved {} {word}", security.code),
                        )
                    }
                    crate::WatchlistReorderOutcome::FailedRolledBack
                    | crate::WatchlistReorderOutcome::FailedUnchanged => (
                        UiMessageSeverity::Error,
                        "Watchlist reorder failed; original order restored".into(),
                    ),
                    crate::WatchlistReorderOutcome::FailedRemoteDiverged => {
                        if !result.confirmed_order.is_empty() {
                            self.apply_confirmed_watchlist_order(
                                &result.confirmed_order,
                                &security,
                            );
                        }
                        (
                            UiMessageSeverity::Error,
                            "Watchlist remote order diverged; refreshed from remote".into(),
                        )
                    }
                    crate::WatchlistReorderOutcome::FailedUnavailable => (
                        UiMessageSeverity::Error,
                        "Watchlist reorder unavailable".into(),
                    ),
                };
                self.publish_status(severity, UiMessageSource::System, message);
            }
            Err(error) => {
                self.publish_status(
                    UiMessageSeverity::Error,
                    UiMessageSource::System,
                    format!("Watchlist reorder failed: {error}"),
                );
            }
        }
    }

    fn apply_confirmed_watchlist_order(
        &mut self,
        confirmed: &[crate::Security],
        selected: &crate::Security,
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
