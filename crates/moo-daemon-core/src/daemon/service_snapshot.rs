use crate::daemon::snapshot_query::{fetch_misses, split_cache_hits};
use moo::{
    api::{BasicQuote, GetSnapshotResult, Security},
    MooError,
};

use super::DaemonService;

impl moo_market_data_service::ResidentManifestCapability for DaemonService {
    fn resident_manifest_snapshot(
        &self,
        after_sequence: Option<u64>,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = (
                        moo_domain::ResidentManifest<moo_domain::CanonicalProductPayload>,
                        u64,
                        moo_domain::ResidentReplay<moo_domain::CanonicalProductPayload>,
                    ),
                > + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            let inner = self.inner.lock().await;
            inner.market_data.resident_manifest_snapshot(after_sequence)
        })
    }
}

impl DaemonService {
    pub async fn resident_manifest_snapshot(
        &self,
        after_sequence: Option<u64>,
    ) -> (
        moo_domain::ResidentManifest<moo_domain::CanonicalProductPayload>,
        u64,
        moo_domain::ResidentReplay<moo_domain::CanonicalProductPayload>,
    ) {
        let inner = self.inner.lock().await;
        inner.market_data.resident_manifest_snapshot(after_sequence)
    }

    pub async fn snapshot(&self, security: &Security) -> Option<BasicQuote> {
        self.inner.lock().await.snapshots.get(security).cloned()
    }

    pub async fn update_snapshot(&self, quote: BasicQuote) {
        let mut inner = self.inner.lock().await;
        inner.snapshots.update(quote.clone());
        inner.market_data.mirror_quote(&quote);
    }

    pub async fn get_snapshot(
        &self,
        securities: Vec<Security>,
    ) -> Result<Vec<GetSnapshotResult>, MooError> {
        let (mut results, misses) = {
            let inner = self.inner.lock().await;
            split_cache_hits(&inner.snapshots, securities)
        };

        if !misses.is_empty() {
            self.inner.lock().await.stats.opend_get_basic_quote_requests += 1;
            results.extend(fetch_misses(self.client.as_ref(), misses).await?);
        }

        Ok(results)
    }
}
