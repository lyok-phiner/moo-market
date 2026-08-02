//! R10 Canonical MinuteBar Product mirror and strict read-owner pilot.
//!
//! `SessionCache` remains the legacy authority. This component only mirrors an
//! already-validated completed bar. Its owner result is usable solely after an
//! exact equality fence; all misses/mismatches return the legacy bar.

use std::{collections::BTreeMap, time::Instant};

use moo_domain::{
    CanonicalProductCache, CanonicalProductPayload, CanonicalProductRegistry, OneMinuteBar,
    ProductCacheScope, ProductCacheWrite, ProductId,
};

const DUAL_RUN: &str = "MOO_CANONICAL_MINUTEBAR_DUAL_RUN";
const SHADOW_READ: &str = "MOO_CANONICAL_MINUTEBAR_SHADOW_READ";
const READ_OWNER: &str = "MOO_CANONICAL_MINUTEBAR_READ_OWNER_PILOT";

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MinuteBarProductMetrics {
    pub mirror_applied: u64,
    pub mirror_non_applied: u64,
    pub shadow_reads: u64,
    pub shadow_equivalent: u64,
    pub shadow_misses: u64,
    pub shadow_mismatches: u64,
    pub shadow_latency_us_total: u64,
    pub read_owner_attempts: u64,
    pub read_owner_hits: u64,
    pub read_owner_fallbacks: u64,
    pub read_owner_mismatches: u64,
    pub read_owner_latency_us_total: u64,
    pub cache_current_entries: usize,
    pub cache_latest_completed_entries: usize,
    pub cache_total_entries: usize,
}

pub(crate) struct MinuteBarProductMirror {
    registry: CanonicalProductRegistry,
    cache: CanonicalProductCache<CanonicalProductPayload>,
    legacy: BTreeMap<ProductId, OneMinuteBar>,
    current_products: BTreeMap<
        (moo_domain::Symbol, String, i64),
        moo_domain::ProductEnvelope<CanonicalProductPayload>,
    >,
    revision: u64,
    metrics: MinuteBarProductMetrics,
}

impl Default for MinuteBarProductMirror {
    fn default() -> Self {
        Self {
            registry: CanonicalProductRegistry::default(),
            cache: CanonicalProductCache::new(4_096),
            legacy: BTreeMap::new(),
            current_products: BTreeMap::new(),
            revision: 0,
            metrics: MinuteBarProductMetrics::default(),
        }
    }
}

impl MinuteBarProductMirror {
    pub(crate) fn metrics(&self) -> MinuteBarProductMetrics {
        let mut metrics = self.metrics.clone();
        let cache = self.cache.metrics();
        metrics.cache_current_entries = cache.current_entries;
        metrics.cache_latest_completed_entries = cache.latest_completed_entries;
        metrics.cache_total_entries = cache.total_entries;
        metrics
    }

    /// Observe a completed legacy bar. The returned value is either the exact
    /// equal Product payload (R10 pilot only) or the original legacy bar.
    pub(crate) fn observe(&mut self, legacy: OneMinuteBar) -> OneMinuteBar {
        let date = legacy.session_id.clone();
        let revision = self.next_revision();
        let envelope = match self.registry.adapt_minute_bar(&legacy, &date, 1, revision) {
            Ok(value) => value,
            Err(_) => return legacy,
        };
        let product_id = envelope.product_id.clone();
        self.legacy.insert(product_id.clone(), legacy.clone());
        if std::env::var_os(DUAL_RUN).is_some() {
            self.current_products.insert(
                (
                    legacy.symbol.clone(),
                    date.clone(),
                    legacy.minute_ts.as_unix_millis(),
                ),
                envelope.clone(),
            );
            match self
                .cache
                .mirror(ProductCacheScope::current(date.clone()), envelope)
            {
                ProductCacheWrite::Applied | ProductCacheWrite::NoOp => {
                    self.metrics.mirror_applied += 1
                }
                _ => self.metrics.mirror_non_applied += 1,
            }
        }
        if std::env::var_os(SHADOW_READ).is_some() {
            self.shadow_compare(&date, &product_id, &legacy);
        }
        if std::env::var_os(READ_OWNER).is_some() {
            return self.read_owner(&date, &product_id, legacy);
        }
        legacy
    }

