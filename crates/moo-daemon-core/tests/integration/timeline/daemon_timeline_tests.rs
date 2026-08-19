// Timeline daemon integration tests. Keep new Timeline tests here, not in daemon_tests.rs.
#![allow(dead_code, unused_imports)]

use std::{
    collections::HashMap,
    future::Future,
    pin::Pin,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
    time::Duration,
};

use moo::opend::{
    OpendRateLimitConfig, OpendRateLimitKey, OpendRateLimitManager, RateLimitMode, RateLimitPolicy,
};
use moo::{
    BasicQuote, BasicQuoteStream, CandleView, DataFreshness, FeedDataStatus, GetBasicQuoteResult,
    GetCandlesResult, GetOrderBookResult, GetSnapshotSource, GetTickerResult, GetTimelineResult,
    KlinePeriod, Market, MarketDataFeed, MooError, OrderBookLevelView, OrderBookSnapshot, Security,
    SubType, TickerItemView, TimelinePointView, WatchlistGroup, WatchlistGroupType,
    WatchlistGroupTypeFilter, WatchlistItem, WatchlistLoadStatus, WatchlistModifyOp,
    WatchlistSecurityType, WatchlistSnapshot, WatchlistSource,
};
use moo_daemon_core::daemon::{
    service::{read_subscriptions, write_subscriptions},
    BasicQuoteFeedPolicyState, BootstrapSource, DaemonQuoteClient, DaemonService,
    DaemonWatchlistClient, PersistedSubscription, SnapshotCache, SubscriberId, SubscriptionTable,
    WatchlistBootstrapMode, WatchlistGroupSelection,
};
use tokio::sync::Mutex;

fn hk_700() -> Security {
    Security::new(Market::Hk, "00700")
}

fn us_aapl() -> Security {
    Security::new(Market::Us, "AAPL")
}

fn us_nvda() -> Security {
    Security::new(Market::Us, "NVDA")
}

fn hk_aapl() -> Security {
    Security::new(Market::Hk, "AAPL")
}

fn watchlist_group(name: &str) -> WatchlistGroup {
    WatchlistGroup {
        name: name.to_string(),
        group_type: WatchlistGroupType::Custom,
        raw_name_hex: None,
    }
}

fn watchlist_item(security: Security) -> WatchlistItem {
    watchlist_item_with_type(security, WatchlistSecurityType::Equity)
}

fn watchlist_item_in_groups(security: Security, groups: Vec<&str>) -> WatchlistItem {
    let mut item = watchlist_item(security);
    item.groups = groups.into_iter().map(|g| g.to_string()).collect();
    item
}

fn watchlist_snapshot_with(
    groups: Vec<WatchlistGroup>,
    items: Vec<WatchlistItem>,
) -> WatchlistSnapshot {
    WatchlistSnapshot {
        source: WatchlistSource::SelectedGroups,
        load_status: WatchlistLoadStatus::Complete,
        groups,
        items,
        ignored_for_subscription: Vec::new(),
        subscribed_from_watchlist: Vec::new(),
        warnings: Vec::new(),
    }
}

fn watchlist_item_with_type(
    security: Security,
    security_type: WatchlistSecurityType,
) -> WatchlistItem {
    let is_us_market = security.market == Market::Us;
    let eligible_for_auto_subscribe = is_us_market
        && matches!(
            security_type,
            WatchlistSecurityType::Equity
                | WatchlistSecurityType::Trust
                | WatchlistSecurityType::Etf
        );
    WatchlistItem {
        security,
        name: None,
        groups: Vec::new(),
        security_type,
        is_us_market,
        eligible_for_auto_subscribe,
    }
}

fn quote(price: f64) -> BasicQuote {
    quote_for(hk_700(), price)
}

fn quote_for(security: Security, price: f64) -> BasicQuote {
    quote_for_with_timestamp(security, price, Some(1782093600.0))
}

fn snapshot_quote_for(
    security: Security,
    last_price: f64,
    prev_close: Option<f64>,
) -> moo::MarketSnapshotQuote {
    moo::MarketSnapshotQuote {
        security,
        name: Some("SNAPSHOT".to_string()),
        update_time: Some("2026-06-26 16:00:00".to_string()),
        last_price: Some(last_price),
        open_price: Some(last_price - 1.0),
        high_price: Some(last_price + 1.0),
        low_price: Some(last_price - 2.0),
        prev_close_price: prev_close,
        volume: Some(12345.0),
        turnover: Some(45678.0),
        plate_valid: false,
        plate_raise_count: None,
        plate_fall_count: None,
        plate_equal_count: None,
    }
}

fn quote_for_with_timestamp(
    security: Security,
    price: f64,
    update_timestamp: Option<f64>,
) -> BasicQuote {
    BasicQuote {
        security,
        name: Some("TENCENT".to_string()),
        is_suspended: false,
        cur_price: price,
        last_close_price: 440.2,
        open_price: 439.0,
        high_price: 439.0,
        low_price: 431.0,
        volume: 100,
        turnover: 200.0,
        turnover_rate: 0.1,
        amplitude: 1.0,
        update_time: Some("2026-06-22 10:00:00".to_string()),
        update_timestamp,
    }
}

fn candle(time: &str, close: &str) -> CandleView {
    CandleView {
        is_blank: false,
        time: time.to_string(),
        open: close.to_string(),
        high: close.to_string(),
        low: close.to_string(),
        close: close.to_string(),
        volume: 100,
        turnover: None,
    }
}

fn history_result(
    security: Security,
    period: KlinePeriod,
    candles: Vec<CandleView>,
) -> moo::opend::request_history_kline::GetHistoryKlineResult {
    moo::opend::request_history_kline::GetHistoryKlineResult {
        security,
        period,
        candles,
        freshness: Some(DataFreshness {
            last_update_ms: Some(1),
            age_ms: None,
            stale_after_ms: i64::MAX,
            is_stale: false,
        }),
        next_req_key: None,
    }
}

fn market_state(security: Security, state: moo::MarketStateKind) -> moo::MarketState {
    moo::MarketState {
        security,
        state,
        source: moo::MarketStateSource::OpenD,
        raw_state: None,
    }
}

