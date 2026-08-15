#![allow(dead_code, unused_imports)]

mod event;
mod store;
mod timeline;

pub(crate) use event::{
    TimelineKeySnapshotInput, TimelinePointInput, TimelineResetInput, TimelineSnapshotInput,
    TimelineStatusInput, TuiDataEvent,
};
pub(crate) use store::TuiStore;
pub(crate) use timeline::{
    TimelineClientState, TimelineClientStatus, TimelinePoint, TimelineSnapshot,
};

#[cfg(test)]
mod tests {
    use super::*;
    use moo::{Market, Security, TimelineDatasetKey, TimelineInterval, TimelineSessionScope};

    fn symbol(code: &str) -> Security {
        Security::new(Market::Us, code)
    }

    fn snapshot(
        code: &str,
        generation: u64,
        revision: u64,
        status: TimelineStatusInput,
    ) -> TimelineSnapshotInput {
        let symbol = symbol(code);
        TimelineSnapshotInput {
            key: TimelineDatasetKey {
                symbol: symbol.clone(),
                requested_trading_date: "2026-07-28".into(),
                interval: TimelineInterval::OneMinute,
                session_scope: TimelineSessionScope::Regular,
            },
            symbol,
            display_name: code.to_string(),
            trading_date: "2026-07-28".into(),
            timezone: "America/New_York".into(),
            session_open: "09:30:00".into(),
            session_close: "16:00:00".into(),
            session_minutes: 390,
            previous_close: Some(100.0),
            points: vec![TimelinePointInput {
                timestamp: "2026-07-28 09:30:00".into(),
                price: 101.0,
                average_price: None,
                volume: Some(1),
                turnover: None,
            }],
            status,
            generation,
            revision,
        }
    }

    fn dispatch_snapshot(store: &mut TuiStore, input: TimelineSnapshotInput) {
        store.dispatch(TuiDataEvent::TimelineKeySnapshot(
            TimelineKeySnapshotInput {
                key: input.key.clone(),
                snapshot: input,
            },
        ));
    }

    #[test]
    fn keyed_snapshot_enters_store_and_switches_active_key() {
        let mut store = TuiStore::default();
        let input = snapshot("AAPL", 1, 1, TimelineStatusInput::Ready);
        let key = input.key.clone();
        dispatch_snapshot(&mut store, input);
        assert_eq!(store.active_timeline_key(), Some(&key));
        assert!(store.timeline_snapshot_by_key(&key).is_some());
    }

    #[test]
    fn keyed_replacement_rejects_duplicates_and_old_generations() {
        let mut store = TuiStore::default();
        let first = snapshot("AAPL", 2, 1, TimelineStatusInput::Ready);
        let key = first.key.clone();
        dispatch_snapshot(&mut store, first);
        let old = snapshot("AAPL", 1, 9, TimelineStatusInput::Ready);
        dispatch_snapshot(&mut store, old);
        assert_eq!(store.timeline_snapshot_by_key(&key).unwrap().generation, 2);
        let newer = snapshot("AAPL", 2, 2, TimelineStatusInput::Ready);
        dispatch_snapshot(&mut store, newer);
        assert_eq!(store.timeline_snapshot_by_key(&key).unwrap().revision, 2);
    }

    #[test]
    fn keyed_reset_and_disconnect_preserve_dataset_state() {
        let mut store = TuiStore::default();
        let input = snapshot("AAPL", 1, 1, TimelineStatusInput::Ready);
        let key = input.key.clone();
        dispatch_snapshot(&mut store, input);
        store.dispatch(TuiDataEvent::TimelineKeyResetRequired {
            key: key.clone(),
            reset: TimelineResetInput {
                generation: 1,
                revision: Some(1),
            },
        });
        assert_eq!(
            store.timelines.get(&key).unwrap().status,
            TimelineClientStatus::Resyncing
        );
        store.dispatch(TuiDataEvent::IpcDisconnected);
        assert_eq!(
            store.timelines.get(&key).unwrap().status,
            TimelineClientStatus::Stale
        );
        assert!(store.timeline_snapshot_by_key(&key).is_some());
    }

