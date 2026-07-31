use std::sync::Arc;

use tokio::sync::broadcast;

use crate::{
    config::MooConfig,
    opend::{
        self, InitConnectInfo, OpendRateLimitConfig, OpendRateLimitKey, OpendRateLimitManager,
        OpendRequester,
    },
    transport::{codec::OpendPacket, OpendTransport},
    MooError,
};

pub struct RawOpendResponse {
    pub proto_id: u32,
    pub serial_no: u32,
    pub body: bytes::Bytes,
}

use super::{
    BasicQuote, GetBasicQuoteResult, GetCandlesResult, GetMarketSnapshotResult, GetOrderBookResult,
    GetPlateSetResult, GetTickerResult, GetTimelineResult, KlinePeriod, Market,
    MarketBreadthSnapshot, MarketState, PlateSetType, Security, SubType, WatchlistGroup,
    WatchlistGroupTypeFilter, WatchlistItem, WatchlistModifyOp,
};

pub struct MooClient {
    requester: OpendRequester,
}

impl MooClient {
    pub async fn connect(config: MooConfig) -> Result<Self, MooError> {
        let transport = Arc::new(OpendTransport::connect(&config).await?);
        let rate_limits = Arc::new(OpendRateLimitManager::new(
            OpendRateLimitConfig::from_env()?
        )?);
        let requester = OpendRequester::new(transport, rate_limits);
        Ok(Self { requester })
    }

    pub fn with_requester(requester: OpendRequester) -> Self {
        Self { requester }
    }

    pub async fn init_connect(&self) -> Result<InitConnectInfo, MooError> {
        opend::init_connect(&self.requester).await
    }

    pub fn is_transport_closed(&self) -> bool {
        self.requester.transport().is_closed()
    }

    pub async fn get_market_state(
        &self,
        securities: Vec<Security>,
    ) -> Result<Vec<MarketState>, MooError> {
        opend::get_market_state(&self.requester, securities).await
    }

    pub async fn get_plate_set(
        &self,
        market: Market,
        plate_type: PlateSetType,
    ) -> Result<GetPlateSetResult, MooError> {
        opend::get_plate_set(&self.requester, market, plate_type).await
    }

    pub async fn get_plate_security(&self, plate: Security) -> Result<Vec<Security>, MooError> {
        opend::get_plate_security::get_plate_security(&self.requester, &plate, None, None).await
    }

    /// Fetch US market breadth (rise/fall distribution) using Qot_GetRiseFallDistribution (3433).
    pub async fn get_rise_fall_distribution(&self) -> Result<MarketBreadthSnapshot, MooError> {
        opend::get_rise_fall_distribution(&self.requester).await
    }

    pub async fn get_basic_quote(
        &self,
        securities: Vec<Security>,
    ) -> Result<Vec<GetBasicQuoteResult>, MooError> {
        opend::get_basic_quote(&self.requester, securities).await
    }

    pub async fn get_market_snapshot(
        &self,
        securities: Vec<Security>,
    ) -> Result<Vec<GetMarketSnapshotResult>, MooError> {
        opend::get_security_snapshot(&self.requester, securities).await
    }

    pub async fn get_order_book(
        &self,
        securities: Vec<Security>,
    ) -> Result<Vec<GetOrderBookResult>, MooError> {
        opend::get_order_book(&self.requester, securities).await
    }

    pub async fn get_ticker(
        &self,
        security: Security,
        limit: i32,
    ) -> Result<GetTickerResult, MooError> {
        let result = opend::get_ticker(&self.requester, security.clone(), limit).await?;
        Ok(GetTickerResult {
            security,
            items: result.items,
            update_time: result.update_time,
            freshness: result.freshness,
        })
    }

    pub async fn get_timeline(&self, security: Security) -> Result<GetTimelineResult, MooError> {
        let result = opend::get_timeline(&self.requester, security.clone()).await?;
        Ok(GetTimelineResult {
            security,
            points: result.points,
            update_time: result.update_time,
            freshness: result.freshness,
            session: result.session,
        })
    }

