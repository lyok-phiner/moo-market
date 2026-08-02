use std::time::Instant;

use super::{
    App, MembershipView, PendingWatchlistMembershipRequest, UiMessageSeverity, UiMessageSource,
    WatchlistMembershipState,
};
use crate::tui::watchlist_membership::{build_snapshot, MembershipRefreshReason};

impl App {
    pub fn membership_view(&self, symbol: &crate::Security) -> MembershipView {
        self.membership.view(symbol)
    }

    pub fn refresh_membership(&mut self, reason: MembershipRefreshReason) -> bool {
        if self.membership_pending.is_some() {
            if matches!(reason, MembershipRefreshReason::Mutation) {
                self.membership_refresh_queued = true;
            }
            return false;
        }
        let pending = PendingWatchlistMembershipRequest {
            request_id: self.wl_allocator.next_id(),
            started_at: Instant::now(),
            reason,
        };
        let last_snapshot = self.membership.snapshot().cloned();
        self.membership = WatchlistMembershipState::Loading { last_snapshot };
        if !self
            .membership_worker
            .dispatch(self.client.socket_path().to_string(), pending.clone())
        {
            self.membership = WatchlistMembershipState::Error {
                last_snapshot: self.membership.snapshot().cloned(),
                message: "membership refresh worker unavailable".into(),
            };
            return false;
        }
        self.membership_pending = Some(pending);
        true
    }

    pub(super) fn drain_membership_refresh(&mut self) -> bool {
        let mut changed = false;
        // Expiry marks membership stale, but must not issue a new IPC request
        // on every event-loop iteration. Refresh only when the TTL expires and
        // no request is already in flight.
        if self
            .membership
            .expire_at(Instant::now(), self.membership_ttl)
            && self.membership_pending.is_none()
        {
            changed |= self.refresh_membership(MembershipRefreshReason::Manual);
        }
        while let Ok(response) = self.membership_worker.try_recv() {
            let Some(pending) = self.membership_pending.take() else {
                continue;
            };
            if response.request_id != pending.request_id {
                continue;
            }
            changed = true;
            match response.result {
                Ok(None) => {
                    tracing::info!(
                        configured_group_request_id = response.request_id,
                        configured_group_response_kind = "not_configured",
                        membership_generation = self.membership_generation,
                        "Watchlist membership state transition to Unconfigured"
                    );
                    self.membership = WatchlistMembershipState::Unconfigured;
                }
                Ok(Some((
                    daemon_epoch,
                    membership_version,
                    connection_generation,
                    group,
                    symbols,
                ))) => {
                    let current_epoch = self
                        .membership
                        .snapshot()
                        .map(|snapshot| snapshot.daemon_epoch);
                    if current_epoch == Some(daemon_epoch)
                        && membership_version < self.membership_generation
                    {
                        continue;
                    }
                    match build_snapshot(
                        daemon_epoch,
                        group.clone(),
                        symbols,
                        Instant::now(),
                        membership_version,
                        connection_generation,
                    ) {
                        Ok(snapshot) => {
                            self.membership_generation = snapshot.generation;
                            tracing::info!(
                                configured_group_request_id = response.request_id,
                                configured_group_response_kind = "configured",
                                configured_group_name = group.as_str(),
                                membership_generation = self.membership_generation,
                                "Watchlist membership state transition to Ready"
                            );
                            let count = snapshot.ordered_symbols.len();
                            self.membership = WatchlistMembershipState::Ready(snapshot.clone());
                            // Membership is authoritative for every successful
                            // refresh. This also repairs a TUI that connected
                            // before daemon bootstrap populated its snapshot.
                            // replace_watchlist_from_membership restarts the live
                            // session only when membership actually changes. Do not
                            // unconditionally restart it here: Connected would then
                            // trigger membership refresh, creating a reconnect /
                            // membership feedback loop.
                            self.replace_watchlist_from_membership(&snapshot);
                            if pending.reason != MembershipRefreshReason::Startup {
                                self.publish_status(
                                    UiMessageSeverity::Success,
                                    UiMessageSource::System,
                                    format!(
                                        "Watchlist membership refreshed: {count} symbols in {}",
                                        group.as_str()
                                    ),
                                );
                            }
                        }
                        Err(message) => self.membership_refresh_error(message),
                    }
                }
                Err(message) => self.membership_refresh_error(message),
            }
            if self.membership_refresh_queued {
                self.membership_refresh_queued = false;
                self.refresh_membership(MembershipRefreshReason::Mutation);
            }
        }
        changed
    }

    fn membership_refresh_error(&mut self, message: String) {
        let last_snapshot = self.membership.snapshot().cloned();
        self.membership = WatchlistMembershipState::Error {
            last_snapshot,
            message: message.clone(),
        };
        self.publish_status(
            UiMessageSeverity::Error,
            UiMessageSource::System,
            format!("Watchlist refresh failed; membership markers are hidden: {message}"),
        );
    }

    pub(super) fn mark_membership_stale_and_refresh(
        &mut self,
        reason: MembershipRefreshReason,
    ) -> bool {
        self.membership.mark_stale();
        self.refresh_membership(reason)
    }

    pub(super) fn membership_reconnect(&mut self) -> bool {
        self.mark_membership_stale_and_refresh(MembershipRefreshReason::Reconnect)
    }
}
