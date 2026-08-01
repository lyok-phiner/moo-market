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
    daemon::{service::DaemonService, DaemonWatchlistClient},
    BasicQuoteStream, CandleView, DaemonQuoteClient, GetBasicQuoteResult, GetCandlesResult,
    GetMarketSnapshotResult, GetOrderBookResult, GetTickerResult, GetTimelineResult, KlinePeriod,
    Market, MooError, Security, SubType, WatchlistGroup, WatchlistGroupTypeFilter, WatchlistItem,
    WatchlistModifyOp,
};

#[derive(Default)]
struct FakeQuoteClient {
    history_kline_calls: StdMutex<Vec<(Security, KlinePeriod)>>,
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
        self.history_kline_calls
            .lock()
            .unwrap()
            .push((security.clone(), period));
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
        moo::daemon::runtime_policy::today_date_string()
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
        moo::daemon::runtime_policy::today_date_string()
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
