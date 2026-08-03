use super::DaemonService;
use crate::daemon::FeedLeaseOwner;
use moo::{
    api::{MarketDataFeed, Security, SubType},
    MooError,
};

impl DaemonService {
    /// Acquire benchmark leases and issue one batch quote subscription/read.
    pub async fn ensure_symbol_feeds_batch(
        &self,
        owner: FeedLeaseOwner,
        securities: Vec<Security>,
        feeds: Vec<MarketDataFeed>,
    ) -> Result<(), MooError> {
        for security in &securities {
            Self::ensure_supported_watch_security(security)?;
        }
        let mut to_subscribe = Vec::new();
        {
            let mut inner = self.inner.lock().await;
            for security in &securities {
                for feed in &feeds {
                    let inserted = inner
                        .feed_leases
                        .ensure(owner, security.clone(), feed.clone());
                    if inserted
                        && *feed == MarketDataFeed::BasicQuote
                        && !inner.basic_quote_opend_subscribed.contains(security)
                    {
                        to_subscribe.push(security.clone());
                    }
                }
            }
        }
        if !to_subscribe.is_empty() {
            self.client
                .subscribe(to_subscribe.clone(), vec![SubType::Basic])
                .await?;
            let mut inner = self.inner.lock().await;
            for security in to_subscribe {
                inner.basic_quote_opend_subscribed.insert(security.clone());
                inner.basic_quote_subscribe_failed.remove(&security);
            }
            inner.stats.opend_subscribe_requests += 1;
            tracing::info!(
                benchmark_count = securities.len(),
                "ETF_BENCHMARK_DIAG stage=subscribe_batch"
            );
        }
        if !securities.is_empty() && feeds.contains(&MarketDataFeed::BasicQuote) {
            match self.client.get_basic_quote(securities.clone()).await {
                Ok(results) => {
                    let mut inner = self.inner.lock().await;
                    for result in results {
                        if let Some(quote) = result.quote {
                            inner.basic_quote_refresh_failed.remove(&quote.security);
                            inner.snapshots.update(quote);
                        }
                    }
                }
                Err(error) => {
                    tracing::warn!(benchmark_count = securities.len(), %error, "ETF_BENCHMARK_DIAG stage=batch_quote_failed")
                }
            }
        }
        Ok(())
    }
}
