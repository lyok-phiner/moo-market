//! RS1m Phase 000P.2 — Historical Hydration Production Failure Diagnosis.
//!
//! Reproduces and locks the fixes for why the 000P.1 historical hydration did
//! not produce a visible curve in the actual TUI:
//!
//! 1. The daemon candles cache is date-blind: a cached K_1M result from a
//!    previous session is served to the TUI, whose cross-session filter then
//!    rejects every candle → zero bars → empty RS curve. Fix: candles_view
//!    re-fetches when the cached result's candle date no longer matches the
//!    requested date.
//! 2. K_1M timestamps may omit seconds; the strict parser rejected all
//!    candles. Fix: accept minute-precision timestamps.
//!
//! Failing-first: `stale_cached_candles_trigger_refetch` asserted the daemon
//! re-fetches on a date mismatch (pre-change: served the stale cache → no
//! refetch → the assertion failed).

use std::{
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex as StdMutex},
    time::Duration,
};

use moo::{
    BasicQuoteStream, CandleView, GetBasicQuoteResult, GetCandlesResult, GetMarketSnapshotResult,
    GetOrderBookResult, GetTickerResult, GetTimelineResult, KlinePeriod, Market, MooError,
    Security, SubType, WatchlistGroup, WatchlistGroupTypeFilter, WatchlistItem, WatchlistModifyOp,
};
use moo_daemon_core::daemon::DaemonQuoteClient;

use moo_daemon_core::daemon::{service::DaemonService, DaemonWatchlistClient};

#[derive(Default)]
struct FakeQuoteClient {
    history_kline_calls: StdMutex<Vec<(Security, KlinePeriod, String, String)>>,
    history_kline_candles: StdMutex<Vec<CandleView>>,
    market_states: StdMutex<Vec<moo::MarketState>>,
}

impl DaemonWatchlistClient for FakeQuoteClient {
    fn get_user_security_groups<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistGroup>, MooError>> + Send + 'a>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn get_user_security_groups_by_type<'a>(
        &'a self,
        _t: WatchlistGroupTypeFilter,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistGroup>, MooError>> + Send + 'a>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn get_user_securities<'a>(
        &'a self,
        _g: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistItem>, MooError>> + Send + 'a>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn modify_user_security<'a>(
        &'a self,
        _g: &'a str,
        _o: WatchlistModifyOp,
        _s: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        Box::pin(async { Ok(()) })
    }
}

impl DaemonQuoteClient for FakeQuoteClient {
    fn subscribe_push_stream(&self) -> BasicQuoteStream {
        panic!("not used")
    }
    fn subscribe<'a>(
        &'a self,
        _s: Vec<Security>,
        _t: Vec<SubType>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        Box::pin(async { Ok(()) })
    }
    fn unsubscribe<'a>(
        &'a self,
        _s: Vec<Security>,
        _t: Vec<SubType>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        Box::pin(async { Ok(()) })
    }
    fn get_basic_quote<'a>(
        &'a self,
        s: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetBasicQuoteResult>, MooError>> + Send + 'a>> {
        Box::pin(async move {
            Ok(s.into_iter()
                .map(|security| GetBasicQuoteResult {
                    security,
                    quote: None,
                })
                .collect())
        })
    }
    fn get_market_snapshot<'a>(
        &'a self,
        s: Vec<Security>,
    ) -> Pin<
        Box<dyn Future<Output = Result<Vec<moo::GetMarketSnapshotResult>, MooError>> + Send + 'a>,
    > {
        Box::pin(async move {
            Ok(s.into_iter()
                .map(|security| GetMarketSnapshotResult {
                    security,
                    quote: None,
                })
                .collect())
        })
    }
    fn get_order_book<'a>(
        &'a self,
        s: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetOrderBookResult>, MooError>> + Send + 'a>> {
        Box::pin(async move {
            Ok(s.into_iter()
                .map(|security| GetOrderBookResult {
                    security,
                    snapshot: None,
                })
                .collect())
        })
    }
    fn get_ticker<'a>(
        &'a self,
        security: Security,
        _limit: i32,
    ) -> Pin<Box<dyn Future<Output = Result<GetTickerResult, MooError>> + Send + 'a>> {
        Box::pin(async move {
            Ok(GetTickerResult {
                security,
                items: Vec::new(),
                update_time: None,
                freshness: None,
            })
        })
    }
    fn get_candles<'a>(
        &'a self,
        security: Security,
        period: KlinePeriod,
        _limit: i32,
    ) -> Pin<Box<dyn Future<Output = Result<GetCandlesResult, MooError>> + Send + 'a>> {
        let candles = self.history_kline_candles.lock().unwrap().clone();
        Box::pin(async move {
            Ok(GetCandlesResult {
                security,
                period,
                candles,
                update_time: None,
                freshness: None,
            })
        })
    }
    fn request_history_kline<'a>(
        &'a self,
        security: Security,
        period: KlinePeriod,
        _begin: &'a str,
        _end: &'a str,
        _max: i32,
    ) -> Pin<
        Box<
            dyn Future<
                    Output = Result<
                        moo::opend::request_history_kline::GetHistoryKlineResult,
                        MooError,
                    >,
                > + Send
                + 'a,
        >,
    > {
        self.history_kline_calls.lock().unwrap().push((
            security.clone(),
            period,
            _begin.to_string(),
            _end.to_string(),
        ));
        let candles = self.history_kline_candles.lock().unwrap().clone();
        Box::pin(async move {
            Ok(moo::opend::request_history_kline::GetHistoryKlineResult {
                security,
                period,
                candles,
                next_req_key: None,
                freshness: None,
            })
        })
    }
    fn get_market_state<'a>(
        &'a self,
        _s: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<moo::MarketState>, MooError>> + Send + 'a>> {
        let states = self.market_states.lock().unwrap().clone();
        Box::pin(async move { Ok(states) })
    }
    fn get_rise_fall_distribution<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<moo::MarketBreadthSnapshot, MooError>> + Send + 'a>>
    {
        Box::pin(async { Err(MooError::UnsupportedCapability("rfd")) })
    }
    fn get_timeline<'a>(
        &'a self,
        security: Security,
    ) -> Pin<Box<dyn Future<Output = Result<GetTimelineResult, MooError>> + Send + 'a>> {
        Box::pin(async move {
            Ok(GetTimelineResult {
                security,
                points: Vec::new(),
                update_time: None,
                freshness: None,
                session: None,
            })
        })
    }
}

