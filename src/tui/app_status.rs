use std::time::Instant;

use super::{App, ScreenState, UiMessageSource};
use crate::tui::status_arbitration::{UiMessageSeverity, UiStatusMessage};

impl App {
    /// Publish a status message through the arbitrator and sync to `last_error`.
    pub(crate) fn publish_status(
        &mut self,
        severity: UiMessageSeverity,
        source: UiMessageSource,
        text: String,
    ) -> bool {
        let now = Instant::now();
        let changed = self.status_arb.publish(severity, source, text, now);
        if changed {
            self.sync_status_to_last_error(now);
        }
        changed
    }

    /// Sync the arbitrator's active message to the `last_error` field for rendering.
    pub(super) fn sync_status_to_last_error(&mut self, now: Instant) -> bool {
        let text = self.status_arb.active_text(now).map(|s| s.to_string());
        match &mut self.state {
            ScreenState::Loaded { last_error, .. } => {
                if *last_error != text {
                    *last_error = text;
                    return true;
                }
                false
            }
            ScreenState::Loading | ScreenState::Error { .. } => false,
        }
    }

    /// Public API: publish a status message with typed severity.
    /// Routes through the arbitrator which handles expiry, priority, dedup.
    pub fn set_status(&mut self, severity: UiMessageSeverity, text: impl Into<String>) {
        self.publish_status(severity, UiMessageSource::System, text.into());
    }

    /// Get the current active status message, if any, for rendering.
    pub fn active_status(&self, now: Instant) -> Option<&UiStatusMessage> {
        self.status_arb.active_status(now)
    }

    /// Clear any expired status message. Call periodically from the main loop.
    pub fn clear_expired_status(&mut self, now: Instant) -> bool {
        if self.status_arb.clear_expired(now) {
            return self.sync_status_to_last_error(now);
        }
        false
    }

    /// Legacy compatibility: publish as LiveIpc Error.
    pub(super) fn set_live_update_error(&mut self, message: String) -> bool {
        self.publish_status(UiMessageSeverity::Error, UiMessageSource::LiveIpc, message)
    }

    pub(super) fn clear_live_update_error(&mut self) -> bool {
        let now = Instant::now();
        self.status_arb.clear_live_ipc_dedup();
        self.status_arb.clear_source(UiMessageSource::LiveIpc, now);
        self.sync_status_to_last_error(now)
    }

    pub(super) fn apply_watchlist_mutation_outcome(
        &mut self,
        outcome: crate::tui::watchlist_mutation::WatchlistMutationOutcome,
    ) -> bool {
        if self
            .wl_pending
            .as_ref()
            .is_some_and(|p| p.request_id == outcome.request_id())
        {
            self.wl_pending = None;
        }
        use crate::tui::watchlist_mutation::WatchlistMutationOutcome as WO;
        match outcome {
            WO::Success {
                symbol,
                operation,
                group_name,
                confirmed_order,
                fence,
                ..
            } => {
                let label = crate::tui::display_code::display_security(&symbol);
                let group = group_name.as_str();
                let msg = match operation {
                    crate::WatchlistModifyOperation::Add => format!("Added {label} to {group}"),
                    _ => format!("Removed {label} from {group}"),
                };
                let current_connection_generation = self
                    .daemon_status
                    .as_ref()
                    .map_or(0, |status| status.opend.generation);
                let current_epoch = self
                    .membership
                    .snapshot()
                    .map(|snapshot| snapshot.daemon_epoch);
                if current_epoch.is_some_and(|epoch| epoch != fence.daemon_epoch)
                    || fence.base_membership_generation != self.membership_generation
                    || fence.confirmed_connection_generation < current_connection_generation
                {
                    tracing::info!(
                        mutation_id = fence.mutation_id,
                        base_membership_generation = fence.base_membership_generation,
                        current_membership_generation = self.membership_generation,
                        confirmed_connection_generation = fence.confirmed_connection_generation,
                        current_connection_generation,
                        stale_response = true,
                        "ignored stale watchlist mutation completion"
                    );
                    return false;
                }
                let generation = fence
                    .confirmed_membership_generation
                    .max(self.membership_generation + 1);
                match self.membership.apply_confirmed_order(
                    fence.daemon_epoch,
                    group_name,
                    confirmed_order,
                    Instant::now(),
                    generation,
                    fence.confirmed_connection_generation,
                ) {
                    Ok(snapshot) => {
                        self.membership_generation = generation;
                        self.replace_watchlist_from_membership(&snapshot);
                    }
                    Err(error) => {
                        return self.publish_status(
                            UiMessageSeverity::Error,
                            UiMessageSource::WatchlistMutation,
                            format!("Watchlist mutation returned invalid membership: {error}"),
                        );
                    }
                }
                self.publish_status(
                    UiMessageSeverity::Success,
                    UiMessageSource::WatchlistMutation,
                    msg,
                )
            }
            WO::RemoteError {
                symbol, message, ..
            } => {
                let label = crate::tui::display_code::display_security(&symbol);
                self.publish_status(
                    UiMessageSeverity::Error,
                    UiMessageSource::WatchlistMutation,
                    format!("Watchlist {label}: {message}"),
                )
            }
            WO::Timeout { symbol, .. } => {
                let label = crate::tui::display_code::display_security(&symbol);
                self.publish_status(
                    UiMessageSeverity::Warning,
                    UiMessageSource::WatchlistMutation,
                    format!("Watchlist {label}: request timed out; final state is unknown"),
                )
            }
            WO::ConnectionLost { symbol, .. } => {
                let label = crate::tui::display_code::display_security(&symbol);
                self.publish_status(
                    UiMessageSeverity::Warning,
                    UiMessageSource::WatchlistMutation,
                    format!("Watchlist {label}: request status unknown after connection loss"),
                )
            }
            WO::ProtocolMismatch { .. } => self.publish_status(
                UiMessageSeverity::Error,
                UiMessageSource::WatchlistMutation,
                "Watchlist response did not match the pending request".to_string(),
            ),
        }
    }
}
