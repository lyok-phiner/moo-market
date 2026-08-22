use std::collections::{HashMap, HashSet};

use moo::TimelineDatasetKey;

use super::{event::TuiDataEvent, timeline::TimelineClientState};

#[derive(Debug, Default, Clone, PartialEq)]
pub(crate) struct TuiStore {
    pub(crate) timelines: HashMap<TimelineDatasetKey, TimelineClientState>,
    pub(crate) candles: HashMap<moo::Security, super::candles::CandleClientState>,
    pub(crate) candle_generation: u64,
    pub(crate) active_timeline_key: Option<TimelineDatasetKey>,
    pub(crate) timeline_watch_keys: HashSet<TimelineDatasetKey>,
    pub(crate) timeline_resync_keys: HashSet<TimelineDatasetKey>,
}

fn timeline_key_rank(
    key: &TimelineDatasetKey,
    state: &TimelineClientState,
) -> (String, u8, u8, u64, u64) {
    (
        key.requested_trading_date.clone(),
        match key.interval {
            moo::TimelineInterval::OneMinute => 1,
        },
        match key.session_scope {
            moo::TimelineSessionScope::Regular => 1,
        },
        state.last_generation.unwrap_or_default(),
        state.last_revision.unwrap_or_default(),
    )
}

impl TuiStore {
    pub(crate) fn active_timeline_key(&self) -> Option<&TimelineDatasetKey> {
        self.active_timeline_key.as_ref()
    }

    pub(crate) fn timeline_key_for_symbol(
        &self,
        symbol: &moo::Security,
    ) -> Option<TimelineDatasetKey> {
        self.timelines
            .iter()
            .filter(|(key, _)| &key.symbol == symbol)
            .max_by(|(left_key, left_state), (right_key, right_state)| {
                timeline_key_rank(left_key, left_state)
                    .cmp(&timeline_key_rank(right_key, right_state))
            })
            .map(|(key, _)| key.clone())
    }

    pub(crate) fn set_active_timeline_key(&mut self, key: TimelineDatasetKey) {
        self.active_timeline_key = Some(key.clone());
        self.state_for(key.clone()).select_key(key);
    }

    /// Select the exact keyed dataset for the currently visible symbol. This
    /// is a routing operation only; canonical state remains keyed by the full
    /// `TimelineDatasetKey`.
    pub(crate) fn activate_timeline_for_symbol(&mut self, symbol: &moo::Security) -> bool {
        let candidate = self
            .active_timeline_key
            .as_ref()
            .filter(|key| &key.symbol == symbol)
            .cloned()
            .or_else(|| {
                self.timelines
                    .keys()
                    .find(|key| &key.symbol == symbol)
                    .cloned()
            });
        let Some(key) = candidate else { return false };
        if self.active_timeline_key.as_ref() == Some(&key) {
            return false;
        }
        self.set_active_timeline_key(key);
        true
    }

    pub(crate) fn watch_timeline_key(&mut self, key: TimelineDatasetKey) {
        self.timeline_watch_keys.insert(key);
    }

    pub(crate) fn unwatch_timeline_key(&mut self, key: &TimelineDatasetKey) {
        self.timeline_watch_keys.remove(key);
    }

    pub(crate) fn mark_timeline_resync(&mut self, key: TimelineDatasetKey) {
        self.timeline_resync_keys.insert(key);
    }

    pub(crate) fn timeline_snapshot_by_key(
        &self,
        key: &TimelineDatasetKey,
    ) -> Option<&super::timeline::TimelineSnapshot> {
        self.timelines
            .get(key)
            .and_then(|state| state.snapshot.as_ref())
    }

    pub(crate) fn dispatch(&mut self, event: TuiDataEvent) -> bool {
        let accepted = match event {
            TuiDataEvent::SelectSymbol(_) => true,
            TuiDataEvent::TimelineKeySnapshot(input) => {
                self.apply_snapshot(input.key.clone(), input.snapshot)
            }
            TuiDataEvent::TimelineKeyReplacement(input) => {
                self.apply_replacement(input.key.clone(), input.snapshot)
            }
            TuiDataEvent::TimelineKeyStatus {
                key,
                status,
                generation,
                revision,
            } => self.apply_status(key, status, generation, revision),
            TuiDataEvent::TimelineKeyResetRequired { key, reset } => {
                self.state_for(key.clone()).reset_required(
                    key.symbol.clone(),
                    reset.generation,
                    reset.revision,
                );
                true
            }
            TuiDataEvent::CandleSnapshot(snapshot) => self.apply_candle_snapshot(snapshot),
            TuiDataEvent::CandleUpdate(update) => self.apply_candle_update(update),
            TuiDataEvent::CandleRelease { symbol, generation } => {
                if generation >= self.candle_generation {
                    self.candles.remove(&symbol);
                    true
                } else {
                    false
                }
            }
            TuiDataEvent::IpcConnected { client_generation } => {
                for state in self.timelines.values_mut() {
                    state.connected(client_generation);
                }
                true
            }
            TuiDataEvent::IpcDisconnected => {
                for state in self.timelines.values_mut() {
                    state.disconnected();
                }
                true
            }
        };
        tracing::info!(target: "timeline_evidence", accepted, active_key = ?self.active_timeline_key, "TIMELINE_TUI_STORE_UPDATE");
        accepted
    }

