use crate::{
    api::{GetCandlesResult, KlinePeriod, MarketDataFeed, Security},
    daemon::feed_lease::FeedLeaseOwner,
};

use super::DaemonService;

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

    /// Acquire each RelativeStrength lease, subscribe K_1M, then seed via GetKL(390).
    pub async fn ensure_relative_strength_k1m(
        &self,
        symbols: &[Security],
    ) -> Vec<RelativeStrengthKlineInitResult> {
        let mut results = Vec::with_capacity(symbols.len());
        for security in symbols {
            results.push(RelativeStrengthKlineInitResult {
                security: security.clone(),
                status: self.ensure_relative_strength_security(security).await,
            });
        }
        results
    }

    async fn ensure_relative_strength_security(
        &self,
        security: &Security,
    ) -> RelativeStrengthKlineInitStatus {
        let feed = MarketDataFeed::Kline {
            period: KlinePeriod::Min1,
        };
        self.inner.lock().await.feed_leases.ensure(
            FeedLeaseOwner::RelativeStrength,
            security.clone(),
            feed,
        );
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
        let today = crate::daemon::runtime_policy::today_date_string();
        if self
            .inner
            .lock()
            .await
            .kline_cache
            .has_date(security, KlinePeriod::Min1, &today)
        {
            return RelativeStrengthKlineInitStatus::AlreadyReady;
        }
        match self
            .client
            .get_candles(security.clone(), KlinePeriod::Min1, 390)
            .await
        {
            Ok(result) => self.seed_relative_strength_k1m(security, result).await,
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
