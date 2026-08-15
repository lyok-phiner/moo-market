use moo_domain::{calculate_rs1m, MinuteIndex, RS1mSample, RS1mSampleStatus, Symbol, UtcMillis};

use crate::session_cache_query::SessionCacheReader;

/// Result of updating a single minute's RS1m sample.
#[derive(Debug, Clone, PartialEq)]
pub struct IncrementalUpdateResult {
    pub tracked: Symbol,
    pub benchmark: Symbol,
    pub minute: MinuteIndex,
    pub sample: RS1mSample,
    pub replaced: bool,
}

/// Legacy instantaneous per-bar RS1m update helper.
///
/// The active `RSPipelineRuntime` uses `RsEngine`'s session-anchored
/// cumulative state. This compatibility helper remains available for legacy
/// callers/tests and is not the active chart semantics.
/// Only the affected symbol/minute is recomputed; the calculator is stateless.
#[derive(Debug, Clone)]
pub struct IncrementalRSUpdatePipeline;

impl IncrementalRSUpdatePipeline {
    /// Compute or update the RS1m sample for a single tracked/benchmark/minute combination.
    ///
    /// Returns the computed sample and whether it replaced a previous one.
    pub fn update_minute(
        &self,
        cache: &impl SessionCacheReader,
        tracked: &Symbol,
        benchmark: &Symbol,
        minute: MinuteIndex,
    ) -> IncrementalUpdateResult {
        let sample = match (
            cache.get_bar(tracked, minute),
            cache.get_bar(benchmark, minute),
        ) {
            (Some(tracked_bar), Some(benchmark_bar)) => {
                match calculate_rs1m(tracked_bar, benchmark_bar) {
                    Ok(sample) => sample,
                    Err(_) => RS1mSample {
                        symbol: tracked.clone(),
                        benchmark: benchmark.clone(),
                        minute_ts: Self::minute_ts(cache, minute),
                        value: None,
                        symbol_return: None,
                        benchmark_return: None,
                        status: RS1mSampleStatus::InvalidTrackedBar,
                        quality: Default::default(),
                    },
                }
            }
            (Some(_), None) => RS1mSample {
                symbol: tracked.clone(),
                benchmark: benchmark.clone(),
                minute_ts: Self::minute_ts(cache, minute),
                value: None,
                symbol_return: None,
                benchmark_return: None,
                status: RS1mSampleStatus::MissingBenchmarkBar,
                quality: Default::default(),
            },
            (None, Some(_)) => RS1mSample {
                symbol: tracked.clone(),
                benchmark: benchmark.clone(),
                minute_ts: Self::minute_ts(cache, minute),
                value: None,
                symbol_return: None,
                benchmark_return: None,
                status: RS1mSampleStatus::MissingTrackedBar,
                quality: Default::default(),
            },
            (None, None) => RS1mSample {
                symbol: tracked.clone(),
                benchmark: benchmark.clone(),
                minute_ts: Self::minute_ts(cache, minute),
                value: None,
                symbol_return: None,
                benchmark_return: None,
                status: RS1mSampleStatus::MissingBothBars,
                quality: Default::default(),
            },
        };

        IncrementalUpdateResult {
            tracked: tracked.clone(),
            benchmark: benchmark.clone(),
            minute,
            sample,
            replaced: true,
        }
    }

    /// When a bar is ingested for a tracked symbol, recompute the RS for that
    /// minute against the resolved benchmark.
    pub fn on_tracked_bar(
        &self,
        cache: &impl SessionCacheReader,
        tracked: &Symbol,
        benchmark: &Symbol,
        minute: MinuteIndex,
    ) -> IncrementalUpdateResult {
        self.update_minute(cache, tracked, benchmark, minute)
    }

    /// When a bar is ingested for a benchmark symbol, recompute the RS for
    /// all tracked symbols that depend on it at that minute.
    /// Returns one result per affected tracked symbol.
    pub fn on_benchmark_bar(
        &self,
        cache: &impl SessionCacheReader,
        benchmark: &Symbol,
        affected_tracked: &[Symbol],
        minute: MinuteIndex,
    ) -> Vec<IncrementalUpdateResult> {
        affected_tracked
            .iter()
            .map(|tracked| self.update_minute(cache, tracked, benchmark, minute))
            .collect()
    }

    fn minute_ts(cache: &impl SessionCacheReader, minute: MinuteIndex) -> UtcMillis {
        let sid = cache.session_id();
        sid.timestamp_for_index(minute)
    }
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
        let minute = MinuteIndex::try_new(0).unwrap();
        let ts = sid.timestamp_for_index(minute);

        cache
            .insert_bar(
                OneMinuteBar::try_new(
                    aapl.clone(),
                    ts,
                    "2024-01-02",
                    100.0,
                    101.0,
                    99.0,
                    100.5,
                    100,
                )
                .unwrap(),
            )
            .ok();