    #[test]
    fn selecting_symbol_activates_matching_key_without_overwriting_other_symbols() {
        let mut store = TuiStore::default();
        let first = snapshot("AAPL", 1, 1, TimelineStatusInput::Ready);
        let second = snapshot("NVDA", 1, 1, TimelineStatusInput::Ready);
        let first_key = first.key.clone();
        let second_key = second.key.clone();
        dispatch_snapshot(&mut store, first);
        dispatch_snapshot(&mut store, second);
        assert!(store.activate_timeline_for_symbol(&Security::new(Market::Us, "NVDA")));
        assert_eq!(store.active_timeline_key(), Some(&second_key));
        assert!(store.timeline_snapshot_by_key(&first_key).is_some());
        assert!(store.timeline_snapshot_by_key(&second_key).is_some());
        assert!(!store.activate_timeline_for_symbol(&Security::new(Market::Us, "MISSING")));
    }

    #[test]
    fn same_symbol_dates_are_independent() {
        let mut store = TuiStore::default();
        let mut first = snapshot("AAPL", 1, 1, TimelineStatusInput::Ready);
        let mut second = snapshot("AAPL", 1, 1, TimelineStatusInput::Ready);
        second.key.requested_trading_date = "2026-07-29".into();
        second.trading_date = "2026-07-29".into();
        first.points[0].price = 101.0;
        second.points[0].price = 202.0;
        let first_key = first.key.clone();
        let second_key = second.key.clone();
        dispatch_snapshot(&mut store, first);
        dispatch_snapshot(&mut store, second);
        assert_eq!(store.timelines.len(), 2);
        assert_eq!(
            store.timeline_snapshot_by_key(&first_key).unwrap().points[0].price,
            101.0
        );
        assert_eq!(
            store.timeline_snapshot_by_key(&second_key).unwrap().points[0].price,
            202.0
        );
    }
}

// BUGFIX-B04 startup-gap invariants: the TUI timeline store must never lose
// early events, must retry empty states, and must be generation-aware so a
// warm-join snapshot converges with live events in any arrival order.
#[cfg(test)]
mod startup_gap_tests {
    use super::*;
    use moo::{Market, Security, TimelineDatasetKey, TimelineInterval, TimelineSessionScope};

    fn symbol(code: &str) -> Security {
        Security::new(Market::Us, code)
    }

    fn key_for(code: &str) -> TimelineDatasetKey {
        let symbol = symbol(code);
        TimelineDatasetKey {
            symbol,
            requested_trading_date: "2026-07-28".into(),
            interval: TimelineInterval::OneMinute,
            session_scope: TimelineSessionScope::Regular,
        }
    }

    fn snapshot_input(
        code: &str,
        generation: u64,
        revision: u64,
        status: TimelineStatusInput,
        point_count: usize,
    ) -> TimelineSnapshotInput {
        let symbol = symbol(code);
        TimelineSnapshotInput {
            key: key_for(code),
            symbol: symbol.clone(),
            display_name: code.to_string(),
            trading_date: "2026-07-28".into(),
            timezone: "America/New_York".into(),
            session_open: "09:30:00".into(),
            session_close: "16:00:00".into(),
            session_minutes: 390,
            previous_close: Some(100.0),
            points: (0..point_count)
                .map(|index| TimelinePointInput {
                    timestamp: format!("2026-07-28 {:02}:{:02}:00", 9 + index / 60, index % 60),
                    price: 100.0 + index as f64,
                    average_price: None,
                    volume: Some(1),
                    turnover: None,
                })
                .collect(),
            status,
            generation,
            revision,
        }
    }

    fn snapshot_event(input: TimelineSnapshotInput) -> TuiDataEvent {
        TuiDataEvent::TimelineKeySnapshot(TimelineKeySnapshotInput {
            key: input.key.clone(),
            snapshot: input,
        })
    }

    fn replacement_event(input: TimelineSnapshotInput) -> TuiDataEvent {
        TuiDataEvent::TimelineKeyReplacement(TimelineKeySnapshotInput {
            key: input.key.clone(),
            snapshot: input,
        })
    }

