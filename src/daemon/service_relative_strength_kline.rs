use crate::{
    api::{GetCandlesResult, KlinePeriod, MarketDataFeed, Security},
    daemon::{feed_lease::FeedLeaseOwner, SubscriberId},
};
use moo_daemon_models::{KlineCandleView, KlineHistoryResult, KlineHistoryStatus};

use super::DaemonService;

// The model foundation owns the protocol value identity; this local alias keeps
// the conversion implementation close to the daemon's cache adapter.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RelativeStrengthKlineInitStatus {
    SubscribedAndSeeded,
    AlreadyReady,
    SubscriptionFailed,
    GetKlFailed(String),
    MalformedResponse,
    SecurityMismatch,
    IntervalMismatch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelativeStrengthKlineInitResult {
    pub security: Security,
    pub status: RelativeStrengthKlineInitStatus,
}

impl DaemonService {
    pub async fn ensure_relative_strength_k1m_for_subscriber(
        &self,
        subscriber: SubscriberId,
        securities: &[Security],
    ) -> Vec<KlineHistoryResult> {
        let mut unique = Vec::new();
        for security in securities {
            if !unique.contains(security) {
                unique.push(security.clone());
            }
        }
        let mut results = Vec::with_capacity(unique.len());
        for security in unique {
            let newly_registered = self.inner.lock().await.kline_interests.register(
                subscriber,
                security.clone(),
                KlinePeriod::Min1,
            );
            let status = self
                .ensure_relative_strength_security(
                    FeedLeaseOwner::relative_strength_session(subscriber),
                    &security,
                )
                .await;
            if !is_ready(&status) {
                if newly_registered {
                    self.inner.lock().await.kline_interests.remove(
                        subscriber,
                        &security,
                        KlinePeriod::Min1,
                    );
                }
                let _ = self
                    .release_symbol_feeds_for(
                        FeedLeaseOwner::relative_strength_session(subscriber),
                        security.clone(),
                        vec![MarketDataFeed::Kline {
                            period: KlinePeriod::Min1,
                        }],
                    )
                    .await;
            }
            let result = self.kline_history_result(security, status).await;
            tracing::info!(
                subscriber = ?subscriber,
                security = %crate::api::helpers::format_symbol(&result.security),
                status = ?result.status,
                candle_count = result.candles.len(),
                earliest = result.candles.first().map(|c| c.time_key.as_str()),
                latest = result.candles.last().map(|c| c.time_key.as_str()),
                "K_1M IPC initialization result"
            );
            results.push(result);
        }
        results
    }

    async fn kline_history_result(
        &self,
        security: Security,
        status: RelativeStrengthKlineInitStatus,
    ) -> KlineHistoryResult {
        let message = match &status {
            RelativeStrengthKlineInitStatus::GetKlFailed(message) => Some(message.clone()),
            _ => None,
        };
        let inner = self.inner.lock().await;
        let candles = inner
            .kline_cache
            .get(&security, KlinePeriod::Min1)
            .map(|items| {
                items
                    .iter()
                    .skip(items.len().saturating_sub(391))
                    .map(KlineCandleView::from)
                    .collect()
            })
            .unwrap_or_default();
        KlineHistoryResult {
            security,
            period: KlinePeriod::Min1,
            status: map_init_status(&status),
            candles,
            message,
        }
    }

    pub async fn remove_kline_interests_for_subscriber(&self, subscriber: SubscriberId) {
        let removed = self
            .inner
            .lock()
            .await
            .kline_interests
            .remove_all_for_subscriber(subscriber);
        for key in removed {
            let _ = self
                .release_symbol_feeds_for(
                    FeedLeaseOwner::relative_strength_session(subscriber),
                    key.security,
                    vec![MarketDataFeed::Kline { period: key.period }],
                )
                .await;
        }
        tracing::debug!(?subscriber, "removed IPC K_1M interests and session leases");
    }

