//! Opt-in 000R.4 Product Cache validation mirror.
//!
//! This module is intentionally isolated from the legacy timeline writer so
//! line-capped production ownership remains intact. It never serves runtime
//! reads or changes legacy cache authority.

use super::service_core::Inner;

pub(super) fn mirror_timeline_if_enabled(
    inner: &mut Inner,
    dataset: &moo_domain::TimelineDataset,
    generation: u64,
) {
    if std::env::var_os("MOO_PRODUCT_CACHE_DUAL_RUN").is_none() {
        return;
    }
    match inner
        .product_timeline_registry
        .adapt_timeline(dataset, generation)
    {
        Ok(envelope) => {
            let scope =
                moo_domain::ProductCacheScope::current(dataset.key.requested_trading_date.clone());
            match inner.product_timeline_cache.mirror(scope, envelope) {
                moo_domain::ProductCacheWrite::Applied => {
                    inner.stats.product_cache_mirror_applied += 1;
                }
                _ => inner.stats.product_cache_mirror_non_applied += 1,
            }
        }
        Err(error) => {
            inner.stats.product_cache_mirror_non_applied += 1;
            tracing::warn!(?error, "Product Cache dual-run timeline mirror rejected");
        }
    }
}