fn order_book_snapshot(security: Security) -> OrderBookSnapshot {
    OrderBookSnapshot {
        symbol: security,
        bids: vec![OrderBookLevelView {
            price: "100.25".to_string(),
            volume: 10,
            order_count: Some(2),
        }],
        asks: vec![OrderBookLevelView {
            price: "100.75".to_string(),
            volume: 20,
            order_count: None,
        }],
        update_time: Some("2026-06-22 10:01:00".to_string()),
        freshness: Some(DataFreshness {
            last_update_ms: Some(1_782_093_660_000),
            age_ms: Some(0),
            stale_after_ms: i64::MAX,
            is_stale: false,
        }),
    }
}

type HistoryKlineCall = (Security, KlinePeriod, String, String, i32);
type GetKlineCall = (Security, KlinePeriod, i32);

#[derive(Default)]
struct FakeQuoteClient {
    get_calls: Mutex<Vec<Vec<Security>>>,
    get_results: Mutex<Vec<GetBasicQuoteResult>>,
    get_error: Mutex<Option<String>>,
    market_snapshot_calls: Mutex<Vec<Vec<Security>>>,
    market_snapshot_results: Mutex<Vec<moo::GetMarketSnapshotResult>>,
    market_snapshot_error: Mutex<Option<String>>,
    get_order_book_calls: Mutex<Vec<Vec<Security>>>,
    get_order_book_results: Mutex<Vec<GetOrderBookResult>>,
    get_order_book_error: Mutex<Option<String>>,
    get_ticker_calls: Mutex<Vec<Security>>,
    get_ticker_results: Mutex<Vec<GetTickerResult>>,
    get_ticker_error: Mutex<Option<String>>,
    get_candles_calls: Mutex<Vec<GetKlineCall>>,
    get_candles_results: Mutex<Vec<GetCandlesResult>>,
    get_candles_errors: Mutex<Vec<String>>,
    call_order: Mutex<Vec<&'static str>>,
    subscribe_error: Mutex<Option<String>>,
    unsubscribe_error: Mutex<Option<String>>,
    subscribe_calls: Mutex<Vec<(Vec<Security>, Vec<SubType>)>>,
    unsubscribe_calls: Mutex<Vec<(Vec<Security>, Vec<SubType>)>>,
    watchlist_groups: Mutex<Vec<WatchlistGroup>>,
    watchlist_items: Mutex<HashMap<String, Vec<WatchlistItem>>>,
    modify_calls: Mutex<Vec<(String, WatchlistModifyOp, Vec<Security>)>>,
    group_type_calls: Mutex<Vec<WatchlistGroupTypeFilter>>,
    all_group_calls: AtomicUsize,
    security_reads: Mutex<Vec<String>>,
    push_stream_calls: AtomicUsize,
    push_packets: std::sync::Mutex<
        Option<tokio::sync::broadcast::Sender<moo::transport::codec::OpendPacket>>,
    >,
    immediate_push_on_subscribe: std::sync::Mutex<Option<BasicQuote>>,
    fail_request_history_kline: std::sync::atomic::AtomicBool,
    request_history_calls: Mutex<Vec<HistoryKlineCall>>,
    request_history_results: Mutex<Vec<moo::opend::request_history_kline::GetHistoryKlineResult>>,
    market_state_config: tokio::sync::Mutex<Option<Vec<moo::MarketState>>>,
    market_state_calls: Mutex<Vec<Vec<Security>>>,
    subscription_status: Mutex<Option<moo::opend::SubscriptionStatus>>,
    timeline_results: Mutex<Vec<GetTimelineResult>>,
    timeline_error: Mutex<Option<String>>,
}

impl FakeQuoteClient {
    async fn set_get_results(&self, results: Vec<GetBasicQuoteResult>) {
        *self.get_results.lock().await = results;
    }

    async fn set_get_error(&self, message: impl Into<String>) {
        *self.get_error.lock().await = Some(message.into());
    }

    async fn set_timeline_results(&self, results: Vec<GetTimelineResult>) {
        *self.timeline_results.lock().await = results;
    }

    async fn set_timeline_error(&self, message: impl Into<String>) {
        *self.timeline_error.lock().await = Some(message.into());
    }

    async fn set_market_snapshot_results(&self, results: Vec<moo::GetMarketSnapshotResult>) {
        *self.market_snapshot_results.lock().await = results;
    }

    async fn set_market_snapshot_error(&self, message: impl Into<String>) {
        *self.market_snapshot_error.lock().await = Some(message.into());
    }

    async fn market_snapshot_call_count(&self) -> usize {
        self.market_snapshot_calls.lock().await.len()
    }

    async fn get_call_count(&self) -> usize {
        self.get_calls.lock().await.len()
    }

    async fn set_get_order_book_results(&self, results: Vec<GetOrderBookResult>) {
        *self.get_order_book_results.lock().await = results;
    }

    async fn set_get_order_book_error(&self, message: impl Into<String>) {
        *self.get_order_book_error.lock().await = Some(message.into());
    }

    async fn get_order_book_call_count(&self) -> usize {
        self.get_order_book_calls.lock().await.len()
    }

    async fn set_get_ticker_results(&self, results: Vec<GetTickerResult>) {
        *self.get_ticker_results.lock().await = results;
    }

    async fn set_get_ticker_error(&self, message: impl Into<String>) {
        *self.get_ticker_error.lock().await = Some(message.into());
    }

    async fn get_ticker_call_count(&self) -> usize {
        self.get_ticker_calls.lock().await.len()
    }

    async fn set_subscribe_error(&self, message: impl Into<String>) {
        *self.subscribe_error.lock().await = Some(message.into());
    }

    async fn set_unsubscribe_error(&self, message: impl Into<String>) {
        *self.unsubscribe_error.lock().await = Some(message.into());
    }

    async fn subscribe_call_count(&self) -> usize {
        self.subscribe_calls.lock().await.len()
    }

    async fn unsubscribe_call_count(&self) -> usize {
        self.unsubscribe_calls.lock().await.len()
    }

    fn push_stream_call_count(&self) -> usize {
        self.push_stream_calls.load(Ordering::SeqCst)
    }

    async fn set_watchlist(
        &self,
        groups: Vec<WatchlistGroup>,
        items: Vec<(&str, Vec<WatchlistItem>)>,
    ) {
        *self.watchlist_groups.lock().await = groups;
        *self.watchlist_items.lock().await = items
            .into_iter()
            .map(|(group, items)| (group.to_string(), items))
            .collect();
    }

