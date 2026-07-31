use crate::{
    api::{
        BasicQuoteStream, GetBasicQuoteResult, GetCandlesResult, GetMarketSnapshotResult,
        GetOrderBookResult, GetPlateSetResult, GetTickerResult, GetTimelineResult,
        GetWatchlistGroupsResult, GetWatchlistSecuritiesResult, KlinePeriod, MarketBreadthSnapshot,
        ModifyWatchlistRequest, ModifyWatchlistResult, MooClient, PlateSetType, Security, SubType,
        WatchlistGroup, WatchlistGroupFilter, WatchlistGroupName, WatchlistGroupTypeFilter,
        WatchlistItem, WatchlistModifyOp,
    },
    MooError,
};
use std::{future::Future, pin::Pin};
pub trait DaemonWatchlistClient: Send + Sync {
    fn connection_generation<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Option<u64>> + Send + 'a>> {
        Box::pin(async { None })
    }
    fn get_user_security_groups<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistGroup>, MooError>> + Send + 'a>>;
    fn get_user_security_groups_by_type<'a>(
        &'a self,
        group_type: WatchlistGroupTypeFilter,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistGroup>, MooError>> + Send + 'a>>;
    fn get_user_securities<'a>(
        &'a self,
        group_name: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistItem>, MooError>> + Send + 'a>>;
    fn modify_user_security<'a>(
        &'a self,
        group_name: &'a str,
        op: WatchlistModifyOp,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>>;
    fn get_watchlist_groups<'a>(
        &'a self,
        filter: WatchlistGroupFilter,
    ) -> Pin<Box<dyn Future<Output = Result<GetWatchlistGroupsResult, MooError>> + Send + 'a>> {
        Box::pin(async move {
            let legacy = match filter {
                WatchlistGroupFilter::Custom => WatchlistGroupTypeFilter::Custom,
                WatchlistGroupFilter::System => WatchlistGroupTypeFilter::System,
                WatchlistGroupFilter::All => WatchlistGroupTypeFilter::All,
            };
            Ok(GetWatchlistGroupsResult {
                groups: self.get_user_security_groups_by_type(legacy).await?,
            })
        })
    }
    fn get_watchlist_securities<'a>(
        &'a self,
        group_name: WatchlistGroupName,
    ) -> Pin<Box<dyn Future<Output = Result<GetWatchlistSecuritiesResult, MooError>> + Send + 'a>>
    {
        Box::pin(async move {
            let securities = self.get_user_securities(group_name.as_str()).await?;
            Ok(GetWatchlistSecuritiesResult {
                group_name,
                securities,
            })
        })
    }
    fn modify_watchlist<'a>(
        &'a self,
        request: ModifyWatchlistRequest,
    ) -> Pin<Box<dyn Future<Output = Result<ModifyWatchlistResult, MooError>> + Send + 'a>> {
        Box::pin(async move {
            crate::opend::watchlist::validate_modify_request(&request)?;
            let op = match request.operation {
                crate::WatchlistModifyOperation::Add => WatchlistModifyOp::Add,
                crate::WatchlistModifyOperation::Delete => WatchlistModifyOp::Remove,
                crate::WatchlistModifyOperation::MoveOut => WatchlistModifyOp::MoveOut,
            };
            self.modify_user_security(request.group_name.as_str(), op, request.symbols.clone())
                .await?;
            Ok(ModifyWatchlistResult {
                group_name: request.group_name,
                operation: request.operation,
                symbols: request.symbols,
            })
        })
    }
}
pub trait DaemonQuoteClient: DaemonWatchlistClient + Send + Sync {
    fn subscribe_push_stream(&self) -> BasicQuoteStream;
    fn get_subscription_status<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<crate::opend::SubscriptionStatus, MooError>> + Send + 'a>>
    {
        Box::pin(async { Err(MooError::UnsupportedCapability("subscription status")) })
    }
    fn subscribe<'a>(
        &'a self,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>>;
    fn unsubscribe<'a>(
        &'a self,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>>;
    fn get_basic_quote<'a>(
        &'a self,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetBasicQuoteResult>, MooError>> + Send + 'a>>;
    fn get_market_snapshot<'a>(
        &'a self,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetMarketSnapshotResult>, MooError>> + Send + 'a>>;
    fn get_plate_security<'a>(
        &'a self,
        plate: Security,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<Security>, MooError>> + Send + 'a>> {
        let _ = plate;
        Box::pin(async { Err(MooError::UnsupportedCapability("plate security")) })
    }
    fn get_plate_set<'a>(
        &'a self,
        market: crate::Market,
        plate_type: PlateSetType,
    ) -> Pin<Box<dyn Future<Output = Result<GetPlateSetResult, MooError>> + Send + 'a>> {
        let _ = (market, plate_type);
        Box::pin(async { Err(MooError::UnsupportedCapability("plate set")) })
    }
    fn get_order_book<'a>(
        &'a self,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetOrderBookResult>, MooError>> + Send + 'a>>;
    fn get_ticker<'a>(
        &'a self,
        security: Security,
        limit: i32,
    ) -> Pin<Box<dyn Future<Output = Result<GetTickerResult, MooError>> + Send + 'a>>;
    fn get_candles<'a>(
        &'a self,
        security: Security,
        period: KlinePeriod,
        limit: i32,
    ) -> Pin<Box<dyn Future<Output = Result<GetCandlesResult, MooError>> + Send + 'a>>;
    fn request_history_kline<'a>(
        &'a self,
        security: Security,
        period: KlinePeriod,
        begin_time: &'a str,
        end_time: &'a str,
        max_count: i32,
    ) -> Pin<
        Box<
            dyn Future<
                    Output = Result<
                        crate::opend::request_history_kline::GetHistoryKlineResult,
                        MooError,
                    >,
                > + Send
                + 'a,
        >,
    >;
    fn request_history_kline_all_pages<'a>(
        &'a self,
        security: Security,
        period: KlinePeriod,
        begin_time: &'a str,
        end_time: &'a str,
        max_count: i32,
    ) -> Pin<
        Box<
            dyn Future<
                    Output = Result<
                        crate::opend::request_history_kline::GetHistoryKlineResult,
                        MooError,
                    >,
                > + Send
                + 'a,
        >,
    > {
        self.request_history_kline(security, period, begin_time, end_time, max_count)
    }
    fn get_market_state<'a>(
        &'a self,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<crate::MarketState>, MooError>> + Send + 'a>>;
    fn get_rise_fall_distribution<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<MarketBreadthSnapshot, MooError>> + Send + 'a>>;
    fn get_timeline<'a>(
        &'a self,
        security: Security,
    ) -> Pin<Box<dyn Future<Output = Result<GetTimelineResult, MooError>> + Send + 'a>>;
}
impl DaemonWatchlistClient for MooClient {
    fn get_user_security_groups<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistGroup>, MooError>> + Send + 'a>> {
        Box::pin(MooClient::get_user_security_groups(self))
    }
    fn get_user_security_groups_by_type<'a>(
        &'a self,
        group_type: WatchlistGroupTypeFilter,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistGroup>, MooError>> + Send + 'a>> {
        Box::pin(MooClient::get_user_security_groups_by_type(
            self, group_type,
        ))
    }
    fn get_user_securities<'a>(
        &'a self,
        group_name: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistItem>, MooError>> + Send + 'a>> {
        Box::pin(MooClient::get_user_securities(self, group_name))
    }
    fn modify_user_security<'a>(
        &'a self,
        group_name: &'a str,
        op: WatchlistModifyOp,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        Box::pin(MooClient::modify_user_security(
            self, group_name, op, securities,
        ))
    }
    fn get_watchlist_groups<'a>(
        &'a self,
        filter: WatchlistGroupFilter,
    ) -> Pin<Box<dyn Future<Output = Result<GetWatchlistGroupsResult, MooError>> + Send + 'a>> {
        Box::pin(MooClient::get_watchlist_groups(self, filter))
    }
    fn get_watchlist_securities<'a>(
        &'a self,
        group_name: WatchlistGroupName,
    ) -> Pin<Box<dyn Future<Output = Result<GetWatchlistSecuritiesResult, MooError>> + Send + 'a>>
    {
        Box::pin(MooClient::get_watchlist_securities(self, group_name))
    }
    fn modify_watchlist<'a>(
        &'a self,
        request: ModifyWatchlistRequest,
    ) -> Pin<Box<dyn Future<Output = Result<ModifyWatchlistResult, MooError>> + Send + 'a>> {
        Box::pin(MooClient::modify_watchlist(self, request))
    }
}
impl DaemonQuoteClient for MooClient {
    fn subscribe_push_stream(&self) -> BasicQuoteStream {
        MooClient::subscribe_push_stream(self)
    }
    fn get_subscription_status<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<crate::opend::SubscriptionStatus, MooError>> + Send + 'a>>
    {
        Box::pin(MooClient::get_subscription_status(self))
    }
    fn subscribe<'a>(
        &'a self,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        Box::pin(MooClient::subscribe(self, securities, sub_types))
    }
    fn unsubscribe<'a>(
        &'a self,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        Box::pin(MooClient::unsubscribe(self, securities, sub_types))
    }
    fn get_basic_quote<'a>(
        &'a self,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetBasicQuoteResult>, MooError>> + Send + 'a>> {
        Box::pin(MooClient::get_basic_quote(self, securities))
    }
    fn get_market_snapshot<'a>(
        &'a self,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetMarketSnapshotResult>, MooError>> + Send + 'a>>
    {
        Box::pin(MooClient::get_market_snapshot(self, securities))
    }
    fn get_plate_security<'a>(
        &'a self,
        plate: Security,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<Security>, MooError>> + Send + 'a>> {
        Box::pin(MooClient::get_plate_security(self, plate))
    }
    fn get_plate_set<'a>(
        &'a self,
        market: crate::Market,
        plate_type: PlateSetType,
    ) -> Pin<Box<dyn Future<Output = Result<GetPlateSetResult, MooError>> + Send + 'a>> {
        Box::pin(MooClient::get_plate_set(self, market, plate_type))
    }
    fn get_order_book<'a>(
        &'a self,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetOrderBookResult>, MooError>> + Send + 'a>> {
        Box::pin(MooClient::get_order_book(self, securities))
    }
    fn get_ticker<'a>(
        &'a self,
        security: Security,
        limit: i32,
    ) -> Pin<Box<dyn Future<Output = Result<GetTickerResult, MooError>> + Send + 'a>> {
        Box::pin(MooClient::get_ticker(self, security, limit))
    }
    fn get_candles<'a>(
        &'a self,
        security: Security,
        period: KlinePeriod,
        limit: i32,
    ) -> Pin<Box<dyn Future<Output = Result<GetCandlesResult, MooError>> + Send + 'a>> {
        Box::pin(MooClient::get_candles(self, security, period, limit))
    }
    fn request_history_kline<'a>(
        &'a self,
        security: Security,
        period: KlinePeriod,
        begin_time: &'a str,
        end_time: &'a str,
        max_count: i32,
    ) -> Pin<
        Box<
            dyn Future<
                    Output = Result<
                        crate::opend::request_history_kline::GetHistoryKlineResult,
                        MooError,
                    >,
                > + Send
                + 'a,
        >,
    > {
        Box::pin(MooClient::request_history_kline(
            self, security, period, begin_time, end_time, max_count,
        ))
    }
    fn request_history_kline_all_pages<'a>(
        &'a self,
        security: Security,
        period: KlinePeriod,
        begin_time: &'a str,
        end_time: &'a str,
        max_count: i32,
    ) -> Pin<
        Box<
            dyn Future<
                    Output = Result<
                        crate::opend::request_history_kline::GetHistoryKlineResult,
                        MooError,
                    >,
                > + Send
                + 'a,
        >,
    > {
        Box::pin(MooClient::request_history_kline_all_pages(
            self, security, period, begin_time, end_time, max_count,
        ))
    }
    fn get_timeline<'a>(
        &'a self,
        security: Security,
    ) -> Pin<Box<dyn Future<Output = Result<GetTimelineResult, MooError>> + Send + 'a>> {
        Box::pin(MooClient::get_timeline(self, security))
    }
    fn get_market_state<'a>(
        &'a self,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<crate::MarketState>, MooError>> + Send + 'a>> {
        Box::pin(MooClient::get_market_state(self, securities))
    }
    fn get_rise_fall_distribution<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<MarketBreadthSnapshot, MooError>> + Send + 'a>> {
        Box::pin(MooClient::get_rise_fall_distribution(self))
    }
}
