use std::{future::Future, pin::Pin};

use crate::{
    api::{
        BasicQuoteStream, GetBasicQuoteResult, GetCandlesResult, GetMarketSnapshotResult,
        GetOrderBookResult, GetPlateSetResult, GetTickerResult, GetTimelineResult, KlinePeriod,
        MarketBreadthSnapshot, PeriodRankResult, PlateSetType, Security, SubType, WatchlistGroup,
        WatchlistGroupTypeFilter, WatchlistItem, WatchlistModifyOp,
    },
    daemon::{DaemonQuoteClient, DaemonWatchlistClient, SupervisedOpendClient},
    MooError,
};

impl DaemonWatchlistClient for SupervisedOpendClient {
    fn connection_generation<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Option<u64>> + Send + 'a>> {
        Box::pin(async move { self.generation().await })
    }

    fn get_user_security_groups<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistGroup>, MooError>> + Send + 'a>> {
        Box::pin(async move { self.current().await?.get_user_security_groups().await })
    }

    fn get_user_security_groups_by_type<'a>(
        &'a self,
        group_type: WatchlistGroupTypeFilter,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistGroup>, MooError>> + Send + 'a>> {
        Box::pin(async move {
            self.current()
                .await?
                .get_user_security_groups_by_type(group_type)
                .await
        })
    }

    fn get_user_securities<'a>(
        &'a self,
        group_name: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistItem>, MooError>> + Send + 'a>> {
        Box::pin(async move { self.current().await?.get_user_securities(group_name).await })
    }

    fn modify_user_security<'a>(
        &'a self,
        group_name: &'a str,
        op: WatchlistModifyOp,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        Box::pin(async move {
            self.current()
                .await?
                .modify_user_security(group_name, op, securities)
                .await
        })
    }
}

impl DaemonQuoteClient for SupervisedOpendClient {
    fn subscribe_push_stream(&self) -> BasicQuoteStream {
        SupervisedOpendClient::subscribe_push_stream(self)
    }

    fn get_subscription_status<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<crate::opend::SubscriptionStatus, MooError>> + Send + 'a>>
    {
        Box::pin(async move { self.current().await?.get_subscription_status().await })
    }

    fn subscribe<'a>(
        &'a self,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        Box::pin(async move { self.current().await?.subscribe(securities, sub_types).await })
    }
    fn unsubscribe<'a>(
        &'a self,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        Box::pin(async move {
            self.current()
                .await?
                .unsubscribe(securities, sub_types)
                .await
        })
    }
    fn get_basic_quote<'a>(
        &'a self,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetBasicQuoteResult>, MooError>> + Send + 'a>> {
        Box::pin(async move { self.current().await?.get_basic_quote(securities).await })
    }
    fn get_market_snapshot<'a>(
        &'a self,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetMarketSnapshotResult>, MooError>> + Send + 'a>>
    {
        Box::pin(async move { self.current().await?.get_market_snapshot(securities).await })
    }
    fn get_plate_security<'a>(
        &'a self,
        plate: crate::Security,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<crate::Security>, crate::MooError>> + Send + 'a>>
    {
        let plate2 = plate.clone();
        Box::pin(async move { self.current().await?.get_plate_security(plate2).await })
    }

    fn get_plate_set<'a>(
        &'a self,
        market: crate::Market,
        plate_type: PlateSetType,
    ) -> Pin<Box<dyn Future<Output = Result<GetPlateSetResult, MooError>> + Send + 'a>> {
        Box::pin(async move {
            self.current()
                .await?
                .get_plate_set(market, plate_type)
                .await
        })
    }
    fn get_order_book<'a>(
        &'a self,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetOrderBookResult>, MooError>> + Send + 'a>> {
        Box::pin(async move { self.current().await?.get_order_book(securities).await })
    }
    fn get_ticker<'a>(
        &'a self,
        security: Security,
        limit: i32,
    ) -> Pin<Box<dyn Future<Output = Result<GetTickerResult, MooError>> + Send + 'a>> {
        Box::pin(async move { self.current().await?.get_ticker(security, limit).await })
    }
    fn get_candles<'a>(
        &'a self,
        security: Security,
        period: KlinePeriod,
        limit: i32,
    ) -> Pin<Box<dyn Future<Output = Result<GetCandlesResult, MooError>> + Send + 'a>> {
        Box::pin(async move {
            self.current()
                .await?
                .get_candles(security, period, limit)
                .await
        })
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
        Box::pin(async move {
            self.current()
                .await?
                .request_history_kline(security, period, begin_time, end_time, max_count)
                .await
        })
    }
    fn get_market_state<'a>(
        &'a self,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<crate::MarketState>, MooError>> + Send + 'a>> {
        Box::pin(async move { self.current().await?.get_market_state(securities).await })
    }
    fn get_us_five_minute_gainers<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<PeriodRankResult, MooError>> + Send + 'a>> {
        Box::pin(async move { self.current().await?.get_us_five_minute_gainers().await })
    }
    fn get_rise_fall_distribution<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<MarketBreadthSnapshot, MooError>> + Send + 'a>> {
        Box::pin(async move { self.current().await?.get_rise_fall_distribution().await })
    }
    fn get_timeline<'a>(
        &'a self,
        security: Security,
    ) -> Pin<Box<dyn Future<Output = Result<GetTimelineResult, MooError>> + Send + 'a>> {
        Box::pin(async move { self.current().await?.get_timeline(security).await })
    }
}