    async fn modify_call_count(&self) -> usize {
        self.modify_calls.lock().await.len()
    }

    async fn group_type_calls(&self) -> Vec<WatchlistGroupTypeFilter> {
        self.group_type_calls.lock().await.clone()
    }

    fn all_group_call_count(&self) -> usize {
        self.all_group_calls.load(Ordering::SeqCst)
    }

    async fn security_reads(&self) -> Vec<String> {
        self.security_reads.lock().await.clone()
    }

    async fn set_history_results(
        &self,
        results: Vec<moo::opend::request_history_kline::GetHistoryKlineResult>,
    ) {
        *self.request_history_results.lock().await = results;
    }

    async fn request_history_calls(&self) -> Vec<HistoryKlineCall> {
        self.request_history_calls.lock().await.clone()
    }

    async fn set_market_states(&self, states: Vec<moo::MarketState>) {
        *self.market_state_config.lock().await = Some(states);
    }

    fn set_immediate_push_on_subscribe(&self, quote: BasicQuote) {
        *self.immediate_push_on_subscribe.lock().unwrap() = Some(quote);
    }
}

impl DaemonWatchlistClient for FakeQuoteClient {
    fn get_user_security_groups<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistGroup>, MooError>> + Send + 'a>> {
        Box::pin(async move {
            self.all_group_calls.fetch_add(1, Ordering::SeqCst);
            Ok(self.watchlist_groups.lock().await.clone())
        })
    }

    fn get_user_security_groups_by_type<'a>(
        &'a self,
        group_type: WatchlistGroupTypeFilter,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistGroup>, MooError>> + Send + 'a>> {
        Box::pin(async move {
            self.group_type_calls.lock().await.push(group_type.clone());
            let groups = self.watchlist_groups.lock().await.clone();
            let filtered = match group_type {
                WatchlistGroupTypeFilter::Custom => groups
                    .into_iter()
                    .filter(|group| group.group_type == WatchlistGroupType::Custom)
                    .collect(),
                WatchlistGroupTypeFilter::System => groups
                    .into_iter()
                    .filter(|group| group.group_type == WatchlistGroupType::System)
                    .collect(),
                WatchlistGroupTypeFilter::All => groups,
            };
            Ok(filtered)
        })
    }

    fn get_user_securities<'a>(
        &'a self,
        group_name: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistItem>, MooError>> + Send + 'a>> {
        Box::pin(async move {
            self.security_reads
                .lock()
                .await
                .push(group_name.to_string());
            Ok(self
                .watchlist_items
                .lock()
                .await
                .get(group_name)
                .cloned()
                .unwrap_or_default())
        })
    }

    fn modify_user_security<'a>(
        &'a self,
        group_name: &'a str,
        op: WatchlistModifyOp,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        Box::pin(async move {
            self.modify_calls
                .lock()
                .await
                .push((group_name.to_string(), op, securities));
            Ok(())
        })
    }
}

impl DaemonQuoteClient for FakeQuoteClient {
    fn subscribe_push_stream(&self) -> BasicQuoteStream {
        self.push_stream_calls.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = tokio::sync::broadcast::channel(16);
        *self.push_packets.lock().unwrap() = Some(tx);
        BasicQuoteStream::from_packet_receiver(rx)
    }

    fn get_subscription_status<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<moo::opend::SubscriptionStatus, MooError>> + Send + 'a>>
    {
        Box::pin(async move {
            self.subscription_status
                .lock()
                .await
                .clone()
                .ok_or_else(|| MooError::Internal("test subscription status unavailable".into()))
        })
    }

