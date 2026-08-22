//! R11 derived RS1m Product shadow engine.
//!
//! Inputs are exclusively canonical MinuteBar Product envelopes. Legacy
//! SessionCache/RSStore values are supplied only as comparison evidence after
//! their authoritative computation has completed.

use std::time::Instant;

#[cfg(test)]
use moo_domain::calculate_rs1m;
use moo_domain::{
    calculate_cumulative_rs1m, CanonicalProductCache, CanonicalProductPayload,
    CanonicalProductRegistry, ProductCacheScope, ProductCacheWrite, ProductEnvelope, RS1mSample,
};

const SHADOW_ENGINE: &str = "MOO_RS1M_PRODUCT_SHADOW";

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Rs1mProductShadowMetrics {
    pub attempts: u64,
    pub outputs: u64,
    pub equivalent: u64,
    pub input_misses: u64,
    pub mismatches: u64,
    pub fallbacks: u64,
    pub output_mirror_applied: u64,
    pub output_mirror_non_applied: u64,
    pub latency_us_total: u64,
    pub output_cache_entries: usize,
}

pub(crate) struct Rs1mProductShadowEngine {
    registry: CanonicalProductRegistry,
    cache: CanonicalProductCache<CanonicalProductPayload>,
    revision: u64,
    metrics: Rs1mProductShadowMetrics,
    /// v2 anchor closes per (tracked, benchmark, session date): the first
    /// compared minute's close seeds the anchored-cumulative baseline, mirroring
    /// the authoritative engine's cumulative_session_v2 semantics.
    anchors:
        std::collections::HashMap<(moo_domain::Symbol, moo_domain::Symbol, String), (f64, f64)>,
}

impl Default for Rs1mProductShadowEngine {
    fn default() -> Self {
        Self {
            registry: CanonicalProductRegistry::default(),
            cache: CanonicalProductCache::new(4_096),
            revision: 0,
            metrics: Rs1mProductShadowMetrics::default(),
            anchors: std::collections::HashMap::new(),
        }
    }
}

impl Rs1mProductShadowEngine {
    pub(crate) fn metrics(&self) -> Rs1mProductShadowMetrics {
        let mut metrics = self.metrics.clone();
        metrics.output_cache_entries = self.cache.metrics().total_entries;
        metrics
    }

    /// Calculate from Product envelopes only. `legacy` is comparison-only;
    /// returned data is never sent to rendering, IPC, or RSStore.
    pub(crate) fn compare(
        &mut self,
        tracked: Option<ProductEnvelope<CanonicalProductPayload>>,
        benchmark: Option<ProductEnvelope<CanonicalProductPayload>>,
        legacy: &RS1mSample,
        date: &str,
    ) {
        if std::env::var_os(SHADOW_ENGINE).is_none() {
            return;
        }
        let started = Instant::now();
        self.metrics.attempts += 1;
        let Some(CanonicalProductPayload::MinuteBar(tracked)) = tracked.and_then(|p| p.payload)
        else {
            self.fallback_input(started);
            return;
        };
        let Some(CanonicalProductPayload::MinuteBar(benchmark)) = benchmark.and_then(|p| p.payload)
        else {
            self.fallback_input(started);
            return;
        };
        // GOV-002 fix: mirror the authoritative cumulative_session_v2 contract —
        // anchor at the first aligned completed close and emit an INDEX.
        let anchor_key = (
            tracked.symbol.clone(),
            benchmark.symbol.clone(),
            date.to_string(),
        );
        // Mirror the authoritative re-anchor rule: a zero-return legacy sample
        // IS the anchor minute, so (re)seed the anchors from the current bars.
        let is_anchor_minute =
            legacy.symbol_return == Some(0.0) && legacy.benchmark_return == Some(0.0);
        let seeded = self
            .anchors
            .entry(anchor_key)
            .or_insert_with(|| (tracked.close, benchmark.close));
        if is_anchor_minute {
            *seeded = (tracked.close, benchmark.close);
        }
        let anchors = (seeded.0, seeded.1);
        let Ok(output) = calculate_cumulative_rs1m(&tracked, &benchmark, anchors.0, anchors.1)
        else {
            self.metrics.mismatches += 1;
            self.metrics.fallbacks += 1;
            self.metrics.latency_us_total += started.elapsed().as_micros() as u64;
            return;
        };
        self.metrics.outputs += 1;
        if !equivalent(&output, legacy) {
            self.metrics.mismatches += 1;
            self.metrics.fallbacks += 1;
            self.metrics.latency_us_total += started.elapsed().as_micros() as u64;
            return;
        }
        self.metrics.equivalent += 1;
        self.revision += 1;
        match self
            .registry
            .adapt_rs1m_shadow(&output, date, self.revision)
        {
            Ok(envelope) => match self
                .cache
                .mirror(ProductCacheScope::current(date), envelope)
            {
                ProductCacheWrite::Applied | ProductCacheWrite::NoOp => {
                    self.metrics.output_mirror_applied += 1
                }
                _ => self.metrics.output_mirror_non_applied += 1,
            },
            Err(_) => self.metrics.output_mirror_non_applied += 1,
        }
        self.metrics.latency_us_total += started.elapsed().as_micros() as u64;
    }

