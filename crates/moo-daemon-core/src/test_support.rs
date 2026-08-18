//! Feature-gated narrow support for root live-timeline integration tests.
use crate::daemon::{DaemonQuoteClient, DaemonWatchlistClient};
use moo::{
    BasicQuoteStream, GetBasicQuoteResult, GetCandlesResult, GetMarketSnapshotResult,
    GetOrderBookResult, GetPlateSetResult, GetTickerResult, GetTimelineResult, KlinePeriod,
    MarketBreadthSnapshot, MarketState, MooError, PlateSetType, SubType, WatchlistGroup,
    WatchlistGroupTypeFilter, WatchlistItem, WatchlistModifyOp,
};
use std::{future::Future, pin::Pin, sync::Arc, time::Duration};

pub use crate::daemon::service::ProductionDaemonTimelineHarness;
pub use crate::daemon::service::ProductionDaemonTimelineHarness as DaemonLiveTimelineHarness;

#[derive(Default)]
struct NoopQuoteClient;
impl DaemonWatchlistClient for NoopQuoteClient {
    fn get_user_security_groups<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistGroup>, MooError>> + Send + 'a>> {
        Box::pin(async { Ok(vec![]) })
    }
    fn get_user_security_groups_by_type<'a>(
        &'a self,
        _: WatchlistGroupTypeFilter,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistGroup>, MooError>> + Send + 'a>> {
        Box::pin(async { Ok(vec![]) })
    }
    fn get_user_securities<'a>(
        &'a self,
        _: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistItem>, MooError>> + Send + 'a>> {
        Box::pin(async { Ok(vec![]) })
    }
    fn modify_user_security<'a>(
        &'a self,
        _: &'a str,
        _: WatchlistModifyOp,
        _: Vec<moo::Security>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        Box::pin(async { Ok(()) })
    }
}
impl DaemonQuoteClient for NoopQuoteClient {
    fn subscribe_push_stream(&self) -> BasicQuoteStream {
        panic!("unused in timeline harness")
    }
    fn subscribe<'a>(
        &'a self,
        _: Vec<moo::Security>,
        _: Vec<SubType>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        Box::pin(async { Ok(()) })
    }
    fn unsubscribe<'a>(
        &'a self,
        _: Vec<moo::Security>,
        _: Vec<SubType>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        Box::pin(async { Ok(()) })
    }
    fn get_basic_quote<'a>(
        &'a self,
        _: Vec<moo::Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetBasicQuoteResult>, MooError>> + Send + 'a>> {
        Box::pin(async { Ok(vec![]) })
    }
    fn get_market_snapshot<'a>(
        &'a self,
        _: Vec<moo::Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetMarketSnapshotResult>, MooError>> + Send + 'a>>
    {
        Box::pin(async { Ok(vec![]) })
    }
    fn get_plate_security<'a>(
        &'a self,
        _: moo::Security,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<moo::Security>, MooError>> + Send + 'a>> {
        Box::pin(async { Ok(vec![]) })
    }
    fn get_plate_set<'a>(
        &'a self,
        _: moo::Market,
        _: PlateSetType,
    ) -> Pin<Box<dyn Future<Output = Result<GetPlateSetResult, MooError>> + Send + 'a>> {
        Box::pin(async { Err(MooError::UnsupportedCapability("plate set")) })
    }
    fn get_order_book<'a>(
        &'a self,
        _: Vec<moo::Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetOrderBookResult>, MooError>> + Send + 'a>> {
        Box::pin(async { Ok(vec![]) })
    }
    fn get_ticker<'a>(
        &'a self,
        s: moo::Security,
        _: i32,
    ) -> Pin<Box<dyn Future<Output = Result<GetTickerResult, MooError>> + Send + 'a>> {
        Box::pin(async move {
            Ok(GetTickerResult {
                security: s,
                items: vec![],
                update_time: None,
                freshness: None,
            })
        })
    }
    fn get_candles<'a>(
        &'a self,
        s: moo::Security,
        p: KlinePeriod,
        _: i32,
    ) -> Pin<Box<dyn Future<Output = Result<GetCandlesResult, MooError>> + Send + 'a>> {
        Box::pin(async move {
            Ok(GetCandlesResult {
                security: s,
                period: p,
                candles: vec![],
                update_time: None,
                freshness: None,
            })
        })
    }
    fn request_history_kline<'a>(
        &'a self,
        s: moo::Security,
        p: KlinePeriod,
        _: &'a str,
        _: &'a str,
        _: i32,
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
        Box::pin(async move {
            Ok(moo::opend::request_history_kline::GetHistoryKlineResult {
                security: s,
                period: p,
                candles: vec![],
                freshness: None,
                next_req_key: None,
            })
        })
    }
    fn get_market_state<'a>(
        &'a self,
        _: Vec<moo::Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<MarketState>, MooError>> + Send + 'a>> {
        Box::pin(async { Ok(vec![]) })
    }
    fn get_rise_fall_distribution<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<MarketBreadthSnapshot, MooError>> + Send + 'a>> {
        Box::pin(async { Err(MooError::OpendNotReady("unused".into())) })
    }
    fn get_timeline<'a>(
        &'a self,
        s: moo::Security,
    ) -> Pin<Box<dyn Future<Output = Result<GetTimelineResult, MooError>> + Send + 'a>> {
        Box::pin(async move {
            Ok(GetTimelineResult {
                security: s,
                points: vec![],
                update_time: None,
                freshness: None,
                session: None,
            })
        })
    }
}

impl ProductionDaemonTimelineHarness {
    pub fn new(_: moo::Security, _: impl Into<String>) -> Self {
        let service = crate::daemon::service::DaemonService::with_quote_client(
            Arc::new(NoopQuoteClient),
            std::env::temp_dir(),
            Duration::from_secs(60),
        );
        service.into_integration_timeline_harness()
    }
}

pub fn us_symbol(code: &str) -> moo::Security {
    moo::Security::new(moo::Market::Us, code)
}