    /// Copy current legacy-equivalent entries to date-isolated latest-completed
    /// slots. It is called only at a session transition and never changes
    /// `SessionCache` or RS1m ownership.
    pub(crate) fn complete_session(&mut self, date: &str) {
        if std::env::var_os(DUAL_RUN).is_none() {
            return;
        }
        let completed: Vec<OneMinuteBar> = self
            .legacy
            .values()
            .filter(|bar| bar.session_id == date)
            .cloned()
            .collect();
        for bar in completed {
            let revision = self.next_revision();
            if let Ok(envelope) = self.registry.adapt_minute_bar(&bar, date, 1, revision) {
                match self
                    .cache
                    .mirror(ProductCacheScope::latest_completed(date), envelope)
                {
                    ProductCacheWrite::Applied | ProductCacheWrite::NoOp => {
                        self.metrics.mirror_applied += 1
                    }
                    _ => self.metrics.mirror_non_applied += 1,
                }
            }
        }
        // The ledger is only needed to promote the active session. Historical
        // Product entries remain bounded by CanonicalProductCache slots.
        self.legacy.retain(|_, bar| bar.session_id != date);
        self.current_products
            .retain(|(_, session, _), _| session != date);
    }

    /// Return only the canonical Product envelope, never the legacy bar.
    pub(crate) fn current_product(
        &self,
        symbol: &moo_domain::Symbol,
        session_id: &str,
        minute_ts: moo_domain::UtcMillis,
    ) -> Option<moo_domain::ProductEnvelope<CanonicalProductPayload>> {
        self.current_products
            .get(&(
                symbol.clone(),
                session_id.to_string(),
                minute_ts.as_unix_millis(),
            ))
            .cloned()
    }

    fn next_revision(&mut self) -> u64 {
        self.revision += 1;
        self.revision
    }

    fn shadow_compare(&mut self, date: &str, id: &ProductId, legacy: &OneMinuteBar) {
        let started = Instant::now();
        self.metrics.shadow_reads += 1;
        match self
            .cache
            .get(ProductCacheScope::current(date), id)
            .and_then(|e| e.payload.as_ref())
        {
            Some(CanonicalProductPayload::MinuteBar(product)) if product == legacy => {
                self.metrics.shadow_equivalent += 1
            }
            None => self.metrics.shadow_misses += 1,
            _ => self.metrics.shadow_mismatches += 1,
        }
        self.metrics.shadow_latency_us_total += started.elapsed().as_micros() as u64;
    }

    fn read_owner(&mut self, date: &str, id: &ProductId, legacy: OneMinuteBar) -> OneMinuteBar {
        let started = Instant::now();
        self.metrics.read_owner_attempts += 1;
        let result = match self
            .cache
            .get(ProductCacheScope::current(date), id)
            .and_then(|e| e.payload.as_ref())
        {
            Some(CanonicalProductPayload::MinuteBar(product)) if product == &legacy => {
                self.metrics.read_owner_hits += 1;
                product.clone()
            }
            None => {
                self.metrics.read_owner_fallbacks += 1;
                legacy
            }
            _ => {
                self.metrics.read_owner_fallbacks += 1;
                self.metrics.read_owner_mismatches += 1;
                legacy
            }
        };
        self.metrics.read_owner_latency_us_total += started.elapsed().as_micros() as u64;
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moo_domain::{Symbol, UtcMillis};

    fn bar(close: f64) -> OneMinuteBar {
        OneMinuteBar::try_new(
            Symbol::parse_qualified("US.AAPL").unwrap(),
            UtcMillis::from_unix_millis(1_722_799_980_000),
            "2024-08-01",
            100.0,
            101.0,
            99.0,
            close,
            10,
        )
        .unwrap()
    }

    #[test]
    fn canonical_identity_is_date_and_minute_isolated() {
        let mut registry = CanonicalProductRegistry::default();
        let first = registry
            .adapt_minute_bar(&bar(100.5), "2024-08-01", 1, 1)
            .unwrap();
        let second = registry
            .adapt_minute_bar(&bar(100.6), "2024-08-01", 1, 2)
            .unwrap();
        assert_eq!(first.product_id, second.product_id);
        assert_ne!(first.payload, second.payload);
        assert_eq!(
            first.product_id.represented_date.as_deref(),
            Some("2024-08-01")
        );
    }
}