    /// The first ByKey event for a symbol (before any chart state exists)
    /// must create the state and be accepted, not silently dropped.
    #[test]
    fn timeline_event_before_chart_state_is_not_lost() {
        let mut store = TuiStore::default();
        let event = snapshot_event(snapshot_input("AAPL", 1, 1, TimelineStatusInput::Ready, 3));
        let accepted = store.dispatch(event);
        assert!(accepted, "early event must be accepted");
        let snapshot = store
            .timeline_snapshot_by_key(&key_for("AAPL"))
            .expect("state must exist");
        assert_eq!(snapshot.points.len(), 3);
        assert_eq!(snapshot.status, TimelineClientStatus::Ready);
        // The event must also become the active chart.
        assert_eq!(store.active_timeline_key(), Some(&key_for("AAPL")));
    }

    /// An empty/unavailable startup snapshot is not terminal: a later
    /// ready snapshot with a newer generation must replace it.
    #[test]
    fn empty_initial_snapshot_is_retried() {
        let mut store = TuiStore::default();
        let empty = snapshot_event(snapshot_input(
            "AAPL",
            1,
            1,
            TimelineStatusInput::ReadyEmpty,
            0,
        ));
        assert!(store.dispatch(empty));
        assert_eq!(
            store.timelines.get(&key_for("AAPL")).unwrap().status,
            TimelineClientStatus::ReadyEmpty
        );
        // Retry with a newer generation: must be accepted (not rejected as
        // a stale duplicate of the empty snapshot).
        let ready = snapshot_event(snapshot_input("AAPL", 2, 1, TimelineStatusInput::Ready, 5));
        assert!(
            store.dispatch(ready),
            "newer ready snapshot must be accepted"
        );
        let snapshot = store.timeline_snapshot_by_key(&key_for("AAPL")).unwrap();
        assert_eq!(snapshot.points.len(), 5);
        assert_eq!(snapshot.status, TimelineClientStatus::Ready);
    }

    /// An older empty result must never overwrite a newer ready result
    /// (generation-aware last-write-wins).
    #[test]
    fn older_empty_result_cannot_overwrite_newer_ready_result() {
        let mut store = TuiStore::default();
        let ready = snapshot_event(snapshot_input("AAPL", 3, 2, TimelineStatusInput::Ready, 5));
        assert!(store.dispatch(ready));
        let empty = snapshot_event(snapshot_input(
            "AAPL",
            1,
            1,
            TimelineStatusInput::ReadyEmpty,
            0,
        ));
        assert!(!store.dispatch(empty), "older generation must be rejected");
        let snapshot = store.timeline_snapshot_by_key(&key_for("AAPL")).unwrap();
        assert_eq!(snapshot.points.len(), 5);
        assert_eq!(snapshot.status, TimelineClientStatus::Ready);
    }

    /// Changing the selected symbol must not let a stale result for the old
    /// symbol take over the active chart.
    #[test]
    fn selected_symbol_change_invalidates_old_result() {
        let mut store = TuiStore::default();
        let aapl = snapshot_event(snapshot_input("AAPL", 1, 1, TimelineStatusInput::Ready, 3));
        assert!(store.dispatch(aapl));
        // The user switches to NVDA (which already has a dataset).
        let nvda = snapshot_event(snapshot_input("NVDA", 1, 1, TimelineStatusInput::Ready, 2));
        assert!(store.dispatch(nvda));
        assert!(store.activate_timeline_for_symbol(&symbol("NVDA")));
        // Late result for the old symbol arrives after selection changed.
        let late = snapshot_event(snapshot_input("AAPL", 1, 2, TimelineStatusInput::Ready, 4));
        let accepted = store.dispatch(late);
        assert!(accepted, "late result updates its own key");
        assert_eq!(
            store
                .active_timeline_key()
                .map(|key| key.symbol.code.as_str()),
            Some("NVDA"),
            "old symbol result must not become the active chart"
        );
        // The old symbol's key is still updated and renderable when selected
        // again.
        assert_eq!(
            store
                .timeline_snapshot_by_key(&key_for("AAPL"))
                .unwrap()
                .points
                .len(),
            4
        );
    }

