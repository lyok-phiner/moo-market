//! Opt-in 000R.4 Product Cache validation mirror.
//!
//! This module is intentionally isolated from the legacy timeline writer so
//! line-capped production ownership remains intact. It never serves runtime
//! reads or changes legacy cache authority.

use std::time::Instant;

use super::{service_core::Inner, DaemonService};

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

/// Perform an R8 shadow lookup only when explicitly enabled. The legacy
/// snapshot is passed by reference and is always returned by its caller;
/// Product cache content is diagnostic evidence, never a runtime source.
pub(super) fn shadow_compare_timeline_if_enabled(
    inner: &mut Inner,
    key: &crate::TimelineDatasetKey,
    legacy: Option<&crate::TimelineSnapshot>,
) {
    if std::env::var_os("MOO_PRODUCT_CACHE_SHADOW_READ").is_none() {
        return;
    }
    let started = Instant::now();
    inner.stats.product_cache_shadow_reads += 1;
    let scope = moo_domain::ProductCacheScope::current(key.requested_trading_date.clone());
    let product_id = timeline_product_id(key);
    let shadow = inner.product_timeline_cache.get(scope, &product_id);
    match (legacy, shadow.and_then(|entry| entry.payload.as_ref())) {
        (Some(legacy), Some(moo_domain::CanonicalProductPayload::Timeline(dataset)))
            if dataset.key == *key
                && dataset.generation == legacy.generation
                && dataset.revision == legacy.revision
                && dataset.points == legacy.points =>
        {
            inner.stats.product_cache_shadow_equivalent += 1;
        }
        (_, None) => inner.stats.product_cache_shadow_misses += 1,
        _ => inner.stats.product_cache_shadow_mismatches += 1,
    }
    inner.stats.product_cache_shadow_latency_us_total += started.elapsed().as_micros() as u64;
}

/// Read legacy timeline state and compare it to the Product mirror. This is
/// a diagnostic-only side effect; callers always return their legacy result.
pub(super) async fn shadow_compare_legacy_timeline_view(
    service: &DaemonService,
    security: &crate::Security,
) {
    if std::env::var_os("MOO_PRODUCT_CACHE_SHADOW_READ").is_none() {
        return;
    }
    let mut inner = service.inner.lock().await;
    let snapshot = inner
        .timeline_repository
        .iter()
        .find(|(key, _)| key.symbol == *security)
        .and_then(|(key, _)| inner.timeline_repository.snapshot(key));
    let key = inner
        .timeline_repository
        .iter()
        .find(|(key, _)| key.symbol == *security)
        .map(|(key, _)| key.clone());
    if let Some(key) = key {
        shadow_compare_timeline_if_enabled(&mut inner, &key, snapshot.as_ref());
    }
}

fn timeline_product_id(key: &crate::TimelineDatasetKey) -> moo_domain::ProductId {
    let market = match &key.symbol.market {
        crate::Market::Us => "US",
        crate::Market::Hk => "HK",
        crate::Market::Cn => "CN",
        crate::Market::Unknown(value) => value,
    };
    moo_domain::ProductId::new(
        "canonical",
        moo_domain::ProductKind::CanonicalTimeline,
        moo_domain::ProductLayer::Canonical,
        Some(market.to_string()),
        crate::api::helpers::format_symbol(&key.symbol),
        Some(key.requested_trading_date.clone()),
        Some("1m".into()),
        std::collections::BTreeMap::from([("session".into(), "regular".into())]),
        1,
        None,
    )
    .expect("canonical timeline ProductId construction")
}
