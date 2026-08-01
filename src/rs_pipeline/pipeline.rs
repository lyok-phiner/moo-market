use moo_domain::{calculate_rs1m, MinuteIndex, RS1mSample, RS1mSampleStatus, Symbol, UtcMillis};

use crate::session_cache_query::SessionCacheReader;

/// Outcome of a single symbol's pipeline calculation for one session.
#[derive(Debug, Clone, PartialEq)]
pub struct RSCalculationOutcome {
    pub symbol: Symbol,
    pub benchmark: Symbol,
    pub samples: Vec<RS1mSample>,
    pub missing_minutes: u32,
}

/// Pipeline that reads bars from SessionCache, resolves benchmarks,
/// and produces RS1mSample values using the stateless calculator.
///
/// The calculator remains stateless. SessionCache is read-only.
/// Benchmark resolution is done externally and passed in.
#[derive(Debug, Clone)]
pub struct RSCalculationPipeline;

impl RSCalculationPipeline {
    /// Compute RS1m for a single tracked symbol across all 390 session minutes.
    ///
    /// # Arguments
    /// * `cache` - read-only session cache
    /// * `tracked` - the symbol being tracked
    /// * `benchmark` - the resolved benchmark symbol
    ///
    /// Returns a vector of RS1mSample values, one per minute where both bars exist.
    pub fn compute_for_symbol(
        &self,
        cache: &impl SessionCacheReader,
        tracked: &Symbol,
        benchmark: &Symbol,
    ) -> RSCalculationOutcome {
        let mut samples = Vec::new();
        let mut missing_minutes = 0;

        for raw in 0..390u16 {
            let Ok(minute) = MinuteIndex::try_new(raw) else {
                continue;
            };

            match (
                cache.get_bar(tracked, minute),
                cache.get_bar(benchmark, minute),
            ) {
                (Some(tracked_bar), Some(benchmark_bar)) => {
                    match calculate_rs1m(tracked_bar, benchmark_bar) {
                        Ok(sample) => samples.push(sample),
                        Err(_) => {
                            // If calculation fails, push a missing status
                            let ts = minute_ts(cache, minute);
                            samples.push(RS1mSample {
                                symbol: tracked.clone(),
                                benchmark: benchmark.clone(),
                                minute_ts: ts,
                                value: None,
                                symbol_return: None,
                                benchmark_return: None,
                                status: RS1mSampleStatus::InvalidTrackedBar,
                                quality: Default::default(),
                            });
                            missing_minutes += 1;
                        }
                    }
                }
                (Some(_), None) => {
                    let ts = minute_ts(cache, minute);
                    samples.push(RS1mSample {
                        symbol: tracked.clone(),
                        benchmark: benchmark.clone(),
                        minute_ts: ts,
                        value: None,
                        symbol_return: None,
                        benchmark_return: None,
                        status: RS1mSampleStatus::MissingBenchmarkBar,
                        quality: Default::default(),
                    });
                    missing_minutes += 1;
                }
                (None, Some(_)) => {
                    let ts = minute_ts(cache, minute);
                    samples.push(RS1mSample {
                        symbol: tracked.clone(),
                        benchmark: benchmark.clone(),
                        minute_ts: ts,
                        value: None,
                        symbol_return: None,
                        benchmark_return: None,
                        status: RS1mSampleStatus::MissingTrackedBar,
                        quality: Default::default(),
                    });
                    missing_minutes += 1;
                }
                (None, None) => {
                    let ts = minute_ts(cache, minute);
                    samples.push(RS1mSample {
                        symbol: tracked.clone(),
                        benchmark: benchmark.clone(),
                        minute_ts: ts,
                        value: None,
                        symbol_return: None,
                        benchmark_return: None,
                        status: RS1mSampleStatus::MissingBothBars,
                        quality: Default::default(),
                    });
                    missing_minutes += 1;
                }
            }
        }

        RSCalculationOutcome {
            symbol: tracked.clone(),
            benchmark: benchmark.clone(),
            samples,
            missing_minutes,
        }
    }

    /// Compute RS1m for multiple tracked symbols against their resolved benchmarks.
    pub fn compute_for_symbols(
        &self,
        cache: &impl SessionCacheReader,
        pairs: &[(Symbol, Symbol)],
    ) -> Vec<RSCalculationOutcome> {
        pairs
            .iter()
            .map(|(tracked, benchmark)| self.compute_for_symbol(cache, tracked, benchmark))
            .collect()
    }
}

/// Helper to derive a minute timestamp from cache session context.
fn minute_ts(cache: &impl SessionCacheReader, minute: MinuteIndex) -> UtcMillis {
    let sid = cache.session_id();
    sid.timestamp_for_index(minute)
}

#[cfg(test)]
mod tests {
    use super::*;
    use moo_domain::{MarketDate, OneMinuteBar, SessionCache, SessionId};

    fn setup_cache() -> SessionCache {
        let sid = SessionId::new(MarketDate::new(2024, 1, 2));
        let mut cache = SessionCache::new(sid);

        let aapl = Symbol::parse("AAPL").unwrap();
        let qqq = Symbol::parse("QQQ").unwrap();

        // Insert bars at minute 0 and 1 for both symbols
        for idx in 0..2u16 {
            let minute = MinuteIndex::try_new(idx).unwrap();
            let ts = sid.timestamp_for_index(minute);

            let bar = OneMinuteBar::try_new(
                aapl.clone(),
                ts,
                "2024-01-02",
                100.0 + idx as f64,
                101.0 + idx as f64,
                99.0 + idx as f64,
                100.5 + idx as f64,
                100,
            )
            .unwrap();
            cache.insert_bar(bar).ok();

            let bar = OneMinuteBar::try_new(
                qqq.clone(),
                ts,
                "2024-01-02",
                200.0 + idx as f64,
                201.0 + idx as f64,
                199.0 + idx as f64,
                200.5 + idx as f64,
                100,
            )
            .unwrap();
            cache.insert_bar(bar).ok();
        }

        cache
    }