    fn apply_candle_snapshot(&mut self, snapshot: moo::CanonicalCandleSnapshot) -> bool {
        let incoming_symbol = snapshot.symbol.clone();
        let incoming_generation = snapshot.generation;
        let incoming_revision = snapshot.revision;
        let incoming_count = snapshot.candles.len();
        if snapshot.generation == 0 || snapshot.generation < self.candle_generation {
            return false;
        }
        if snapshot.generation > self.candle_generation {
            self.candle_generation = snapshot.generation;
            self.candles
                .retain(|_, state| state.generation == self.candle_generation);
        }
        let incoming_last = snapshot.candles.last().map(|c| c.minute.value());
        let accepted = match self.candles.get_mut(&snapshot.symbol) {
            Some(state) => state.replace_snapshot(snapshot),
            None => {
                let symbol = snapshot.symbol.clone();
                self.candles.insert(
                    symbol,
                    super::candles::CandleClientState::from_snapshot(snapshot),
                );
                true
            }
        };
        // P219: TUI receive (pre-gate) and apply-decision (post-gate) diagnostics.
        if std::env::var("MOO_TRACE_CANDLES")
            .is_ok_and(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        {
            let store_last = self
                .candles
                .get(&incoming_symbol)
                .and_then(|s| s.candles.keys().next_back().copied());
            tracing::info!(
                target = "candle.runtime",
                stage = "CANDLE_PIPELINE",
                step = "tui_recv",
                symbol = %moo::api::helpers::format_symbol(&incoming_symbol),
                generation = incoming_generation,
                revision = incoming_revision,
                count = incoming_count,
                last_time = ?incoming_last,
                "CANDLE_PIPELINE"
            );
            tracing::info!(
                target = "candle.runtime",
                stage = "CANDLE_PIPELINE",
                step = "tui_apply",
                symbol = %moo::api::helpers::format_symbol(&incoming_symbol),
                accepted,
                reason = if !accepted { "revision_not_greater_or_generation_stale" } else { "ok" },
                incoming_generation,
                incoming_revision,
                current_generation = self.candle_generation,
                current_revision = self
                    .candles
                    .get(&incoming_symbol)
                    .map(|s| s.revision)
                    .unwrap_or(0),
                final_store_last_time = ?store_last,
                "CANDLE_PIPELINE"
            );
        }
        if std::env::var("MOO_TRACE_CANDLES")
            .is_ok_and(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        {
            tracing::info!(target: "candle.runtime", event = "store_snapshot", accepted, symbol = %moo::api::helpers::format_symbol(&incoming_symbol), chart_generation = incoming_generation, revision = incoming_revision, candle_count = incoming_count, active_generation = self.candle_generation, "candle.runtime.store_decision");
        }
        if accepted
            && std::env::var("MOO_VERIFY_CANDLES")
                .is_ok_and(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        {
            if let Some(state) = self.candles.get(&incoming_symbol) {
                for candle in state.candles.values() {
                    tracing::info!(target = "candle.verify", record = "TUI_STATE", symbol = %moo::api::helpers::format_symbol(&incoming_symbol), session_date = %state.session, native_time_key = ?candle.minute.value(), slot = candle.minute.value() / 3, open = candle.open, high = candle.high, low = candle.low, close = candle.close, volume = candle.volume, turnover = ?candle.turnover, generation = state.generation, revision = state.revision, "candle.verify.tui");
                }
            }
        }
        if std::env::var("MOO_TRACE_CANDLES")
            .is_ok_and(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        {
            tracing::info!(target = "candle.runtime", stage = "store_snapshot", accepted, symbol = %moo::api::helpers::format_symbol(&incoming_symbol), chart_generation = incoming_generation, revision = incoming_revision, candle_count = incoming_count, active_generation = self.candle_generation, "candle.runtime.store_decision");
        }
        accepted
    }

    fn apply_candle_update(&mut self, update: moo::CanonicalCandleUpdate) -> bool {
        if update.generation == 0 || update.generation != self.candle_generation {
            return false;
        }
        let Some(state) = self.candles.get_mut(&update.symbol) else {
            return false;
        };
        if state.generation != update.generation
            || state.session != update.session
            || update.revision <= state.revision
        {
            return false;
        }
        let update_minute = update.candle.as_ref().map(|c| c.minute.value());
        if let Some(candle) = update.candle {
            let minute = candle.minute.value();
            state.candles.insert(minute, candle);
            state.blank_minutes.remove(&minute);
        } else if let Some(minute) = update.blank_minute {
            state.candles.remove(&minute);
            state.blank_minutes.insert(minute, ());
        }
        state.revision = update.revision;
        if std::env::var("MOO_TRACE_CANDLES")
            .is_ok_and(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        {
            tracing::info!(target = "candle.runtime", stage = "store_update", accepted = true, symbol = %moo::api::helpers::format_symbol(&update.symbol), revision = update.revision, time_key = ?update_minute, "candle.runtime.store_update");
        }
        if std::env::var("MOO_VERIFY_CANDLES")
            .is_ok_and(|value| value == "1" || value.eq_ignore_ascii_case("true"))
        {
            if let Some(candle) = update_minute.and_then(|minute| state.candles.get(&minute)) {
                tracing::info!(target = "candle.verify", record = "TUI_STATE", symbol = %moo::api::helpers::format_symbol(&update.symbol), session_date = %state.session, slot = candle.minute.value() / 3, open = candle.open, high = candle.high, low = candle.low, close = candle.close, volume = candle.volume, turnover = ?candle.turnover, generation = state.generation, revision = state.revision, "candle.verify.tui");
            }
        }
        true
    }

    fn state_for(&mut self, key: TimelineDatasetKey) -> &mut TimelineClientState {
        self.timelines.entry(key.clone()).or_insert_with(|| {
            let mut state = TimelineClientState::default();
            state.select_key(key);
            state
        })
    }

    fn apply_replacement(
        &mut self,
        key: TimelineDatasetKey,
        input: super::event::TimelineSnapshotInput,
    ) -> bool {
        self.state_for(key).apply_replacement(input)
    }

    fn apply_snapshot(
        &mut self,
        key: TimelineDatasetKey,
        input: super::event::TimelineSnapshotInput,
    ) -> bool {
        let accepted = self.state_for(key.clone()).apply_snapshot(input);
        if self.active_timeline_key.is_none() {
            self.active_timeline_key = Some(key.clone());
        }
        accepted
    }

    fn apply_status(
        &mut self,
        key: TimelineDatasetKey,
        status: super::event::TimelineStatusInput,
        generation: u64,
        revision: Option<u64>,
    ) -> bool {
        self.state_for(key.clone())
            .apply_status(key.symbol.clone(), status, generation, revision)
    }
}

#[cfg(test)]
mod performance_budget_tests {
    use super::*;
    use crate::tui::data::event::TimelineStatusInput;
    use moo::{Market, Security, TimelineInterval, TimelineSessionScope};

    fn key() -> TimelineDatasetKey {
        TimelineDatasetKey {
            symbol: Security::new(Market::Us, "BUDGET"),
            requested_trading_date: "2026-07-31".into(),
            interval: TimelineInterval::OneMinute,
            session_scope: TimelineSessionScope::Regular,
        }
    }

    #[test]
    fn duplicate_snapshot_revision_is_a_store_noop() {
        let mut state = TimelineClientState::default();
        state.select_key(key());
        let snapshot = super::super::event::TimelineSnapshotInput {
            key: key(),
            canonical: None,
            forming_bar: None,
            completed_bars: Vec::new(),
            symbol: Security::new(Market::Us, "BUDGET"),
            display_name: "Budget".into(),
            trading_date: "2026-07-31".into(),
            timezone: "America/New_York".into(),
            session_open: "09:30".into(),
            session_close: "16:00".into(),
            session_minutes: 390,
            previous_close: None,
            points: Vec::new(),
            status: TimelineStatusInput::ReadyEmpty,
            generation: 1,
            revision: 1,
            completed_revision: 1,
            live_revision: 0,
        };
        assert!(state.apply_snapshot(snapshot.clone()));
        assert!(!state.apply_snapshot(snapshot));
        assert_eq!(state.last_revision, Some(1));
    }
}
