use crate::{
    api::{
        CandlesView, GetCandlesResult, GetTickerResult, GetTimelineResult, KlinePeriod,
        OrderBookSnapshot, OrderBookView, Security, TickerView, TimelineView,
    },
    daemon::view::{candles_view, order_book_view, ticker_view, timeline_view},
    MarketDataFeed,
};

use super::DaemonService;

impl DaemonService {
    pub(super) async fn refresh_candles_cache_if_missing(
        &self,
        security: &Security,
        period: KlinePeriod,
    ) {
        {
            let inner = self.inner.lock().await;
            if inner
                .candles_cache
                .contains_key(&(security.clone(), period))
            {
                return;
            }
        }

        // Use Qot_RequestHistoryKL (3103) with dynamic date range
        let now = crate::daemon::runtime_policy::today_date_string();
        let lookback = crate::daemon::runtime_policy::default_lookback_days_for_period(period);
        let (begin, end) = crate::daemon::runtime_policy::history_kline_date_range(&now, lookback);
        match self
            .client
            .request_history_kline(security.clone(), period, &begin, &end, 200)
            .await
        {
            Ok(result) => {
                let candles: Vec<crate::CandleView> = result.candles;
                let get_candles_result = crate::GetCandlesResult {
                    security: security.clone(),
                    period,
                    candles,
                    update_time: None,
                    freshness: result.freshness,
                };
                let key = (security.clone(), period);
                let mut inner = self.inner.lock().await;
                inner.candles_cache.insert(key, get_candles_result);
            }
            Err(err) => {
                tracing::warn!(
                    ?security,
                    ?period,
                    error = %err,
                    "Candles cache refresh failed via RequestHistoryKL"
                );
            }
        }
    }

    #[doc(hidden)]
    pub async fn update_ticker_snapshot(&self, result: GetTickerResult) {
        self.inner
            .lock()
            .await
            .ticker_cache
            .insert(result.security.clone(), result);
    }

    #[doc(hidden)]
    pub async fn update_candles_snapshot(&self, result: GetCandlesResult) {
        let key = (result.security.clone(), result.period);
        self.inner.lock().await.candles_cache.insert(key, result);
    }

    #[doc(hidden)]
    pub async fn update_order_book_snapshot(&self, snapshot: OrderBookSnapshot) {
        self.inner
            .lock()
            .await
            .order_books
            .insert(snapshot.symbol.clone(), snapshot);
    }

    pub async fn order_book_view(&self, security: Security) -> OrderBookView {
        let inner = self.inner.lock().await;
        let requested = inner
            .feed_leases
            .has_active_lease(&security, &MarketDataFeed::OrderBook);
        let snapshot = inner.order_books.get(&security).cloned();
        order_book_view(security, snapshot, requested)
    }

    pub async fn ticker_view(&self, security: Security, limit: usize) -> TickerView {
        let inner = self.inner.lock().await;
        let requested = inner
            .feed_leases
            .has_active_lease(&security, &MarketDataFeed::Ticker);
        let ticker = inner.ticker_cache.get(&security);
        ticker_view(security, ticker, requested, limit)
    }

    async fn fetch_candles_cache_if_missing(
        &self,
        security: &Security,
        period: KlinePeriod,
        limit: usize,
    ) -> Result<(), crate::MooError> {
        let has_cached = {
            let inner = self.inner.lock().await;
            inner
                .candles_cache
                .contains_key(&(security.clone(), period))
        };
        if has_cached {
            return Ok(());
        }

        let now = crate::daemon::runtime_policy::today_date_string();
        let lookback = crate::daemon::runtime_policy::default_lookback_days_for_period(period);
        let (begin, end) = crate::daemon::runtime_policy::history_kline_date_range(&now, lookback);
        let max_count = limit.min(1000) as i32;
        let result = self
            .client
            .request_history_kline(security.clone(), period, &begin, &end, max_count)
            .await?;
        let get_result = crate::GetCandlesResult {
            security: security.clone(),
            period,
            candles: result.candles,
            update_time: None,
            freshness: result.freshness,
        };
        let mut inner = self.inner.lock().await;
        inner
            .candles_cache
            .insert((security.clone(), period), get_result);
        Ok(())
    }

    pub async fn candles_view(
        &self,
        security: Security,
        period: KlinePeriod,
        limit: usize,
    ) -> CandlesView {
        if let Err(err) = self
            .fetch_candles_cache_if_missing(&security, period, limit)
            .await
        {
            tracing::warn!(
                ?security,
                ?period,
                error = %err,
                "GetCandlesView cache miss fetch failed; returning explicit error status"
            );
            return CandlesView {
                symbol: security,
                period,
                items: Vec::new(),
                freshness: None,
                status: crate::FeedDataStatus::Failed,
            };
        }

        let inner = self.inner.lock().await;
        let requested = inner
            .feed_leases
            .has_active_lease(&security, &MarketDataFeed::Kline { period });
        let candles = inner.candles_cache.get(&(security.clone(), period));
        candles_view(security, period, candles, requested, limit)
    }

