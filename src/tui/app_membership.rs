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
                            self.replace_watchlist_from_membership(&snapshot);
                            self.sync_rs_universe_from_membership();
                            self.revalidate_benchmark_config();
                            // Rebuild RS request plan with updated subject universe
                            // and benchmark overrides.
                            self.rebuild_rs_plan();
                            // One-time restart of live updates so the plan benchmarks
                            // (e.g. CIBR from GTLB override) are included in the
                            // actual IPC payload.  Subsequent retry ticks will not
                            // restart again because retry_benchmark_requests no
                            // longer triggers restarts for new-plan benchmarks.
                            self.restart_live_updates_for_current_model();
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

    fn sync_rs_universe_from_membership(&mut self) {
        let Some(symbols) = self.membership.ready_symbols() else {
            return;
        };
        let desired: std::collections::HashSet<_> = symbols.iter().cloned().collect();
        let benchmarks: Vec<_> = self.relative_strength.engines.keys().cloned().collect();
        for benchmark in benchmarks {
            let tracked: Vec<_> = self
                .relative_strength
                .engines
                .get(&benchmark)
                .map(|engine| engine.symbols.keys().cloned().collect())
                .unwrap_or_default();
            for symbol in tracked {
                if !desired.contains(&symbol) {
                    if let Some(engine) = self.relative_strength.engines.get_mut(&benchmark) {
                        engine.untrack_symbol(&symbol);
                    }
                    self.relative_strength.requested.remove(&symbol);
                    self.relative_strength.states.remove(&symbol);
                    self.relative_strength.last_error.remove(&symbol);
                }
            }
        }
        if symbols
            .iter()
            .any(|symbol| !self.relative_strength.requested.contains(symbol))
        {
            self.relative_strength.request_universe(symbols);
            self.restart_live_updates_for_current_model();
        }
    }

    pub(super) fn membership_reconnect(&mut self) -> bool {
        self.mark_membership_stale_and_refresh(MembershipRefreshReason::Reconnect)
    }
}
