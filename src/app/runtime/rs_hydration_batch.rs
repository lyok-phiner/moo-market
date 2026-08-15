//! BUGFIX-B08: off-main-thread historical RS hydration batch.
//!
//! The full historical RS compute (candle conversion, benchmark preparation,
//! minute alignment, per-minute RS calculation) runs on the background
//! startup worker and produces ONE immutable `MultiSymbolRsBatch`.  The TUI
//! main thread only validates the generation, atomically installs the batch
//! (one store transaction, one public revision), marks the view dirty once,
//! and requests exactly one draw.

use crate::api::CandleView;
use crate::api::Security;
use chrono::NaiveDate;
use moo_domain::{calculate_cumulative_rs1m, MinuteIndex, RS1mSample, SessionId, Symbol};

/// One symbol's computed series plus the bars needed to converge the live
/// session cache on the main thread.
#[derive(Debug, Clone)]
pub struct SymbolRsSeries {
    pub symbol: Symbol,
    pub tracked_bars: Vec<moo_domain::OneMinuteBar>,
    pub benchmark_bars: Vec<moo_domain::OneMinuteBar>,
    pub samples: Vec<(MinuteIndex, RS1mSample)>,
}

/// One immutable multi-symbol historical hydration result for a startup
/// generation.
#[derive(Debug, Clone)]
pub struct MultiSymbolRsBatch {
    /// Startup generation this batch belongs to (stale batches are rejected).
    pub startup_generation: u64,
    /// RS benchmark policy generation used for this immutable batch.
    pub benchmark_policy_generation: u64,
    /// Qualified benchmark identity used by every result.
    pub benchmark: Symbol,
    /// Session the candles were converted against (after 000P.4 re-anchor).
    pub session_id: SessionId,
    /// Authoritative market-data date discovered from the candles, if any.
    pub anchor_date: Option<NaiveDate>,
    /// Benchmark (US.QQQ) bars prepared once for the whole batch.
    pub benchmark_bars: Vec<moo_domain::OneMinuteBar>,
    pub results: Vec<SymbolRsSeries>,
}

impl MultiSymbolRsBatch {
    pub fn context_matches(&self, policy: &moo_domain::RsBenchmarkPolicy, generation: u64) -> bool {
        self.benchmark_policy_generation == generation
            && self.benchmark == policy.default.symbol().clone()
            && self.results.iter().all(|result| {
                result
                    .samples
                    .iter()
                    .all(|(_, sample)| sample.benchmark == self.benchmark)
            })
    }
}

/// Convert candles and compute the per-minute RS series for one symbol pair.
/// Pure: no engine, no store, no session-cache mutation — safe to run on the
/// worker thread.  Returns the symbol series (bars + computed samples).
#[allow(clippy::too_many_arguments)]
pub fn compute_symbol_rs(
    session_id: SessionId,
    current_minute: Option<u16>,
    tracked: &Security,
    tracked_symbol: &Symbol,
    benchmark: &Security,
    _benchmark_symbol: &Symbol,
    tracked_candles: &[CandleView],
    benchmark_candles: &[CandleView],
) -> SymbolRsSeries {
    let tracked_bars = convert_candles(tracked, tracked_candles, session_id, current_minute);
    let benchmark_bars = convert_candles(benchmark, benchmark_candles, session_id, current_minute);

    // Align bars by minute.
    let mut tracked_by_minute: std::collections::HashMap<MinuteIndex, &moo_domain::OneMinuteBar> =
        std::collections::HashMap::new();
    for bar in &tracked_bars {
        if let Ok(minute) = MinuteIndex::from_session_timestamp(session_id, bar.minute_ts) {
            tracked_by_minute.insert(minute, bar);
        }
    }
    let mut minutes: std::collections::BTreeSet<MinuteIndex> = std::collections::BTreeSet::new();
    let mut benchmark_by_minute: std::collections::HashMap<MinuteIndex, &moo_domain::OneMinuteBar> =
        std::collections::HashMap::new();
    for bar in &benchmark_bars {
        if let Ok(minute) = MinuteIndex::from_session_timestamp(session_id, bar.minute_ts) {
            benchmark_by_minute.insert(minute, bar);
            minutes.insert(minute);
        }
    }
    for minute in tracked_by_minute.keys() {
        minutes.insert(*minute);
    }

    let Some(anchor_minute) = minutes.iter().find(|minute| {
        tracked_by_minute.contains_key(minute) && benchmark_by_minute.contains_key(minute)
    }) else {
        return SymbolRsSeries {
            symbol: tracked_symbol.clone(),
            tracked_bars,
            benchmark_bars,
            samples: Vec::new(),
        };
    };
    let anchor_tracked_close = tracked_by_minute[anchor_minute].close;
    let anchor_benchmark_close = benchmark_by_minute[anchor_minute].close;
    let mut samples = Vec::with_capacity(minutes.len());
    for minute in minutes {
        let (Some(tracked_bar), Some(benchmark_bar)) = (
            tracked_by_minute.get(&minute),
            benchmark_by_minute.get(&minute),
        ) else {
            continue; // waiting minute: no sample yet
        };
        if let Ok(mut sample) = calculate_cumulative_rs1m(
            tracked_bar,
            benchmark_bar,
            anchor_tracked_close,
            anchor_benchmark_close,
        ) {
            sample.quality = moo_domain::RS1mSampleQuality {
                source_kind: moo_domain::SampleSourceKind::HistoricalReconstruction,
                recomputed: false,
                replaced_previous: false,
            };
            samples.push((minute, sample));
        }
    }
    SymbolRsSeries {
        symbol: tracked_symbol.clone(),
        tracked_bars,
        benchmark_bars,
        samples,
    }
}

/// Convert candles to OneMinuteBars keeping only completed minutes.
pub fn convert_candles(
    security: &Security,
    candles: &[CandleView],
    session_id: SessionId,
    current_minute: Option<u16>,
) -> Vec<moo_domain::OneMinuteBar> {
    candles
        .iter()
        .filter_map(|candle| {
            match crate::app::runtime::hydration::candle_to_one_minute_bar(
                security, candle, session_id,
            ) {
                Ok((bar, slot)) => {
                    crate::app::runtime::hydration::is_completed_slot(slot, current_minute)
                        .then_some(bar)
                }
                Err(_) => None,
            }
        })
        .collect()
}