    /// Fetch subscribed real-time K-line data using Qot_GetKL (protocol 3006).
    ///
    /// This requires a prior K-line subscription. Explicit historical candle requests
    /// continue to use `Qot_RequestHistoryKL` (3103).
    pub async fn get_candles(
        &self,
        security: Security,
        period: KlinePeriod,
        limit: i32,
    ) -> Result<GetCandlesResult, MooError> {
        let result = opend::get_kline(&self.requester, security.clone(), period, limit).await?;
        Ok(GetCandlesResult {
            security,
            period: result.period,
            candles: result.candles,
            update_time: result.update_time,
            freshness: result.freshness,
        })
    }

    pub async fn request_history_kline(
        &self,
        security: Security,
        period: KlinePeriod,
        begin_time: &str,
        end_time: &str,
        max_count: i32,
    ) -> Result<opend::request_history_kline::GetHistoryKlineResult, MooError> {
        opend::request_history_kline::request_history_kline(
            &self.requester,
            &security,
            period,
            begin_time,
            end_time,
            max_count,
        )
        .await
    }

    pub async fn request_history_kline_page(
        &self,
        security: Security,
        period: KlinePeriod,
        begin_time: &str,
        end_time: &str,
        max_count: i32,
        next_req_key: Option<Vec<u8>>,
    ) -> Result<opend::request_history_kline::GetHistoryKlineResult, MooError> {
        opend::request_history_kline::request_history_kline_page(
            &self.requester,
            &security,
            period,
            begin_time,
            end_time,
            max_count,
            next_req_key,
        )
        .await
    }

    pub async fn request_history_kline_all_pages(
        &self,
        security: Security,
        period: KlinePeriod,
        begin_time: &str,
        end_time: &str,
        max_count: i32,
    ) -> Result<opend::request_history_kline::GetHistoryKlineResult, MooError> {
        let mut page_key = None;
        let mut seen = std::collections::HashSet::new();
        let mut combined = Vec::new();
        let mut page_count = 0usize;
        let mut result = loop {
            page_count += 1;
            if page_count > 16 {
                return Err(MooError::UnexpectedResponse(
                    "Qot_RequestHistoryKL pagination exceeded 16 pages".into(),
                ));
            }
            let result = self
                .request_history_kline_page(
                    security.clone(),
                    period,
                    begin_time,
                    end_time,
                    max_count,
                    page_key,
                )
                .await?;
            combined.extend(result.candles.clone());
            page_key = result.next_req_key.clone();
            let Some(key) = page_key.clone() else {
                break result;
            };
            if !seen.insert(key) {
                return Err(MooError::UnexpectedResponse(
                    "Qot_RequestHistoryKL repeated page key".into(),
                ));
            }
            if combined.len() > 2_000 {
                return Err(MooError::UnexpectedResponse(
                    "Qot_RequestHistoryKL accumulated more than 2000 bars".into(),
                ));
            }
        };
        result.candles = combined;
        result.next_req_key = None;
        tracing::info!(target: "timeline_baseline", page_count, raw_count = result.candles.len(), "TIMELINE_K1M_PAGES_COMPLETE");
        Ok(result)
    }

    pub async fn get_user_security_groups(&self) -> Result<Vec<WatchlistGroup>, MooError> {
        opend::get_user_security_groups(&self.requester).await
    }

    pub async fn get_watchlist_groups(
        &self,
        filter: crate::WatchlistGroupFilter,
    ) -> Result<crate::GetWatchlistGroupsResult, MooError> {
        Ok(crate::GetWatchlistGroupsResult {
            groups: opend::watchlist::get_watchlist_groups(&self.requester, filter).await?,
        })
    }

    pub async fn get_watchlist_securities(
        &self,
        group_name: crate::WatchlistGroupName,
    ) -> Result<crate::GetWatchlistSecuritiesResult, MooError> {
        let securities = opend::get_user_securities(&self.requester, group_name.as_str()).await?;
        Ok(crate::GetWatchlistSecuritiesResult {
            group_name,
            securities,
        })
    }

