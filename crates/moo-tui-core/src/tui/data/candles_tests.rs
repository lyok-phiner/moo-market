use super::candles::{CandleClientState, CandleClientStatus};
use moo::{CandleDataStatus, CanonicalCandle, CanonicalCandleSnapshot, Market, Security};
use moo_domain::{MarketDate, MinuteIndex, SessionId, Symbol};

fn snapshot(generation: u64, revision: u64, close: f64) -> CanonicalCandleSnapshot {
    let session = SessionId::new(MarketDate::new(2024, 1, 2));
    CanonicalCandleSnapshot {
        symbol: Security::new(Market::Us, "AAPL"),
        session: "2024-01-02".into(),
        generation,
        revision,
        status: CandleDataStatus::Ready,
        candles: vec![CanonicalCandle::try_new(
            Symbol::parse_qualified("US.AAPL").unwrap(),
            session,
            MinuteIndex::try_new(0).unwrap(),
            close - 1.0,
            close + 1.0,
            close - 2.0,
            close,
            10,
            Some(20.0),
        )
        .unwrap()],
        blank_minutes: Vec::new(),
    }
}

#[test]
fn snapshot_replaces_and_stale_generation_is_rejected() {
    let mut state = CandleClientState::from_snapshot(snapshot(2, 1, 100.0));
    assert!(state.replace_snapshot(snapshot(2, 2, 101.0)));
    assert_eq!(state.candles.get(&0).unwrap().close, 101.0);
    assert!(!state.replace_snapshot(snapshot(1, 3, 99.0)));
    assert_eq!(state.status, CandleClientStatus::Ready);
}

#[test]
fn newer_session_replaces_prior_full_session() {
    let mut state = CandleClientState::from_snapshot(snapshot(1, 10, 100.0));
    let mut today = snapshot(1, 11, 101.0);
    today.session = "2024-01-03".into();
    today.candles.truncate(1);
    assert!(state.replace_snapshot(today));
    assert_eq!(state.session, "2024-01-03");
    assert_eq!(state.candles.len(), 1);
}

#[test]
fn same_minute_update_replaces_and_native_projection_is_available() {
    let mut state = CandleClientState::from_snapshot(snapshot(1, 1, 100.0));
    let mut update = snapshot(1, 2, 105.0);
    update.candles.push(
        CanonicalCandle::try_new(
            Symbol::parse_qualified("US.AAPL").unwrap(),
            SessionId::new(MarketDate::new(2024, 1, 2)),
            MinuteIndex::try_new(1).unwrap(),
            105.0,
            106.0,
            104.0,
            105.5,
            20,
            Some(30.0),
        )
        .unwrap(),
    );
    assert!(state.upsert_snapshot(update));
    assert_eq!(state.candles.len(), 2);
    let projection = state.native_candles();
    assert_eq!(projection.len(), 2);
    assert_eq!(projection[1].volume, 20);
}

// P203 — the store must retain the newest bar: a snapshot with bars up to the
// latest minute yields a `native_candles()` whose last entry is that bar (no
// drop of the final bar at the store boundary).
#[test]
fn latest_bar_is_retained_through_native_candles() {
    let session = SessionId::new(MarketDate::new(2024, 1, 2));
    let symbol = Symbol::parse_qualified("US.AAPL").unwrap();
    let candles = vec![0u16, 3, 6]
        .into_iter()
        .map(|minute| {
            CanonicalCandle::try_new(
                symbol.clone(),
                session,
                MinuteIndex::try_new(minute).unwrap(),
                100.0,
                110.0,
                90.0,
                100.0 + f64::from(minute),
                10,
                Some(20.0),
            )
            .unwrap()
        })
        .collect();
    let snap = CanonicalCandleSnapshot {
        symbol: Security::new(Market::Us, "AAPL"),
        session: "2024-01-02".into(),
        generation: 1,
        revision: 1,
        status: CandleDataStatus::Ready,
        candles,
        blank_minutes: Vec::new(),
    };
    let state = CandleClientState::from_snapshot(snap);
    let projection = state.native_candles();
    assert_eq!(projection.len(), 3, "all bars retained");
    assert_eq!(
        projection.last().unwrap().minute.value(),
        6,
        "the newest bar is present as the final candle"
    );
    assert_eq!(projection.last().unwrap().close, 106.0);
}