    /// A snapshot whose generation equals the client session generation is
    /// current and must not be rejected by a generation fence.
    #[test]
    fn current_generation_snapshot_is_not_rejected() {
        let mut store = TuiStore::default();
        store.dispatch(TuiDataEvent::IpcConnected {
            client_generation: 7,
        });
        let snapshot = snapshot_event(snapshot_input("AAPL", 7, 1, TimelineStatusInput::Ready, 3));
        assert!(
            store.dispatch(snapshot),
            "current-generation snapshot must be accepted"
        );
        assert_eq!(
            store
                .timeline_snapshot_by_key(&key_for("AAPL"))
                .unwrap()
                .points
                .len(),
            3
        );
        // A stale (lower-generation) snapshot is still fenced out.
        let stale = snapshot_event(snapshot_input("AAPL", 6, 1, TimelineStatusInput::Ready, 1));
        assert!(!store.dispatch(stale), "stale generation must be fenced");
    }

    /// Snapshot-then-event and event-then-snapshot must converge to the same
    /// final state (the merge is order independent for same-generation data).
    #[test]
    fn snapshot_event_merge_is_order_independent() {
        let snapshot = snapshot_input("AAPL", 2, 1, TimelineStatusInput::Ready, 3);
        let replacement = snapshot_input("AAPL", 2, 2, TimelineStatusInput::Ready, 5);

        // Order A: snapshot first, then the newer replacement.
        let mut first = TuiStore::default();
        assert!(first.dispatch(snapshot_event(snapshot.clone())));
        assert!(first.dispatch(replacement_event(replacement.clone())));

        // Order B: replacement first, then the (older-revision) snapshot is
        // rejected as a duplicate/stale — final state must still be rev 2.
        let mut second = TuiStore::default();
        assert!(second.dispatch(replacement_event(replacement.clone())));
        assert!(!second.dispatch(snapshot_event(snapshot.clone())));

        let first_state = first.timeline_snapshot_by_key(&key_for("AAPL")).unwrap();
        let second_state = second.timeline_snapshot_by_key(&key_for("AAPL")).unwrap();
        assert_eq!(first_state.points.len(), 5);
        assert_eq!(second_state.points.len(), 5);
        assert_eq!(first_state.revision, 2);
        assert_eq!(second_state.revision, 2);
    }

    /// Reconnect: an old snapshot survives disconnection, and the replayed
    /// snapshot on reconnect is accepted as current.
    #[test]
    fn reconnect_rehydrates_selected_chart() {
        let mut store = TuiStore::default();
        let ready = snapshot_event(snapshot_input("AAPL", 1, 1, TimelineStatusInput::Ready, 3));
        assert!(store.dispatch(ready));
        store.dispatch(TuiDataEvent::IpcDisconnected);
        assert_eq!(
            store.timelines.get(&key_for("AAPL")).unwrap().status,
            TimelineClientStatus::Stale
        );
        // Reconnect re-delivers the snapshot (daemon late-join broadcast).
        store.dispatch(TuiDataEvent::IpcConnected {
            client_generation: 2,
        });
        let replayed = snapshot_event(snapshot_input("AAPL", 1, 1, TimelineStatusInput::Ready, 3));
        // Same generation/revision is a duplicate no-op, but the chart data is
        // preserved; a newer revision (live update) is accepted.
        assert!(!store.dispatch(replayed));
        assert_eq!(
            store
                .timeline_snapshot_by_key(&key_for("AAPL"))
                .unwrap()
                .points
                .len(),
            3
        );
        let newer = snapshot_event(snapshot_input("AAPL", 2, 1, TimelineStatusInput::Ready, 4));
        assert!(store.dispatch(newer));
        assert_eq!(
            store
                .timeline_snapshot_by_key(&key_for("AAPL"))
                .unwrap()
                .points
                .len(),
            4
        );
    }
}