    pub async fn modify_watchlist(
        &self,
        request: crate::ModifyWatchlistRequest,
    ) -> Result<crate::ModifyWatchlistResult, MooError> {
        opend::watchlist::modify_watchlist_request(&self.requester, request).await
    }

    pub async fn get_user_security_groups_by_type(
        &self,
        group_type: WatchlistGroupTypeFilter,
    ) -> Result<Vec<WatchlistGroup>, MooError> {
        opend::get_user_security_groups_by_type(&self.requester, group_type.to_group_type_i32())
            .await
    }

    #[deprecated(note = "use raw_request_limited with explicit OpendRateLimitKey")]
    pub async fn raw_request(
        &self,
        proto_id: u32,
        body: Vec<u8>,
    ) -> Result<RawOpendResponse, MooError> {
        self.raw_request_limited(
            OpendRateLimitKey::RawUnknownProtocol(proto_id),
            proto_id,
            body,
        )
        .await
    }

    pub async fn raw_request_limited(
        &self,
        key: OpendRateLimitKey,
        proto_id: u32,
        body: Vec<u8>,
    ) -> Result<RawOpendResponse, MooError> {
        self.requester
            .raw_request_limited(key, proto_id, body)
            .await
    }

    pub async fn get_user_securities(
        &self,
        group_name: &str,
    ) -> Result<Vec<WatchlistItem>, MooError> {
        opend::get_user_securities(&self.requester, group_name).await
    }

    pub async fn modify_user_security(
        &self,
        group_name: &str,
        op: WatchlistModifyOp,
        securities: Vec<Security>,
    ) -> Result<(), MooError> {
        opend::modify_user_security(&self.requester, group_name, op, securities).await
    }

    pub async fn get_subscription_status(&self) -> Result<opend::SubscriptionStatus, MooError> {
        opend::get_subscription_status(&self.requester).await
    }

    pub async fn subscribe(
        &self,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    ) -> Result<(), MooError> {
        opend::subscribe(&self.requester, securities, sub_types).await
    }

    pub async fn unsubscribe(
        &self,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    ) -> Result<(), MooError> {
        opend::unsubscribe(&self.requester, securities, sub_types).await
    }

    pub fn subscribe_push_stream(&self) -> BasicQuoteStream {
        BasicQuoteStream {
            inner: self.requester.transport().subscribe_packets(),
        }
    }
}

pub struct BasicQuoteStream {
    inner: broadcast::Receiver<OpendPacket>,
}

impl BasicQuoteStream {
    #[doc(hidden)]
    pub fn from_packet_receiver(inner: broadcast::Receiver<OpendPacket>) -> Self {
        Self { inner }
    }

    pub async fn recv(&mut self) -> Result<BasicQuote, MooError> {
        loop {
            let packet = self
                .inner
                .recv()
                .await
                .map_err(|err| MooError::OpendNotReady(err.to_string()))?;
            if packet.proto_id != opend::QOT_UPDATE_BASIC_QOT_PROTO_ID {
                continue;
            }
            let mut quotes = opend::subscribe::decode_basic_quote_push(&packet)?.into_iter();
            if let Some(quote) = quotes.next() {
                return Ok(quote);
            }
        }
    }

    /// Subscribe a new receiver to the same underlying packet stream.
    /// Used by OrderBook push listener to receive OpenD packets.
    pub fn subscribe_packets(&self) -> broadcast::Receiver<OpendPacket> {
        self.inner.resubscribe()
    }

    pub async fn recv_batch(&mut self) -> Result<Vec<BasicQuote>, MooError> {
        loop {
            let packet = self
                .inner
                .recv()
                .await
                .map_err(|err| MooError::OpendNotReady(err.to_string()))?;
            if packet.proto_id != opend::QOT_UPDATE_BASIC_QOT_PROTO_ID {
                continue;
            }
            return opend::subscribe::decode_basic_quote_push(&packet);
        }
    }
}