fn us_aapl() -> Security {
    Security::new(Market::Us, "AAPL")
}

fn candle(time: &str) -> CandleView {
    CandleView {
        is_blank: false,
        time: time.into(),
        open: "100.000000".into(),
        high: "101.000000".into(),
        low: "99.000000".into(),
        close: "100.500000".into(),
        volume: 100,
        turnover: None,
    }
}

#[tokio::test]
async fn stale_cached_candles_trigger_refetch() {
    let fake = Arc::new(FakeQuoteClient::default());
    let service = Arc::new(DaemonService::with_quote_client(
        fake.clone(),
        std::env::temp_dir(),
        Duration::from_secs(60),
    ));

    // Pre-populate the cache with a PREVIOUS-session candle (date != today).
    let stale = GetCandlesResult {
        security: us_aapl(),
        period: KlinePeriod::Min1,
        candles: vec![candle("2020-01-02 10:00:00")],
        update_time: None,
        freshness: None,
    };
    service.update_candles_snapshot(stale).await;
    assert_eq!(fake.history_kline_calls.lock().unwrap().len(), 0);

    // The refetch returns current-session candles.
    let today = format!(
        "{} 10:00:00",
        moo_daemon_core::daemon::runtime_policy::today_date_string()
    );
    *fake.history_kline_candles.lock().unwrap() = vec![candle(&today)];

    // A GetCandlesView for Min1 must NOT serve the stale cache: it must
    // re-fetch the current session's K_1M data.
    let view = service
        .candles_view(us_aapl(), KlinePeriod::Min1, 390)
        .await;
    assert_eq!(
        fake.history_kline_calls.lock().unwrap().len(),
        1,
        "stale cached candles must trigger a fresh RequestHistoryKL"
    );
    assert_eq!(
        view.items.len(),
        1,
        "refetched current-session candles are served"
    );
}

#[tokio::test]
async fn fresh_cached_candles_are_not_refetched() {
    let fake = Arc::new(FakeQuoteClient::default());
    let service = Arc::new(DaemonService::with_quote_client(
        fake.clone(),
        std::env::temp_dir(),
        Duration::from_secs(60),
    ));
    let today = format!(
        "{} 10:00:00",
        moo_daemon_core::daemon::runtime_policy::today_date_string()
    );
    let fresh = GetCandlesResult {
        security: us_aapl(),
        period: KlinePeriod::Min1,
        candles: vec![candle(&today)],
        update_time: None,
        freshness: None,
    };
    service.update_candles_snapshot(fresh).await;
    let view = service
        .candles_view(us_aapl(), KlinePeriod::Min1, 390)
        .await;
    assert_eq!(
        fake.history_kline_calls.lock().unwrap().len(),
        0,
        "fresh cache hit"
    );
    assert_eq!(view.items.len(), 1);
}

