use moo::{
    ipc::{KlineCandleView, KlineHistoryResult, KlineHistoryStatus},
    tui::relative_strength::{
        kline_view_to_minute_candle, KlineConversionError, RelativeStrengthFeatureState,
        RelativeStrengthLoadState,
    },
    KlinePeriod, Market, Security,
};

fn view(security: Security, time: &str, close: f64) -> KlineCandleView {
    KlineCandleView {
        security,
        period: KlinePeriod::Min1,
        time_key: time.into(),
        open: 100.0,
        high: 101.0,
        low: 99.0,
        close,
        volume: Some(1),
        turnover: None,
        is_blank: false,
        update_time: None,
    }
}

#[test]
fn exact_rth_conversion_boundaries() {
    assert_eq!(
        kline_view_to_minute_candle(&view(
            Security::new(Market::Us, "QQQ"),
            "2026-07-11 09:30:00",
            100.0
        ))
        .unwrap()
        .unwrap()
        .minute_index,
        0
    );
    assert_eq!(
        kline_view_to_minute_candle(&view(
            Security::new(Market::Us, "QQQ"),
            "2026-07-11 15:59:00",
            100.0
        ))
        .unwrap()
        .unwrap()
        .minute_index,
        388
    );
    assert_eq!(
        kline_view_to_minute_candle(&view(
            Security::new(Market::Us, "QQQ"),
            "2026-07-11 16:00:00",
            100.0
        ))
        .unwrap()
        .unwrap()
        .minute_index,
        389
    );
    assert!(kline_view_to_minute_candle(&view(
        Security::new(Market::Us, "QQQ"),
        "2026-07-11 09:29:00",
        100.0
    ))
    .unwrap()
    .is_none());
    assert_eq!(
        kline_view_to_minute_candle(&view(
            Security::new(Market::Us, "QQQ"),
            "2026-07-11 09:31:00",
            100.0
        ))
        .unwrap()
        .unwrap()
        .minute_index,
        0
    );
}

#[test]
fn malformed_non_min1_and_nonfinite_are_errors() {
    let mut candle = view(Security::new(Market::Us, "QQQ"), "bad", 100.0);
    assert_eq!(
        kline_view_to_minute_candle(&candle),
        Err(KlineConversionError::MalformedTimeKey)
    );
    candle.time_key = "2026-07-11 09:30:00".into();
    candle.period = KlinePeriod::Min5;
    assert_eq!(
        kline_view_to_minute_candle(&candle),
        Err(KlineConversionError::UnsupportedPeriod)
    );
    candle.period = KlinePeriod::Min1;
    candle.close = f64::NAN;
    assert_eq!(
        kline_view_to_minute_candle(&candle),
        Err(KlineConversionError::InvalidOhlc)
    );
}

#[test]
fn benchmark_and_watchlist_are_deduplicated_by_full_security() {
    let mut state = RelativeStrengthFeatureState::default();
    let requested = state.request_universe(vec![
        Security::new(Market::Us, "QQQ"),
        Security::new(Market::Hk, "QQQ"),
        Security::new(Market::Us, "AAPL"),
    ]);
    assert_eq!(requested.len(), 3);
    assert_eq!(requested[0], Security::new(Market::Us, "QQQ"));
}

#[test]
fn successful_history_and_live_replacement_populate_engine() {
    let qqq = Security::new(Market::Us, "QQQ");
    let aapl = Security::new(Market::Us, "AAPL");
    let mut state = RelativeStrengthFeatureState::default();
    state.request_universe(vec![aapl.clone()]);
    state.ingest_results(vec![
        KlineHistoryResult {
            security: qqq.clone(),
            period: KlinePeriod::Min1,
            status: KlineHistoryStatus::Ready,
            candles: vec![view(qqq.clone(), "2026-07-11 09:30:00", 100.0)],
            message: None,
        },
        KlineHistoryResult {
            security: aapl.clone(),
            period: KlinePeriod::Min1,
            status: KlineHistoryStatus::Ready,
            candles: vec![view(aapl.clone(), "2026-07-11 09:30:00", 101.0)],
            message: None,
        },
    ]);
    assert_eq!(state.load_state, RelativeStrengthLoadState::Ready);
    assert!(state.engine.latest_value(&aapl).is_some());
    assert!(state.ingest_update(&view(aapl.clone(), "2026-07-11 09:30:00", 102.0)));
    assert!(state.engine.latest_value(&aapl).is_some());
}

#[test]
fn event_before_snapshot_preserves_live_same_minute_override() {
    let qqq = Security::new(Market::Us, "QQQ");
    let aapl = Security::new(Market::Us, "AAPL");
    let mut state = RelativeStrengthFeatureState::default();
    state.request_universe(vec![aapl.clone()]);
    state.ingest_update(&view(aapl.clone(), "2026-07-11 09:30:00", 105.0));
    state.ingest_results(vec![
        KlineHistoryResult {
            security: qqq.clone(),
            period: KlinePeriod::Min1,
            status: KlineHistoryStatus::Ready,
            candles: vec![view(qqq, "2026-07-11 09:30:00", 100.0)],
            message: None,
        },
        KlineHistoryResult {
            security: aapl.clone(),
            period: KlinePeriod::Min1,
            status: KlineHistoryStatus::Ready,
            candles: vec![view(aapl.clone(), "2026-07-11 09:30:00", 101.0)],
            message: None,
        },
    ]);
    assert!(state.engine.latest_value(&aapl).unwrap() > 0.0);
}