        cache
            .insert_bar(
                OneMinuteBar::try_new(
                    qqq.clone(),
                    ts,
                    "2024-01-02",
                    200.0,
                    201.0,
                    199.0,
                    200.5,
                    100,
                )
                .unwrap(),
            )
            .ok();

        cache
    }

    #[test]
    fn single_bar_update_produces_valid_sample() {
        let cache = setup_cache();
        let tracked = Symbol::parse("AAPL").unwrap();
        let benchmark = Symbol::parse("QQQ").unwrap();
        let minute = MinuteIndex::try_new(0).unwrap();

        let pipeline = IncrementalRSUpdatePipeline;
        let result = pipeline.update_minute(&cache, &tracked, &benchmark, minute);

        assert_eq!(result.tracked.as_str(), "AAPL");
        assert_eq!(result.benchmark.as_str(), "QQQ");
        assert_eq!(result.sample.status, RS1mSampleStatus::Valid);
        assert!(result.sample.value.is_some());
        assert!(result.sample.value.unwrap().as_decimal().is_finite());
    }

    #[test]
    fn tracked_update_uses_correct_minute() {
        let cache = setup_cache();
        let tracked = Symbol::parse("AAPL").unwrap();
        let benchmark = Symbol::parse("QQQ").unwrap();
        let minute = MinuteIndex::try_new(0).unwrap();

        let pipeline = IncrementalRSUpdatePipeline;
        let result = pipeline.on_tracked_bar(&cache, &tracked, &benchmark, minute);

        assert_eq!(result.sample.status, RS1mSampleStatus::Valid);
        assert_eq!(result.minute, minute);
    }

    #[test]
    fn benchmark_update_updates_all_affected() {
        let cache = setup_cache();
        let benchmark = Symbol::parse("QQQ").unwrap();
        let affected = vec![
            Symbol::parse("AAPL").unwrap(),
            Symbol::parse("MSFT").unwrap(),
        ];
        let minute = MinuteIndex::try_new(0).unwrap();

        let pipeline = IncrementalRSUpdatePipeline;
        let results = pipeline.on_benchmark_bar(&cache, &benchmark, &affected, minute);

        assert_eq!(results.len(), 2);
        // AAPL has data in cache → Valid, MSFT doesn't → MissingTrackedBar
        assert_eq!(results[0].sample.status, RS1mSampleStatus::Valid);
        assert_eq!(
            results[1].sample.status,
            RS1mSampleStatus::MissingTrackedBar
        );
    }

    #[test]
    fn missing_counterpart_returns_correct_status() {
        let cache = setup_cache();
        let tracked = Symbol::parse("AAPL").unwrap();
        let unknown = Symbol::parse("UNKNOWN").unwrap();
        let minute = MinuteIndex::try_new(0).unwrap();

        let pipeline = IncrementalRSUpdatePipeline;
        let result = pipeline.update_minute(&cache, &tracked, &unknown, minute);

        assert_eq!(result.sample.status, RS1mSampleStatus::MissingBenchmarkBar);
    }

    #[test]
    fn deterministic_output() {
        let cache = setup_cache();
        let tracked = Symbol::parse("AAPL").unwrap();
        let benchmark = Symbol::parse("QQQ").unwrap();
        let minute = MinuteIndex::try_new(0).unwrap();

        let p1 = IncrementalRSUpdatePipeline;
        let p2 = IncrementalRSUpdatePipeline;

        let r1 = p1.update_minute(&cache, &tracked, &benchmark, minute);
        let r2 = p2.update_minute(&cache, &tracked, &benchmark, minute);

        assert_eq!(r1.sample, r2.sample);
    }

    #[test]
    fn multi_symbol_isolation() {
        let sid = SessionId::new(MarketDate::new(2024, 1, 2));
        let mut cache = SessionCache::new(sid);
        let minute = MinuteIndex::try_new(0).unwrap();
        let ts = sid.timestamp_for_index(minute);

        let aapl = Symbol::parse("AAPL").unwrap();
        let qqq = Symbol::parse("QQQ").unwrap();
        let spy = Symbol::parse("SPY").unwrap();

        cache
            .insert_bar(
                OneMinuteBar::try_new(
                    aapl.clone(),
                    ts,
                    "2024-01-02",
                    100.0,
                    101.0,
                    99.0,
                    100.5,
                    100,
                )
                .unwrap(),
            )
            .ok();

        cache
            .insert_bar(
                OneMinuteBar::try_new(
                    qqq.clone(),
                    ts,
                    "2024-01-02",
                    200.0,
                    201.0,
                    199.0,
                    200.5,
                    100,
                )
                .unwrap(),
            )
            .ok();

        // SPY not in cache, QQQ is the benchmark
        let pipeline = IncrementalRSUpdatePipeline;
        let r_aapl = pipeline.update_minute(&cache, &aapl, &qqq, minute);
        let r_spy = pipeline.update_minute(&cache, &spy, &qqq, minute);

        assert_eq!(r_aapl.sample.status, RS1mSampleStatus::Valid);
        assert_eq!(r_spy.sample.status, RS1mSampleStatus::MissingTrackedBar);
    }
}
