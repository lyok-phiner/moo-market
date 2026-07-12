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
        let mut changed = self
            .membership
            .expire_at(Instant::now(), self.membership_ttl);
        while let Ok(response) = self.membership_worker.try_recv() {
            let Some(pending) = self.membership_pending.take() else {
                continue;
            };
            if response.request_id != pending.request_id {
                continue;
            }
            changed = true;
            match response.result {
                Ok(None) => self.membership = WatchlistMembershipState::Unconfigured,
                Ok(Some((group, symbols))) => {
                    match build_snapshot(
                        group.clone(),
                        symbols,
                        Instant::now(),
                        self.membership_generation + 1,
                    ) {
                        Ok(snapshot) => {
                            self.membership_generation = snapshot.generation;
                            let count = snapshot.symbols.len();
                            self.membership = WatchlistMembershipState::Ready(snapshot);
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