    pub async fn register_relative_strength_kline_feeds(
        &self,
        symbols: &[Security],
    ) -> Result<usize, crate::MooError> {
        let results = self.ensure_relative_strength_k1m(symbols).await;
        Ok(results
            .iter()
            .filter(|result| {
                matches!(
                    result.status,
                    RelativeStrengthKlineInitStatus::SubscribedAndSeeded
                        | RelativeStrengthKlineInitStatus::AlreadyReady
                )
            })
            .count())
    }

    /// Acquire each RelativeStrength lease, subscribe K_1M, then seed via GetKL(391).
    pub async fn ensure_relative_strength_k1m(
        &self,
        symbols: &[Security],
    ) -> Vec<RelativeStrengthKlineInitResult> {
        let mut results = Vec::with_capacity(symbols.len());
        for security in symbols {
            results.push(RelativeStrengthKlineInitResult {
                security: security.clone(),
                status: self
                    .ensure_relative_strength_security(FeedLeaseOwner::RelativeStrength, security)
                    .await,
            });
        }
        results
    }

    async fn ensure_relative_strength_security(
        &self,
        owner: FeedLeaseOwner,
        security: &Security,
    ) -> RelativeStrengthKlineInitStatus {
        let feed = MarketDataFeed::Kline {
            period: KlinePeriod::Min1,
        };
        self.inner
            .lock()
            .await
            .feed_leases
            .ensure(owner, security.clone(), feed);
        self.ensure_kline_opend_subscription(security, KlinePeriod::Min1)
            .await;
        if !self
            .inner
            .lock()
            .await
            .kline_opend_subscribed
            .contains(&(security.clone(), KlinePeriod::Min1))
        {
            return RelativeStrengthKlineInitStatus::SubscriptionFailed;
        }
        let now_secs = std::time::SystemTime::now()
            .duration_since(std::time::SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let context = crate::daemon::rs_cache_readiness::eastern_session_context(now_secs);
        let market_state = self
            .client
            .get_market_state(vec![security.clone()])
            .await
            .ok()
            .and_then(|states| states.into_iter().find(|state| state.security == *security));
        let session = crate::daemon::rs_cache_readiness::session_from_market_state(
            market_state.as_ref().map(|state| &state.state),
            &context,
        );
        let (readiness, cached_latest_date) = {
            let inner = self.inner.lock().await;
            let candles = inner.kline_cache.get(security, KlinePeriod::Min1);
            let latest_date = candles.and_then(|items| items.back()).and_then(|candle| {
                candle
                    .time_key
                    .split_once(' ')
                    .map(|(date, _)| date.to_string())
            });
            (
                crate::daemon::rs_cache_readiness::assess_k1m_cache(
                    security,
                    candles,
                    session.clone(),
                ),
                latest_date,
            )
        };
        tracing::debug!(
            security = %crate::api::helpers::format_symbol(security),
            opend_market_state = ?market_state.as_ref().map(|state| &state.state),
            eastern_date = %context.date,
            eastern_time = %context.time,
            boundary_bucket = ?context.boundary,
            active_window = context.potentially_active(),
            ?session,
            cached_latest_date = ?cached_latest_date,
            ?readiness,
            reason = readiness_reason(&readiness),
            "RS K_1M cache readiness assessed"
        );
        if matches!(
            readiness,
            crate::daemon::rs_cache_readiness::K1mCacheReadiness::Ready { .. }
        ) {
            return RelativeStrengthKlineInitStatus::AlreadyReady;
        }
        match self
            .client
            .get_candles(security.clone(), KlinePeriod::Min1, 391)
            .await
        {
            Ok(result) => {
                tracing::info!(
                    security = %crate::api::helpers::format_symbol(security),
                    requested_count = 391,
                    returned_count = result.candles.len(),
                    earliest = result.candles.first().map(|c| c.time.as_str()),
                    latest = result.candles.last().map(|c| c.time.as_str()),
                    "Qot_GetKL K_1M response received"
                );
                self.seed_relative_strength_k1m(security, result).await
            }
            Err(err) => RelativeStrengthKlineInitStatus::GetKlFailed(err.to_string()),
        }
    }

    async fn seed_relative_strength_k1m(
        &self,
        security: &Security,
        result: GetCandlesResult,
    ) -> RelativeStrengthKlineInitStatus {
        if &result.security != security {
            return RelativeStrengthKlineInitStatus::SecurityMismatch;
        }
        if result.period != KlinePeriod::Min1 {
            return RelativeStrengthKlineInitStatus::IntervalMismatch;
        }
        let normalized = result
            .candles
            .iter()
            .map(|candle| {
                crate::daemon::kline_cache::normalize_candle(
                    security,
                    KlinePeriod::Min1,
                    candle,
                    result.update_time.clone(),
                )
            })
            .collect::<Option<Vec<_>>>();
        let Some(normalized) = normalized else {
            return RelativeStrengthKlineInitStatus::MalformedResponse;
        };
        let mut inner = self.inner.lock().await;
        inner
            .kline_cache
            .seed(security.clone(), KlinePeriod::Min1, normalized);
        inner
            .candles_cache
            .insert((security.clone(), KlinePeriod::Min1), result);
        RelativeStrengthKlineInitStatus::SubscribedAndSeeded
    }
}

fn readiness_reason(
    readiness: &crate::daemon::rs_cache_readiness::K1mCacheReadiness,
) -> &'static str {
    use crate::daemon::rs_cache_readiness::K1mCacheReadiness;
    match readiness {
        K1mCacheReadiness::Ready { .. } => "cache is structurally valid and session-fresh",
        K1mCacheReadiness::Empty => "cache is empty",
        K1mCacheReadiness::Incomplete => "cache is incomplete or unordered",
        K1mCacheReadiness::MissingOpen => "official-open boundary is missing or invalid",
        K1mCacheReadiness::StaleForActiveSession => {
            "cached date is stale while session may be active"
        }
        K1mCacheReadiness::DateMisaligned => "cached dates are misaligned",
        K1mCacheReadiness::Invalid => "cache contains invalid identity or OHLC",
    }
}