/// 000P.4 regression: the daemon must request 1-minute candles for the last
/// US trading day's session range (09:30–16:00), not a 365-day lookback
/// (which returned year-old candles and left the RS curve empty). Failing
/// first: pre-change the request used the 365-day range.
#[tokio::test]
async fn min1_history_request_uses_last_trading_day_session_range() {
    let fake = Arc::new(FakeQuoteClient {
        history_kline_candles: StdMutex::new(vec![candle(&format!(
            "{} 10:00:00",
            moo_daemon_core::daemon::runtime_policy::today_date_string()
        ))]),
        ..Default::default()
    });
    let service = Arc::new(DaemonService::with_quote_client(
        fake.clone(),
        std::env::temp_dir(),
        Duration::from_secs(60),
    ));
    let view = service
        .candles_view(us_aapl(), KlinePeriod::Min1, 390)
        .await;
    assert_eq!(view.items.len(), 1, "current-session candles served");

    let calls = fake.history_kline_calls.lock().unwrap().clone();
    assert_eq!(calls.len(), 1);
    let (_, period, begin, end) = &calls[0];
    assert_eq!(*period, KlinePeriod::Min1);
    // The requested range must be a single session day 09:30–16:00 ET (the
    // price chart's proven timeline-baseline range), NOT a 365-day lookback.
    assert!(
        begin.ends_with("09:30:00") && end.ends_with("16:00:00"),
        "Min1 request must target one trading day's session: {begin}..{end}"
    );
    // The begin date must be recent (last trading day), not a year back.
    let begin_date = &begin[..10];
    let today = moo_daemon_core::daemon::runtime_policy::today_date_string();
    let days_apart = (begin_date.as_bytes()[..10] != today.as_bytes()[..10]) as u32;
    assert!(
        days_apart <= 3,
        "begin {begin_date} must be within the last few days of {today}"
    );
}

/// 000P.5 regression: the Min1 history fetch must start its candidate scan on
/// a trading weekday — a Saturday/Sunday request is a guaranteed-empty RPC
/// that only consumes the 60/30s K_1M budget. Failing first: the scan began
/// at "today" (2026-08-02, a Sunday) → the first request was a weekend.
#[tokio::test]
async fn min1_history_request_starts_on_a_weekday() {
    let fake = Arc::new(FakeQuoteClient {
        history_kline_candles: StdMutex::new(vec![candle(&format!(
            "{} 10:00:00",
            moo_daemon_core::daemon::runtime_policy::today_date_string()
        ))]),
        ..Default::default()
    });
    let service = Arc::new(DaemonService::with_quote_client(
        fake.clone(),
        std::env::temp_dir(),
        Duration::from_secs(60),
    ));
    let view = service
        .candles_view(us_aapl(), KlinePeriod::Min1, 390)
        .await;
    assert_eq!(view.items.len(), 1, "first non-empty candidate is served");

    let calls = fake.history_kline_calls.lock().unwrap().clone();
    assert_eq!(
        calls.len(),
        1,
        "weekday-first scanning hits on the first request"
    );
    let (_, _, begin, _) = &calls[0];
    let begin_date = &begin[..10];
    let weekday = chrono::NaiveDate::parse_from_str(begin_date, "%Y-%m-%d")
        .expect("date")
        .format("%w")
        .to_string()
        .parse::<u32>()
        .expect("weekday");
    let weekday = if weekday == 0 { 6 } else { weekday - 1 }; // Sunday -> 6
    assert!(
        weekday < 5,
        "Min1 candidate scan must start on a trading weekday, got {begin_date}"
    );
    let today = chrono::NaiveDate::parse_from_str(
        &moo_daemon_core::daemon::runtime_policy::today_date_string(),
        "%Y-%m-%d",
    )
    .expect("today");
    let begin_parsed = chrono::NaiveDate::parse_from_str(begin_date, "%Y-%m-%d").expect("begin");
    assert!(
        begin_parsed <= today && begin_parsed + chrono::Duration::days(7) >= today,
        "first candidate {begin_date} must be the last trading day (within a week of {today})"
    );
}