    #[test]
    fn single_symbol_computation() {
        let cache = setup_cache();
        let tracked = Symbol::parse("AAPL").unwrap();
        let benchmark = Symbol::parse("QQQ").unwrap();

        let pipeline = RSCalculationPipeline;
        let outcome = pipeline.compute_for_symbol(&cache, &tracked, &benchmark);

        assert_eq!(outcome.symbol.as_str(), "AAPL");
        assert_eq!(outcome.benchmark.as_str(), "QQQ");
        // Only minutes 0 and 1 have data, so 2 valid + 388 missing
        let valid = outcome
            .samples
            .iter()
            .filter(|s| s.status == RS1mSampleStatus::Valid)
            .count();
        let missing = outcome
            .samples
            .iter()
            .filter(|s| s.status == RS1mSampleStatus::MissingBothBars)
            .count();
        assert_eq!(valid, 2);
        assert_eq!(missing, 388);
        assert_eq!(outcome.missing_minutes, 388);
    }

    #[test]
    fn multiple_symbols_computation() {
        let cache = setup_cache();
        let pairs = vec![
            (
                Symbol::parse("AAPL").unwrap(),
                Symbol::parse("QQQ").unwrap(),
            ),
            (
                Symbol::parse("QQQ").unwrap(),
                Symbol::parse("AAPL").unwrap(),
            ),
        ];

        let pipeline = RSCalculationPipeline;
        let outcomes = pipeline.compute_for_symbols(&cache, &pairs);

        assert_eq!(outcomes.len(), 2);
        assert_eq!(outcomes[0].symbol.as_str(), "AAPL");
        assert_eq!(outcomes[1].symbol.as_str(), "QQQ");
        // Each should have 2 valid samples
        assert_eq!(
            outcomes[0]
                .samples
                .iter()
                .filter(|s| s.status == RS1mSampleStatus::Valid)
                .count(),
            2
        );
        assert_eq!(
            outcomes[1]
                .samples
                .iter()
                .filter(|s| s.status == RS1mSampleStatus::Valid)
                .count(),
            2
        );
    }

    #[test]
    fn missing_benchmark_sets_correct_status() {
        let cache = setup_cache();
        let tracked = Symbol::parse("AAPL").unwrap();
        let unknown = Symbol::parse("UNKNOWN").unwrap();

        let pipeline = RSCalculationPipeline;
        let outcome = pipeline.compute_for_symbol(&cache, &tracked, &unknown);

        let missing_bench: Vec<_> = outcome
            .samples
            .iter()
            .filter(|s| s.status == RS1mSampleStatus::MissingBenchmarkBar)
            .collect();
        assert!(missing_bench.len() >= 2); // Our cache has AAPL but not UNKNOWN
    }

    #[test]
    fn missing_tracked_sets_correct_status() {
        let cache = setup_cache();
        let unknown = Symbol::parse("UNKNOWN").unwrap();
        let benchmark = Symbol::parse("QQQ").unwrap();

        let pipeline = RSCalculationPipeline;
        let outcome = pipeline.compute_for_symbol(&cache, &unknown, &benchmark);

        let missing_tracked: Vec<_> = outcome
            .samples
            .iter()
            .filter(|s| s.status == RS1mSampleStatus::MissingTrackedBar)
            .collect();
        // QQQ has 2 bars (minutes 0,1) but UNKNOWN has none
        assert_eq!(missing_tracked.len(), 2);
        // Remaining 388 minutes have neither bar = MissingBothBars
        let missing_both = outcome
            .samples
            .iter()
            .filter(|s| s.status == RS1mSampleStatus::MissingBothBars)
            .count();
        assert_eq!(missing_both, 388);
    }

    #[test]
    fn deterministic_output() {
        let cache = setup_cache();
        let tracked = Symbol::parse("AAPL").unwrap();
        let benchmark = Symbol::parse("QQQ").unwrap();

        let pipeline1 = RSCalculationPipeline;
        let pipeline2 = RSCalculationPipeline;

        let outcome1 = pipeline1.compute_for_symbol(&cache, &tracked, &benchmark);
        let outcome2 = pipeline2.compute_for_symbol(&cache, &tracked, &benchmark);

        assert_eq!(outcome1.samples.len(), outcome2.samples.len());
        for (a, b) in outcome1.samples.iter().zip(outcome2.samples.iter()) {
            assert_eq!(a.status, b.status);
            if a.status == RS1mSampleStatus::Valid {
                assert_eq!(a.value, b.value);
            }
        }
    }

    #[test]
    fn valid_sample_has_finite_value() {
        let cache = setup_cache();
        let tracked = Symbol::parse("AAPL").unwrap();
        let benchmark = Symbol::parse("QQQ").unwrap();

        let pipeline = RSCalculationPipeline;
        let outcome = pipeline.compute_for_symbol(&cache, &tracked, &benchmark);

        for sample in outcome
            .samples
            .iter()
            .filter(|s| s.status == RS1mSampleStatus::Valid)
        {
            assert!(sample.value.is_some());
            assert!(sample.value.unwrap().as_decimal().is_finite());
            assert!(sample.symbol_return.is_some());
            assert!(sample.benchmark_return.is_some());
        }
    }
}