fn map_init_status(status: &RelativeStrengthKlineInitStatus) -> KlineHistoryStatus {
    match status {
        RelativeStrengthKlineInitStatus::SubscribedAndSeeded => KlineHistoryStatus::Ready,
        RelativeStrengthKlineInitStatus::AlreadyReady => KlineHistoryStatus::AlreadyReady,
        RelativeStrengthKlineInitStatus::SubscriptionFailed => {
            KlineHistoryStatus::SubscriptionFailed
        }
        RelativeStrengthKlineInitStatus::GetKlFailed(_) => KlineHistoryStatus::GetKlFailed,
        RelativeStrengthKlineInitStatus::MalformedResponse => KlineHistoryStatus::MalformedResponse,
        RelativeStrengthKlineInitStatus::SecurityMismatch => KlineHistoryStatus::SecurityMismatch,
        RelativeStrengthKlineInitStatus::IntervalMismatch => KlineHistoryStatus::IntervalMismatch,
    }
}

impl From<&crate::daemon::kline_cache::KlineCandle> for moo_daemon_models::KlineCandleView {
    fn from(candle: &crate::daemon::kline_cache::KlineCandle) -> Self {
        Self {
            security: candle.security.clone(),
            period: candle.interval,
            time_key: candle.time_key.clone(),
            open: candle.open,
            high: candle.high,
            low: candle.low,
            close: candle.close,
            volume: candle.volume,
            turnover: candle.turnover,
            is_blank: candle.is_blank,
            update_time: candle.update_time.clone(),
        }
    }
}

fn is_ready(status: &RelativeStrengthKlineInitStatus) -> bool {
    matches!(
        status,
        RelativeStrengthKlineInitStatus::SubscribedAndSeeded
            | RelativeStrengthKlineInitStatus::AlreadyReady
    )
}
