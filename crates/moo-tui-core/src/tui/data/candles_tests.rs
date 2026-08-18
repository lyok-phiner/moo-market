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
fn same_minute_update_replaces_and_projection_is_available() {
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
    let projection = state
        .aggregated(moo::CandleIntervalMinutes::DEFAULT)
        .unwrap();
    assert_eq!(projection.len(), 1);
    assert_eq!(projection[0].volume, 30);
}