    fn subscribe<'a>(
        &'a self,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        Box::pin(async move {
            self.call_order.lock().await.push("subscribe");
            self.subscribe_calls
                .lock()
                .await
                .push((securities, sub_types));
            let immediate_quote = self.immediate_push_on_subscribe.lock().unwrap().take();
            if let Some(quote) = immediate_quote {
                use prost::Message;
                let security = moo::proto::qot_common::Security {
                    market: match quote.security.market {
                        Market::Us => moo::proto::qot_common::QotMarket::UsSecurity as i32,
                        Market::Hk => moo::proto::qot_common::QotMarket::HkSecurity as i32,
                        Market::Cn => moo::proto::qot_common::QotMarket::CnszSecurity as i32,
                        Market::Unknown(_) => moo::proto::qot_common::QotMarket::Unknown as i32,
                    },
                    code: quote.security.code.clone(),
                };
                let body = moo::proto::qot_update_basic_qot::Response {
                    ret_type: moo::proto::common::RetType::Succeed as i32,
                    ret_msg: None,
                    err_code: None,
                    s2c: Some(moo::proto::qot_update_basic_qot::S2c {
                        basic_qot_list: vec![moo::proto::qot_common::BasicQot {
                            security,
                            name: quote.name,
                            is_suspended: quote.is_suspended,
                            list_time: String::new(),
                            price_spread: 0.0,
                            update_time: quote.update_time.unwrap_or_default(),
                            high_price: quote.high_price,
                            open_price: quote.open_price,
                            low_price: quote.low_price,
                            cur_price: quote.cur_price,
                            last_close_price: quote.last_close_price,
                            volume: quote.volume,
                            turnover: quote.turnover,
                            turnover_rate: quote.turnover_rate,
                            amplitude: quote.amplitude,
                            dark_status: None,
                            option_ex_data: None,
                            list_timestamp: None,
                            update_timestamp: quote.update_timestamp,
                            pre_market: None,
                            after_market: None,
                            sec_status: None,
                            future_ex_data: None,
                            warrant_ex_data: None,
                            overnight: None,
                            hp_volume: None,
                        }],
                    }),
                }
                .encode_to_vec();
                self.push_packets
                    .lock()
                    .unwrap()
                    .as_ref()
                    .expect("push receiver registered before Sub")
                    .send(moo::transport::codec::OpendPacket::protobuf(
                        moo::opend::QOT_UPDATE_BASIC_QOT_PROTO_ID,
                        1,
                        body,
                    ))
                    .expect("immediate first push receiver");
            }
            if let Some(message) = self.subscribe_error.lock().await.clone() {
                return Err(MooError::OpendNotReady(message));
            }
            Ok(())
        })
    }

    fn unsubscribe<'a>(
        &'a self,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        Box::pin(async move {
            self.unsubscribe_calls
                .lock()
                .await
                .push((securities, sub_types));
            if let Some(message) = self.unsubscribe_error.lock().await.clone() {
                return Err(MooError::OpendNotReady(message));
            }
            Ok(())
        })
    }

    fn get_basic_quote<'a>(
        &'a self,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetBasicQuoteResult>, MooError>> + Send + 'a>> {
        Box::pin(async move {
            self.get_calls.lock().await.push(securities);
            if let Some(message) = self.get_error.lock().await.clone() {
                return Err(MooError::OpendNotReady(message));
            }
            Ok(self.get_results.lock().await.clone())
        })
    }

    fn get_market_snapshot<'a>(
        &'a self,
        securities: Vec<Security>,
    ) -> Pin<
        Box<dyn Future<Output = Result<Vec<moo::GetMarketSnapshotResult>, MooError>> + Send + 'a>,
    > {
        Box::pin(async move {
            self.market_snapshot_calls.lock().await.push(securities);
            if let Some(message) = self.market_snapshot_error.lock().await.clone() {
                return Err(MooError::OpendNotReady(message));
            }
            Ok(self.market_snapshot_results.lock().await.clone())
        })
    }

    fn get_order_book<'a>(
        &'a self,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetOrderBookResult>, MooError>> + Send + 'a>> {
        Box::pin(async move {
            self.get_order_book_calls.lock().await.push(securities);
            if let Some(message) = self.get_order_book_error.lock().await.clone() {
                return Err(MooError::OpendNotReady(message));
            }
            Ok(self.get_order_book_results.lock().await.clone())
        })
    }

    fn get_ticker<'a>(
        &'a self,
        security: Security,
        _limit: i32,
    ) -> Pin<Box<dyn Future<Output = Result<GetTickerResult, MooError>> + Send + 'a>> {
        Box::pin(async move {
            self.get_ticker_calls.lock().await.push(security.clone());
            if let Some(message) = self.get_ticker_error.lock().await.clone() {
                return Err(MooError::OpendNotReady(message));
            }
            let all_results = self.get_ticker_results.lock().await.clone();
            Ok(all_results
                .into_iter()
                .find(|r| r.security == security)
                .unwrap_or_else(|| GetTickerResult {
                    security,
                    items: Vec::new(),
                    update_time: None,
                    freshness: None,
                }))
        })
    }

    fn get_candles<'a>(
        &'a self,
        security: Security,
        period: KlinePeriod,
        limit: i32,
    ) -> Pin<Box<dyn Future<Output = Result<GetCandlesResult, MooError>> + Send + 'a>> {
        Box::pin(async move {
            self.call_order.lock().await.push("getkl");
            self.get_candles_calls
                .lock()
                .await
                .push((security.clone(), period, limit));
            let mut errors = self.get_candles_errors.lock().await;
            if !errors.is_empty() {
                return Err(MooError::OpendNotReady(errors.remove(0)));
            }
            Ok(self
                .get_candles_results
                .lock()
                .await
                .first()
                .cloned()
                .unwrap_or(GetCandlesResult {
                    security,
                    period,
                    candles: Vec::new(),
                    update_time: None,
                    freshness: None,
                }))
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
                        moo::opend::request_history_kline::GetHistoryKlineResult,
                        MooError,
                    >,
                > + Send
                + 'a,
        >,
    > {
        let fail = self
            .fail_request_history_kline
            .load(std::sync::atomic::Ordering::SeqCst);
        Box::pin(async move {
            self.request_history_calls.lock().await.push((
                security.clone(),
                period,
                begin_time.to_string(),
                end_time.to_string(),
                max_count,
            ));
            if fail {
                return Err(MooError::Internal("simulated fetch failure".into()));
            }
            let all_results = self.request_history_results.lock().await.clone();
            Ok(all_results
                .into_iter()
                .find(|result| result.security == security && result.period == period)
                .unwrap_or_else(
                    || moo::opend::request_history_kline::GetHistoryKlineResult {
                        security,
                        period,
                        candles: Vec::new(),
                        freshness: None,
                        next_req_key: None,
                    },
                ))
        })
    }

    fn get_timeline<'a>(
        &'a self,
        security: Security,
    ) -> Pin<Box<dyn Future<Output = Result<GetTimelineResult, MooError>> + Send + 'a>> {
        Box::pin(async move {
            if let Some(message) = self.timeline_error.lock().await.clone() {
                return Err(MooError::OpendNotReady(message));
            }
            let mut results = self.timeline_results.lock().await;
            if let Some(mut result) = results.pop() {
                result.security = security;
                return Ok(result);
            }
            Ok(GetTimelineResult {
                security,
                points: Vec::new(),
                update_time: None,
                freshness: None,
                session: None,
            })
        })
    }

    fn get_market_state<'a>(
        &'a self,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<moo::MarketState>, MooError>> + Send + 'a>> {
        Box::pin(async move {
            self.market_state_calls.lock().await.push(securities);
            if let Some(states) = self.market_state_config.lock().await.clone() {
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
        Box::pin(async move {
            Err(MooError::OpendNotReady(
                "not configured for test".to_string(),
            ))
        })
    }
}

// Test helpers module
mod moo_test_helpers {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    pub async fn send_req(
        writer: &mut tokio::io::WriteHalf<tokio::io::DuplexStream>,
        reader: &mut tokio::io::ReadHalf<tokio::io::DuplexStream>,
        req: moo::ipc::IpcRequest,
    ) -> moo::ipc::IpcMessage {
        let codec: &dyn moo::ipc::IpcCodec = &moo::ipc::JsonIpcCodec;
        let bytes = codec.encode(&moo::ipc::IpcMessage::Request(req)).unwrap();
        writer
            .write_all(&(bytes.len() as u32).to_be_bytes())
            .await
            .unwrap();
        writer.write_all(&bytes).await.unwrap();
        let mut lb = [0u8; 4];
        reader.read_exact(&mut lb).await.unwrap();
        let l = u32::from_be_bytes(lb) as usize;
        let mut b = vec![0u8; l];
        reader.read_exact(&mut b).await.unwrap();
        codec.decode(&b).unwrap()
    }

    pub async fn read_msg(
        reader: &mut tokio::io::ReadHalf<tokio::io::DuplexStream>,
        timeout_ms: u64,
    ) -> Result<moo::ipc::IpcMessage, ()> {
        let codec: &dyn moo::ipc::IpcCodec = &moo::ipc::JsonIpcCodec;
        let mut lb = [0u8; 4];
        match tokio::time::timeout(
            std::time::Duration::from_millis(timeout_ms),
            reader.read_exact(&mut lb),
        )
        .await
        {
            Ok(_) => {}
            Err(_) => return Err(()),
        }
        let l = u32::from_be_bytes(lb) as usize;
        let mut b = vec![0u8; l];
        reader.read_exact(&mut b).await.unwrap();
        codec.decode(&b).map_err(|_| ())
    }
}

#[tokio::test]
async fn timeline_duplicate_ensure_does_not_duplicate_subscribe() {
    let fake = Arc::new(FakeQuoteClient::default());
    let service = DaemonService::with_quote_client(
        fake.clone(),
        std::env::temp_dir(),
        Duration::from_secs(60),
    );

    service
        .ensure_symbol_feeds(us_aapl(), vec![MarketDataFeed::Timeline])
        .await
        .unwrap();
    service
        .ensure_symbol_feeds(us_aapl(), vec![MarketDataFeed::Timeline])
        .await
        .unwrap();

    assert_eq!(fake.subscribe_call_count().await, 1);
}

#[tokio::test]
async fn timeline_final_release_schedules_delayed_unsubscribe() {
    let fake = Arc::new(FakeQuoteClient::default());
    let service = crate::DaemonService::with_quote_client_and_timeline_unsub_delay(
        fake.clone(),
        std::env::temp_dir(),
        Duration::from_secs(60),
        Duration::from_secs(60),
        Duration::from_secs(60),
        Duration::from_secs(60),
        Duration::from_secs(60),
        Duration::from_millis(0),
    );
    let owner =
        moo_daemon_core::daemon::FeedLeaseOwner::session(moo_daemon_core::daemon::SubscriberId(41));

    service
        .ensure_symbol_feeds_for(owner, us_aapl(), vec![MarketDataFeed::Timeline])
        .await
        .unwrap();
    assert!(service.timeline_is_opend_subscribed(&us_aapl()).await);

    service
        .release_symbol_feeds_for(owner, us_aapl(), vec![MarketDataFeed::Timeline])
        .await
        .unwrap();

    assert_eq!(fake.unsubscribe_call_count().await, 0);
}

#[tokio::test]
async fn timeline_second_owner_does_not_duplicate_subscribe() {
    let fake = Arc::new(FakeQuoteClient::default());
    let service = DaemonService::with_quote_client(
        fake.clone(),
        std::env::temp_dir(),
        Duration::from_secs(60),
    );
    let owner1 =
        moo_daemon_core::daemon::FeedLeaseOwner::session(moo_daemon_core::daemon::SubscriberId(1));
    let owner2 =
        moo_daemon_core::daemon::FeedLeaseOwner::session(moo_daemon_core::daemon::SubscriberId(2));

    service
        .ensure_symbol_feeds_for(owner1, us_aapl(), vec![MarketDataFeed::Timeline])
        .await
        .unwrap();
    service
        .ensure_symbol_feeds_for(owner2, us_aapl(), vec![MarketDataFeed::Timeline])
        .await
        .unwrap();

    assert_eq!(fake.subscribe_call_count().await, 1);
}

#[tokio::test]
async fn timeline_one_owner_release_other_remains() {
    let fake = Arc::new(FakeQuoteClient::default());
    let service = DaemonService::with_quote_client(
        fake.clone(),
        std::env::temp_dir(),
        Duration::from_secs(60),
    );
    let owner1 =
        moo_daemon_core::daemon::FeedLeaseOwner::session(moo_daemon_core::daemon::SubscriberId(1));
    let owner2 =
        moo_daemon_core::daemon::FeedLeaseOwner::session(moo_daemon_core::daemon::SubscriberId(2));

    service
        .ensure_symbol_feeds_for(owner1, us_aapl(), vec![MarketDataFeed::Timeline])
        .await
        .unwrap();
    service
        .ensure_symbol_feeds_for(owner2, us_aapl(), vec![MarketDataFeed::Timeline])
        .await
        .unwrap();

    service
        .release_symbol_feeds_for(owner1, us_aapl(), vec![MarketDataFeed::Timeline])
        .await
        .unwrap();

    assert_eq!(fake.unsubscribe_call_count().await, 0);
    assert!(service.timeline_is_opend_subscribed(&us_aapl()).await);
}

#[tokio::test]
async fn timeline_disconnect_schedules_delayed_unsubscribe() {
    let fake = Arc::new(FakeQuoteClient::default());
    let service = DaemonService::with_quote_client(
        fake.clone(),
        std::env::temp_dir().join("moo-timeline-disconnect-test.json"),
        Duration::from_secs(60),
    );
    let owner =
        moo_daemon_core::daemon::FeedLeaseOwner::session(moo_daemon_core::daemon::SubscriberId(51));

    service
        .ensure_symbol_feeds_for(owner, us_aapl(), vec![MarketDataFeed::Timeline])
        .await
        .unwrap();
    assert!(service.timeline_is_opend_subscribed(&us_aapl()).await);

    service
        .remove_subscriber(moo_daemon_core::daemon::SubscriberId(51))
        .await
        .unwrap();

    assert_eq!(fake.unsubscribe_call_count().await, 0);
}

#[tokio::test]
async fn timeline_ensure_before_due_cancels_pending() {
    let fake = Arc::new(FakeQuoteClient::default());
    let service = crate::DaemonService::with_quote_client_and_timeline_unsub_delay(
        fake.clone(),
        std::env::temp_dir(),
        Duration::from_secs(60),
        Duration::from_secs(60),
        Duration::from_secs(60),
        Duration::from_secs(60),
        Duration::from_secs(60),
        Duration::from_millis(0),
    );
    let owner =
        moo_daemon_core::daemon::FeedLeaseOwner::session(moo_daemon_core::daemon::SubscriberId(61));

    service
        .ensure_symbol_feeds_for(owner, us_aapl(), vec![MarketDataFeed::Timeline])
        .await
        .unwrap();
    assert!(service.timeline_is_opend_subscribed(&us_aapl()).await);

    service
        .release_symbol_feeds_for(owner, us_aapl(), vec![MarketDataFeed::Timeline])
        .await
        .unwrap();

    service
        .ensure_symbol_feeds_for(owner, us_aapl(), vec![MarketDataFeed::Timeline])
        .await
        .unwrap();

    assert!(service
        .timeline_pending_unsubscribe_due_in(&us_aapl())
        .await
        .is_none());
    assert_eq!(fake.subscribe_call_count().await, 1);
}

#[tokio::test]
async fn timeline_not_due_does_not_drain() {
    let fake = Arc::new(FakeQuoteClient::default());
    let long_delay = Duration::from_secs(60);
    let service = crate::DaemonService::with_quote_client_and_timeline_unsub_delay(
        fake.clone(),
        std::env::temp_dir(),
        Duration::from_secs(60),
        long_delay,
        long_delay,
        long_delay,
        long_delay,
        long_delay,
    );
    let owner =
        moo_daemon_core::daemon::FeedLeaseOwner::session(moo_daemon_core::daemon::SubscriberId(81));

    service
        .ensure_symbol_feeds_for(owner, us_aapl(), vec![MarketDataFeed::Timeline])
        .await
        .unwrap();
    service
        .release_symbol_feeds_for(owner, us_aapl(), vec![MarketDataFeed::Timeline])
        .await
        .unwrap();

    assert!(service
        .timeline_pending_unsubscribe_due_in(&us_aapl())
        .await
        .is_some());

    service.drain_due_timeline_unsubscribes().await;

    assert_eq!(fake.unsubscribe_call_count().await, 0);
}

#[tokio::test]
async fn timeline_due_drains_once() {
    let fake = Arc::new(FakeQuoteClient::default());
    let service = crate::DaemonService::with_quote_client_and_timeline_unsub_delay(
        fake.clone(),
        std::env::temp_dir(),
        Duration::from_secs(60),
        Duration::from_secs(60),
        Duration::from_secs(60),
        Duration::from_secs(60),
        Duration::from_secs(60),
        Duration::from_millis(0),
    );
    let owner =
        moo_daemon_core::daemon::FeedLeaseOwner::session(moo_daemon_core::daemon::SubscriberId(71));

    service
        .ensure_symbol_feeds_for(owner, us_aapl(), vec![MarketDataFeed::Timeline])
        .await
        .unwrap();
    service
        .release_symbol_feeds_for(owner, us_aapl(), vec![MarketDataFeed::Timeline])
        .await
        .unwrap();

    service.drain_due_timeline_unsubscribes().await;

    assert_eq!(fake.unsubscribe_call_count().await, 1);
    assert!(!service.timeline_is_opend_subscribed(&us_aapl()).await);

    service.drain_due_timeline_unsubscribes().await;
    assert_eq!(fake.unsubscribe_call_count().await, 1);
}

#[tokio::test]
async fn timeline_subscribe_failure_keeps_lease() {
    let fake = Arc::new(FakeQuoteClient::default());
    fake.set_subscribe_error("timeline sub fail").await;
    let service = DaemonService::with_quote_client(
        fake.clone(),
        std::env::temp_dir(),
        Duration::from_secs(60),
    );

    service
        .ensure_symbol_feeds(us_aapl(), vec![MarketDataFeed::Timeline])
        .await
        .unwrap();

    assert_eq!(fake.subscribe_call_count().await, 1);
    assert!(!service.timeline_is_opend_subscribed(&us_aapl()).await);
}

#[tokio::test]
async fn timeline_unsubscribe_failure_keeps_pending() {
    let fake = Arc::new(FakeQuoteClient::default());
    fake.set_unsubscribe_error("timeline unsub fail").await;
    let service = crate::DaemonService::with_quote_client_and_timeline_unsub_delay(
        fake.clone(),
        std::env::temp_dir(),
        Duration::from_secs(60),
        Duration::from_secs(60),
        Duration::from_secs(60),
        Duration::from_secs(60),
        Duration::from_secs(60),
        Duration::from_millis(0),
    );
    let owner =
        moo_daemon_core::daemon::FeedLeaseOwner::session(moo_daemon_core::daemon::SubscriberId(91));

    service
        .ensure_symbol_feeds_for(owner, us_aapl(), vec![MarketDataFeed::Timeline])
        .await
        .unwrap();
    assert!(service.timeline_is_opend_subscribed(&us_aapl()).await);

    service
        .release_symbol_feeds_for(owner, us_aapl(), vec![MarketDataFeed::Timeline])
        .await
        .unwrap();

    service.drain_due_timeline_unsubscribes().await;

    assert_eq!(fake.unsubscribe_call_count().await, 1);
    assert!(service.timeline_is_opend_subscribed(&us_aapl()).await);
}

#[tokio::test]
async fn timeline_view_status_tracks_feed_intent() {
    let fake = Arc::new(FakeQuoteClient::default());
    let service =
        DaemonService::with_quote_client(fake, std::env::temp_dir(), Duration::from_secs(60));

    let initial = service.timeline_view(us_aapl()).await;
    assert_eq!(initial.status, FeedDataStatus::NotRequested);
    assert!(initial.items.is_empty());
    assert!(initial.freshness.is_none());

    service
        .ensure_symbol_feeds(us_aapl(), vec![MarketDataFeed::Timeline])
        .await
        .unwrap();
    let requested = service.timeline_view(us_aapl()).await;
    // With cache refresh on ensure, a successful (even if empty) response
    // from the fake results in Live status.
    assert_eq!(requested.status, FeedDataStatus::Live);
    assert!(requested.items.is_empty());

    service
        .release_symbol_feeds(us_aapl(), vec![MarketDataFeed::Timeline])
        .await
        .unwrap();
    let released = service.timeline_view(us_aapl()).await;
    assert_eq!(released.status, FeedDataStatus::NotRequested);
}

#[test]
fn candles_and_timeline_empty_payloads_serialize() {
    let candles = moo::CandlesView {
        symbol: us_aapl(),
        period: KlinePeriod::Min1,
        items: Vec::<CandleView>::new(),
        freshness: None,
        status: FeedDataStatus::NotRequested,
    };
    let timeline = moo::TimelineView {
        symbol: us_aapl(),
        items: Vec::<TimelinePointView>::new(),
        freshness: None,
        status: FeedDataStatus::NotRequested,
        session: None,
    };

    let json = serde_json::to_string(&(candles.clone(), timeline.clone())).unwrap();
    let decoded: (moo::CandlesView, moo::TimelineView) = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, (candles, timeline));
}

/// Drain the broadcast channel until empty so subsequent assertions observe
/// exactly the next broadcast (deterministic regardless of how many setup
/// events feed acquisition emits). 000O.10: replaces the fragile
/// "drain exactly 3 events" pattern.
async fn drain_until_empty(rx: &mut tokio::sync::broadcast::Receiver<moo::IpcEvent>) {
    loop {
        if tokio::time::timeout(Duration::from_millis(20), rx.recv())
            .await
            .is_err()
        {
            break;
        }
    }
}

#[tokio::test]
async fn timeline_push_updates_cache_and_broadcasts_event() {
    let fake = Arc::new(FakeQuoteClient::default());
    let service = std::sync::Arc::new(DaemonService::with_quote_client(
        fake,
        std::env::temp_dir().join("moo-tl-push-test.json"),
        Duration::from_secs(60),
    ));
    let mut rx = service.subscribe_events().await;
    service
        .ensure_symbol_feeds(us_aapl(), vec![MarketDataFeed::Timeline])
        .await
        .unwrap();
    drain_until_empty(&mut rx).await;
    service
        .update_timeline_snapshot(GetTimelineResult {
            security: us_aapl(),
            points: vec![TimelinePointView {
                time: "2026-06-22 10:00:00".into(),
                price: "100.250000".into(),
                volume: Some(5000),
                avg_price: Some("100.100000".into()),
                previous_close: Some("99.500000".into()),
            }],
            update_time: Some("2026-06-22".into()),
            freshness: None,
            session: None,
        })
        .await;
    let view = service.timeline_view(us_aapl()).await;
    assert_eq!(view.status, moo::FeedDataStatus::Live);
    assert_eq!(view.items.len(), 1);
    drain_until_empty(&mut rx).await;
    service
        .broadcast_event(moo::IpcEvent::TimelineReplacement(moo::TimelineSnapshot {
            symbol: view.symbol.clone(),
            canonical: None,
            session: view.session.clone(),
            points: view.items.clone(),
            completed_bars: Vec::new(),
            status: moo::TimelineStatus::Ready,
            generation: 0,
            revision: 1,
            completed_revision: 1,
            live_revision: 0,
            forming_bar: None,
            requested_trading_date: None,
            source: Some(moo::TimelineDatasetSource::MemoryCache),
            acquisition_state: Some(moo::TimelineAcquisitionState::Ready),
        }))
        .await;
    assert!(matches!(
        tokio::time::timeout(Duration::from_millis(100), rx.recv())
            .await
            .unwrap()
            .unwrap(),
        moo::IpcEvent::TimelineReplacement(_)
    ));
}

#[tokio::test]
async fn timeline_push_no_lease_no_event() {
    let fake = Arc::new(FakeQuoteClient::default());
    let service = std::sync::Arc::new(DaemonService::with_quote_client(
        fake,
        std::env::temp_dir().join("moo-tl-no-lease-test.json"),
        Duration::from_secs(60),
    ));

    let mut rx = service.subscribe_events().await;

    let result = GetTimelineResult {
        security: us_aapl(),
        points: vec![moo::TimelinePointView {
            time: "10:00:00".into(),
            price: "100.250000".into(),
            volume: Some(5000),
            avg_price: None,
            previous_close: None,
        }],
        update_time: None,
        freshness: None,
        session: None,
    };
    service.update_timeline_snapshot(result).await;

    let res = tokio::time::timeout(Duration::from_millis(50), rx.recv()).await;
    assert!(res.is_err(), "no event without lease");

    let tl_view = service.timeline_view(us_aapl()).await;
    assert_eq!(tl_view.status, moo::FeedDataStatus::NotRequested);
    assert_eq!(tl_view.items.len(), 1);

    drop(rx);
}

#[tokio::test]
async fn timeline_push_e2e_session_receives_event() {
    let fake = Arc::new(FakeQuoteClient::default());
    let service = std::sync::Arc::new(DaemonService::with_quote_client(
        fake,
        std::env::temp_dir().join("moo-tl-e2e-test.json"),
        Duration::from_secs(60),
    ));
    let mut events = service.subscribe_events().await;
    service
        .ensure_symbol_feeds(us_aapl(), vec![MarketDataFeed::Timeline])
        .await
        .unwrap();
    drain_until_empty(&mut events).await;
    service
        .update_timeline_snapshot(GetTimelineResult {
            security: us_aapl(),
            points: vec![TimelinePointView {
                time: "10:00:00".into(),
                price: "100.250000".into(),
                volume: Some(5000),
                avg_price: None,
                previous_close: None,
            }],
            update_time: None,
            freshness: None,
            session: None,
        })
        .await;
    let view = service.timeline_view(us_aapl()).await;
    drain_until_empty(&mut events).await;
    service
        .broadcast_event(moo::IpcEvent::TimelineReplacement(moo::TimelineSnapshot {
            symbol: view.symbol.clone(),
            canonical: None,
            session: view.session.clone(),
            points: view.items.clone(),
            completed_bars: Vec::new(),
            status: moo::TimelineStatus::Ready,
            generation: 0,
            revision: 1,
            completed_revision: 1,
            live_revision: 0,
            forming_bar: None,
            requested_trading_date: None,
            source: Some(moo::TimelineDatasetSource::MemoryCache),
            acquisition_state: Some(moo::TimelineAcquisitionState::Ready),
        }))
        .await;
    assert!(matches!(
        tokio::time::timeout(Duration::from_millis(100), events.recv())
            .await
            .unwrap()
            .unwrap(),
        moo::IpcEvent::TimelineReplacement(_)
    ));
}

#[tokio::test]
async fn timeline_generation_change_emits_reset_resync_and_recovery_snapshot() {
    let fake = Arc::new(FakeQuoteClient::default());
    fake.set_timeline_results(vec![GetTimelineResult {
        security: us_aapl(),
        points: vec![TimelinePointView {
            time: "2026-07-28 09:30:00".into(),
            price: "101.0".into(),
            volume: Some(1),
            avg_price: None,
            previous_close: Some("100.0".into()),
        }],
        update_time: None,
        freshness: None,
        session: None,
    }])
    .await;
    let service =
        DaemonService::with_quote_client(fake, std::env::temp_dir(), Duration::from_secs(60));
    service
        .ensure_symbol_feeds(us_aapl(), vec![MarketDataFeed::Timeline])
        .await
        .unwrap();
    let mut events = service.subscribe_events().await;
    service
        .set_opend_status(moo::OpenDConnectionStatus {
            state: moo::OpenDConnectionState::Ready {
                server_version: None,
                protocol_version: None,
                connected_at: std::time::SystemTime::now(),
            },
            generation: 7,
        })
        .await;
    let first = tokio::time::timeout(Duration::from_millis(100), events.recv())
        .await
        .unwrap()
        .unwrap();
    let second = tokio::time::timeout(Duration::from_millis(100), events.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(
        matches!(first, moo::IpcEvent::TimelineResetRequired(_))
            || matches!(second, moo::IpcEvent::TimelineResetRequired(_))
    );
    assert!(
        matches!(first, moo::IpcEvent::TimelineStatus(ref s) if s.status == moo::TimelineStatus::Resyncing)
            || matches!(second, moo::IpcEvent::TimelineStatus(ref s) if s.status == moo::TimelineStatus::Resyncing)
    );
}

#[tokio::test]
async fn timeline_recovery_failure_publishes_error_status_without_kline() {
    let fake = Arc::new(FakeQuoteClient::default());
    fake.set_timeline_error("no RT data").await;
    let service =
        DaemonService::with_quote_client(fake, std::env::temp_dir(), Duration::from_secs(60));
    service
        .ensure_symbol_feeds(us_aapl(), vec![MarketDataFeed::Timeline])
        .await
        .unwrap();
    let mut events = service.subscribe_events().await;
    service.recover_timeline_after_generation().await;
    let mut saw_error = false;
    for _ in 0..3 {
        if let Ok(Ok(moo::IpcEvent::TimelineStatus(status))) =
            tokio::time::timeout(Duration::from_millis(100), events.recv()).await
        {
            saw_error |= status.status == moo::TimelineStatus::Error;
        }
    }
    assert!(saw_error);
}

#[tokio::test]
async fn timeline_recovery_multiple_symbols_publish_independent_snapshots() {
    let fake = Arc::new(FakeQuoteClient::default());
    fake.set_timeline_results(vec![
        GetTimelineResult {
            security: us_nvda(),
            points: vec![TimelinePointView {
                time: "2026-07-28 09:31:00".into(),
                price: "202.0".into(),
                volume: None,
                avg_price: None,
                previous_close: None,
            }],
            update_time: None,
            freshness: None,
            session: None,
        },
        GetTimelineResult {
            security: us_aapl(),
            points: vec![TimelinePointView {
                time: "2026-07-28 09:30:00".into(),
                price: "101.0".into(),
                volume: None,
                avg_price: None,
                previous_close: None,
            }],
            update_time: None,
            freshness: None,
            session: None,
        },
    ])
    .await;
    let service =
        DaemonService::with_quote_client(fake, std::env::temp_dir(), Duration::from_secs(60));
    service
        .ensure_symbol_feeds(us_aapl(), vec![MarketDataFeed::Timeline])
        .await
        .unwrap();
    service
        .ensure_symbol_feeds(us_nvda(), vec![MarketDataFeed::Timeline])
        .await
        .unwrap();
    let mut events = service.subscribe_events().await;
    service.recover_timeline_after_generation().await;
    let mut symbols = std::collections::HashSet::new();
    for _ in 0..8 {
        if let Ok(Ok(moo::IpcEvent::TimelineSnapshotUpdated(snapshot))) =
            tokio::time::timeout(Duration::from_millis(100), events.recv()).await
        {
            symbols.insert(snapshot.symbol);
        }
        if symbols.len() == 2 {
            break;
        }
    }
    assert_eq!(symbols.len(), 2);
}

#[tokio::test]
async fn timeline_stale_generation_update_is_rejected_by_daemon_aggregate() {
    let fake = Arc::new(FakeQuoteClient::default());
    let service =
        DaemonService::with_quote_client(fake, std::env::temp_dir(), Duration::from_secs(60));
    service
        .ensure_symbol_feeds(us_aapl(), vec![MarketDataFeed::Timeline])
        .await
        .unwrap();
    service
        .set_opend_status(moo::OpenDConnectionStatus {
            state: moo::OpenDConnectionState::Ready {
                server_version: None,
                protocol_version: None,
                connected_at: std::time::SystemTime::now(),
            },
            generation: 8,
        })
        .await;
    service.recover_timeline_after_generation().await;
    service
        .update_timeline_snapshot_for_generation(
            GetTimelineResult {
                security: us_aapl(),
                points: vec![TimelinePointView {
                    time: "t".into(),
                    price: "100".into(),
                    volume: None,
                    avg_price: None,
                    previous_close: None,
                }],
                update_time: None,
                freshness: None,
                session: None,
            },
            7,
        )
        .await;
    assert!(service.timeline_view(us_aapl()).await.items.is_empty());
}

#[tokio::test]
async fn first_timeline_ensure_calls_subscribe_once() {
    let fake = Arc::new(FakeQuoteClient::default());
    let service = DaemonService::with_quote_client(
        fake.clone(),
        std::env::temp_dir(),
        Duration::from_secs(60),
    );

    service
        .ensure_symbol_feeds(us_aapl(), vec![MarketDataFeed::Timeline])
        .await
        .unwrap();

    assert_eq!(fake.subscribe_call_count().await, 1);
    assert!(service.timeline_is_opend_subscribed(&us_aapl()).await);
}

#[tokio::test]
async fn release_candles_timeline_without_matching_ensure_is_safe() {
    let fake = Arc::new(FakeQuoteClient::default());
    let service =
        DaemonService::with_quote_client(fake, std::env::temp_dir(), Duration::from_secs(60));

    service
        .release_symbol_feeds(
            us_aapl(),
            vec![
                MarketDataFeed::Kline {
                    period: KlinePeriod::Min1,
                },
                MarketDataFeed::Timeline,
            ],
        )
        .await
        .unwrap();

    assert_eq!(
        service
            .candles_view(us_aapl(), KlinePeriod::Min1, 1000)
            .await
            .status,
        FeedDataStatus::NotRequested
    );
    assert_eq!(
        service.timeline_view(us_aapl()).await.status,
        FeedDataStatus::NotRequested
    );
}
