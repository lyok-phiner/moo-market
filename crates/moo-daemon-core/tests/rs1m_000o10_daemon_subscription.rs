//! RS1m Phase 000O.10 — daemon subscription-policy recovery tests.
//!
//! Lock the RS1m live-path recovery: watchlist/RS-tracked candidates must
//! hold the BasicQuote lease regardless of market-session state (Closed or
//! Unknown suppress minute computation, not the required feed lease).
//!
//! Failing-first: these tests asserted SubscribeBasic for Closed/Unknown
//! before the 000O.10 policy change; the pre-change daemon returned
//! SkipAutoSubscribe for those states (reproduced in daemon_tests.rs).

use std::{future::Future, pin::Pin, sync::Arc, time::Duration};

use moo::{
    BasicQuoteStream, GetBasicQuoteResult, GetCandlesResult, GetOrderBookResult, GetTickerResult,
    GetTimelineResult, KlinePeriod, Market, MooError, Security, SubType, WatchlistGroup,
    WatchlistGroupTypeFilter, WatchlistItem, WatchlistModifyOp,
};
use moo_daemon_core::daemon::DaemonQuoteClient;
use moo_daemon_core::daemon::{DaemonService, DaemonWatchlistClient};
use tokio::sync::Mutex;

#[derive(Default)]
struct FakeQuoteClient {
    market_state_config: Mutex<Option<Vec<moo::MarketState>>>,
}

impl DaemonWatchlistClient for FakeQuoteClient {
    fn get_user_security_groups<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistGroup>, MooError>> + Send + 'a>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn get_user_security_groups_by_type<'a>(
        &'a self,
        _group_type: WatchlistGroupTypeFilter,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistGroup>, MooError>> + Send + 'a>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn get_user_securities<'a>(
        &'a self,
        _group_name: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistItem>, MooError>> + Send + 'a>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    fn modify_user_security<'a>(
        &'a self,
        _group_name: &'a str,
        _op: WatchlistModifyOp,
        _securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        Box::pin(async { Ok(()) })
    }
}

impl DaemonQuoteClient for FakeQuoteClient {
    fn subscribe_push_stream(&self) -> BasicQuoteStream {
        panic!("not used in subscription-policy tests")
    }
    fn subscribe<'a>(
        &'a self,
        _securities: Vec<Security>,
        _sub_types: Vec<SubType>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        Box::pin(async { Ok(()) })
    }
    fn unsubscribe<'a>(
        &'a self,
        _securities: Vec<Security>,
        _sub_types: Vec<SubType>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        Box::pin(async { Ok(()) })
    }
    fn get_basic_quote<'a>(
        &'a self,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetBasicQuoteResult>, MooError>> + Send + 'a>> {
        Box::pin(async move {
            Ok(securities
                .into_iter()
                .map(|security| GetBasicQuoteResult {
                    security,
                    quote: None,
                })
                .collect())
        })
    }
    fn get_market_snapshot<'a>(
        &'a self,
        securities: Vec<Security>,
    ) -> Pin<
        Box<dyn Future<Output = Result<Vec<moo::GetMarketSnapshotResult>, MooError>> + Send + 'a>,
    > {
        Box::pin(async move {
            Ok(securities
                .into_iter()
                .map(|security| moo::GetMarketSnapshotResult {
                    security,
                    quote: None,
                })
                .collect())
        })
    }
    fn get_order_book<'a>(
        &'a self,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetOrderBookResult>, MooError>> + Send + 'a>> {
        Box::pin(async move {
            Ok(securities
                .into_iter()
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
        Box::pin(async move {
            Ok(GetCandlesResult {
                security,
                period,
                candles: Vec::new(),
                update_time: None,
                freshness: None,
            })
        })
    }
    fn request_history_kline<'a>(
        &'a self,
        _security: Security,
        _period: KlinePeriod,
        _begin_time: &'a str,
        _end_time: &'a str,
        _max_count: i32,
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
        Box::pin(async { Err(MooError::UnsupportedCapability("history kline")) })
    }
    fn get_market_state<'a>(
        &'a self,
        _securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<moo::MarketState>, MooError>> + Send + 'a>> {
        let config = self
            .market_state_config
            .try_lock()
            .ok()
            .and_then(|guard| guard.clone());
        Box::pin(async move {
            if let Some(states) = config {
                Ok(states)
            } else {
                Ok(Vec::new())
            }
        })
    }
    fn get_rise_fall_distribution<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<moo::MarketBreadthSnapshot, MooError>> + Send + 'a>>
    {
        Box::pin(async { Err(MooError::UnsupportedCapability("rise fall distribution")) })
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

fn market_state(security: Security, state: moo::MarketStateKind) -> moo::MarketState {
    moo::MarketState {
        security,
        state,
        source: moo::MarketStateSource::OpenD,
        raw_state: None,
    }
}

fn service_with(fake: FakeQuoteClient) -> Arc<DaemonService> {
    Arc::new(DaemonService::with_quote_client(
        Arc::new(fake),
        std::env::temp_dir(),
        Duration::from_secs(60),
    ))
}

#[tokio::test]
async fn watchlist_basicquote_subscription_not_gated_by_closed_state() {
    let fake = FakeQuoteClient {
        market_state_config: Mutex::new(Some(vec![market_state(
            us_aapl(),
            moo::MarketStateKind::Closed,
        )])),
    };
    let service = service_with(fake);
    let r = service
        .startup_feed_acquisition(&[us_aapl()])
        .await
        .unwrap();
    assert_eq!(r.closed, 1);
    assert_eq!(
        r.subscribed, 1,
        "closed must not suppress the BasicQuote lease"
    );
    assert_eq!(r.skipped, 0);
    assert_eq!(
        r.decisions[0].action,
        moo_daemon_core::daemon::service::StartupFeedAction::SubscribeBasic
    );
}

#[tokio::test]
async fn watchlist_basicquote_subscription_not_gated_by_unknown_state() {
    let fake = FakeQuoteClient {
        // Unavailable maps to MarketSessionState::Unknown.
        market_state_config: Mutex::new(Some(vec![market_state(
            us_aapl(),
            moo::MarketStateKind::Unavailable,
        )])),
    };
    let service = service_with(fake);
    let r = service
        .startup_feed_acquisition(&[us_aapl()])
        .await
        .unwrap();
    assert_eq!(r.unknown, 1);
    assert_eq!(
        r.subscribed, 1,
        "unknown must not suppress the BasicQuote lease"
    );
    assert_eq!(r.skipped, 0);
    assert_eq!(
        r.decisions[0].action,
        moo_daemon_core::daemon::service::StartupFeedAction::SubscribeBasic
    );
}