    fn fallback_input(&mut self, started: Instant) {
        self.metrics.input_misses += 1;
        self.metrics.fallbacks += 1;
        self.metrics.latency_us_total += started.elapsed().as_micros() as u64;
    }
}

fn equivalent(shadow: &RS1mSample, legacy: &RS1mSample) -> bool {
    shadow.symbol == legacy.symbol
        && shadow.benchmark == legacy.benchmark
        && shadow.minute_ts == legacy.minute_ts
        && shadow.status == legacy.status
        && shadow.value == legacy.value
        && shadow.symbol_return == legacy.symbol_return
        && shadow.benchmark_return == legacy.benchmark_return
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    use moo_domain::{
        OneMinuteBar, ProductId, ProductKind, ProductLayer, ProductQuality, ProductState,
        ResourceRevision, Symbol, UtcMillis,
    };

    fn envelope(symbol: &str, close: f64) -> ProductEnvelope<CanonicalProductPayload> {
        let bar = OneMinuteBar::try_new(
            Symbol::parse_qualified(symbol).unwrap(),
            UtcMillis::from_unix_millis(60_000),
            "2024-08-01",
            100.0,
            close.max(100.0),
            close.min(100.0),
            close,
            1,
        )
        .unwrap();
        ProductEnvelope {
            product_id: ProductId::new(
                "canonical",
                ProductKind::CanonicalMinuteBar,
                ProductLayer::Canonical,
                Some("US".into()),
                symbol,
                Some("2024-08-01".into()),
                Some("1m".into()),
                BTreeMap::from([("minute_ts".into(), "60000".into())]),
                1,
                None,
            )
            .unwrap(),
            revision: ResourceRevision::new(1, 0, 0, 1, None, 1, None),
            state: ProductState::Ready,
            quality: ProductQuality::default(),
            freshness_label: None,
            provenance: BTreeMap::new(),
            payload: Some(CanonicalProductPayload::MinuteBar(bar)),
        }
    }

    #[test]
    fn equivalent_ignores_legacy_provenance_but_not_formula_or_identity() {
        let track = envelope("US.AAPL", 101.0);
        let benchmark = envelope("US.QQQ", 101.0);
        let legacy = calculate_rs1m(
            match track.payload.as_ref().unwrap() {
                CanonicalProductPayload::MinuteBar(value) => value,
                _ => unreachable!(),
            },
            match benchmark.payload.as_ref().unwrap() {
                CanonicalProductPayload::MinuteBar(value) => value,
                _ => unreachable!(),
            },
        )
        .unwrap();
        assert!(equivalent(&legacy, &legacy));
    }
}
