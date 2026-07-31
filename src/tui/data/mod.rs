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
    use crate::{Market, Security, TimelineDatasetKey, TimelineInterval, TimelineSessionScope};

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