    pub(super) async fn explicit_kline_request_view(
        &self,
        security: Security,
        period: KlinePeriod,
        limit: usize,
    ) -> CandlesView {
        if let Err(err) = self
            .fetch_candles_cache_if_missing(&security, period, limit)
            .await
        {
            tracing::warn!(
                ?security,
                ?period,
                error = %err,
                "MarketDataView explicit K-line request failed"
            );
            return CandlesView {
                symbol: security,
                period,
                items: Vec::new(),
                freshness: None,
                status: crate::FeedDataStatus::Failed,
            };
        }

        let inner = self.inner.lock().await;
        let candles = inner.candles_cache.get(&(security.clone(), period));
        candles_view(security, period, candles, true, limit)
    }

    #[doc(hidden)]
    pub async fn update_timeline_snapshot(&self, result: GetTimelineResult) {
        self.inner
            .lock()
            .await
            .timeline_cache
            .insert(result.security.clone(), result);
    }

    pub(super) async fn refresh_timeline_cache_if_missing(&self, security: &Security) {
        {
            let inner = self.inner.lock().await;
            if inner.timeline_cache.contains_key(security) {
                return;
            }
        }

        // Step 1: Try GetRT
        let rt_result = self.client.get_timeline(security.clone()).await;
        let rt_ok_with_points = rt_result
            .as_ref()
            .ok()
            .is_some_and(|r| !r.points.is_empty());

        let final_result = if rt_ok_with_points {
            // GetRT returned usable data — use it directly
            rt_result.ok()
        } else {
            // Step 2: GetRT empty or failed — fall back to GetKL K_1M
            let failure_reason = match &rt_result {
                Ok(_) => "empty",
                Err(e) => {
                    tracing::warn!(?security, error=%e, "GetRT failed");
                    "error"
                }
            };
            tracing::info!(
                ?security,
                reason = failure_reason,
                "GetRT returned no usable data, falling back to GetKL K_1M"
            );
            // Ensure KL_1M subscription then call GetKL
            self.ensure_kline_opend_subscription(security, crate::KlinePeriod::Min1)
                .await;
            self.client
                .get_candles(security.clone(), crate::KlinePeriod::Min1, 390)
                .await
                .ok()
                .map(|kl_result| {
                    let points: Vec<crate::TimelinePointView> = kl_result
                        .candles
                        .into_iter()
                        .map(|candle| crate::TimelinePointView {
                            time: candle.time,
                            price: candle.close,
                            volume: Some(candle.volume),
                            avg_price: None,
                        })
                        .collect();
                    tracing::info!(
                        ?security,
                        bars = points.len(),
                        first_time = %points.first().map(|p| &p.time).unwrap_or(&String::new()),
                        last_time = %points.last().map(|p| &p.time).unwrap_or(&String::new()),
                        "GetKL K_1M fallback succeeded"
                    );
                    crate::GetTimelineResult {
                        security: security.clone(),
                        points,
                        update_time: None,
                        freshness: None,
                    }
                })
        };

        match final_result {
            Some(result) => {
                let mut inner = self.inner.lock().await;
                let has_lease = inner
                    .feed_leases
                    .has_active_lease(security, &MarketDataFeed::Timeline);
                let pt_count = result.points.len();
                inner.timeline_cache.insert(security.clone(), result);
                tracing::info!(
                    ?security,
                    stage = "daemon_cache",
                    points = pt_count,
                    "INTRADAY_TRACE"
                );
                if has_lease {
                    let tl_view = crate::daemon::view::timeline_view(
                        security.clone(),
                        inner.timeline_cache.get(security),
                        true,
                    );
                    let _ = inner
                        .event_broadcast
                        .send(crate::IpcEvent::TimelineViewUpdated(tl_view));
                    tracing::info!(
                        ?security,
                        stage = "ipc_send",
                        points = pt_count,
                        "INTRADAY_TRACE"
                    );
                }
            }
            None => {
                tracing::warn!(?security, "GetRT and GetKL fallback both failed");
            }
        }
    }

    pub async fn timeline_view(&self, security: Security) -> TimelineView {
        let inner = self.inner.lock().await;
        let requested = inner
            .feed_leases
            .has_active_lease(&security, &MarketDataFeed::Timeline);
        let timeline = inner.timeline_cache.get(&security);
        timeline_view(security, timeline, requested)
    }
}
