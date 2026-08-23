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
use moo_domain::{
    calculate_cumulative_rs1m, BenchmarkId, MinuteIndex, RS1mSample, RsComputationContext,
    SessionId, Symbol,
};

/// One symbol's computed series plus the bars needed to converge the live
/// session cache on the main thread.
#[derive(Debug, Clone)]
pub struct SymbolRsSeries {
    pub symbol: Symbol,
    pub canonical_provenance: moo_domain::RsCanonicalProvenance,
    pub benchmark: Symbol,
    pub tracked_bars: Vec<moo_domain::OneMinuteBar>,
    pub benchmark_bars: Vec<moo_domain::OneMinuteBar>,
    pub samples: Vec<(MinuteIndex, RS1mSample)>,
}

/// Immutable, candidate-first replacement for exactly one installed RS pair.
/// Construction is pure: it does not touch policy, runtime state, RSStore, or
/// render caches. The UI/runtime may activate it only after persistence and
/// expected-state fencing succeed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PreparedCumulativeState {
    pub anchor_minute: MinuteIndex,
    pub last_minute: MinuteIndex,
    pub anchor_tracked_close: f64,
    pub anchor_benchmark_close: f64,
    pub last_tracked_close: f64,
    pub last_benchmark_close: f64,
    pub last_value: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BenchmarkDependencyDelta {
    pub target_acquired: bool,
    pub old_released: bool,
}

#[derive(Debug, Clone)]
pub struct SymbolRsRebindCandidate {
    pub symbol: Symbol,
    pub old_benchmark: BenchmarkId,
    pub target_benchmark: BenchmarkId,
    pub old_context: RsComputationContext,
    pub target_context: RsComputationContext,
    pub session_id: SessionId,
    pub tracked_bars: Vec<moo_domain::OneMinuteBar>,
    pub benchmark_bars: Vec<moo_domain::OneMinuteBar>,
    pub samples: Vec<(MinuteIndex, RS1mSample)>,
    pub expected_store_revision: u64,
    pub expected_policy_generation: u64,
    pub prepared_cumulative_state: Option<PreparedCumulativeState>,
    pub dependency_delta: BenchmarkDependencyDelta,
    pub policy_after: moo_domain::RsBenchmarkPolicy,
    pub ownership_acquired: bool,
}

impl SymbolRsRebindCandidate {
    pub fn from_series(
        series: SymbolRsSeries,
        old_benchmark: BenchmarkId,
        target_benchmark: BenchmarkId,
        session_id: SessionId,
        expected_store_revision: u64,
        expected_policy_generation: u64,
        policy_after: moo_domain::RsBenchmarkPolicy,
    ) -> Self {
        let SymbolRsSeries {
            symbol,
            tracked_bars,
            benchmark_bars,
            samples,
            ..
        } = series;
        let prepared_cumulative_state =
            prepared_state(&tracked_bars, &benchmark_bars, &samples, session_id);
        Self {
            symbol,
            old_context: RsComputationContext {
                benchmark: old_benchmark.clone(),
                formula_version: moo_domain::CUMULATIVE_RS_FORMULA_VERSION,
                benchmark_policy_version: moo_domain::CURRENT_RS_BENCHMARK_POLICY_VERSION,
            },
            target_context: RsComputationContext {
                benchmark: target_benchmark.clone(),
                formula_version: moo_domain::CUMULATIVE_RS_FORMULA_VERSION,
                benchmark_policy_version: moo_domain::CURRENT_RS_BENCHMARK_POLICY_VERSION,
            },
            old_benchmark,
            target_benchmark,
            session_id,
            tracked_bars,
            benchmark_bars,
            samples,
            expected_store_revision,
            expected_policy_generation,
            prepared_cumulative_state,
            dependency_delta: BenchmarkDependencyDelta {
                target_acquired: true,
                old_released: true,
            },
            policy_after,
            ownership_acquired: true,
        }
    }

    pub fn validation_failure_reasons(&self) -> Vec<&'static str> {
        let mut reasons = Vec::new();
        if self.target_context.benchmark != self.target_benchmark {
            reasons.push("TargetContextMismatch");
        }
        if self.old_context.benchmark != self.old_benchmark {
            reasons.push("OldContextMismatch");
        }
        if self.samples.iter().any(|(_, sample)| {
            sample.symbol != self.symbol || sample.benchmark != *self.target_benchmark.symbol()
        }) {
            reasons.push("SampleProvenanceMismatch");
        }
        if self.prepared_cumulative_state.is_none() {
            reasons.push("PreparedCumulativeStateMissing");
        }
        reasons
    }

    pub fn validate(&self) -> bool {
        self.validation_failure_reasons().is_empty()
    }
}

fn prepared_state(
    tracked_bars: &[moo_domain::OneMinuteBar],
    benchmark_bars: &[moo_domain::OneMinuteBar],
    samples: &[(MinuteIndex, RS1mSample)],
    session_id: SessionId,
) -> Option<PreparedCumulativeState> {
    let (anchor_minute, _) = samples.first()?;
    let (last_minute, last_sample) = samples.last()?;
    let tracked_at = |minute: &MinuteIndex| {
        tracked_bars.iter().find(|bar| {
            MinuteIndex::from_session_timestamp(session_id, bar.minute_ts)
                .ok()
                .as_ref()
                == Some(minute)
        })
    };
    let benchmark_at = |minute: &MinuteIndex| {
        benchmark_bars.iter().find(|bar| {
            MinuteIndex::from_session_timestamp(session_id, bar.minute_ts)
                .ok()
                .as_ref()
                == Some(minute)
        })
    };
    Some(PreparedCumulativeState {
        anchor_minute: *anchor_minute,
        last_minute: *last_minute,
        anchor_tracked_close: tracked_at(anchor_minute)?.close,
        anchor_benchmark_close: benchmark_at(anchor_minute)?.close,
        last_tracked_close: tracked_at(last_minute)?.close,
        last_benchmark_close: benchmark_at(last_minute)?.close,
        last_value: last_sample.value?.as_decimal(),
    })
}

/// One immutable multi-symbol historical hydration result for a startup
/// generation.
#[derive(Debug, Clone)]
pub struct MultiSymbolRsBatch {
    /// Startup generation this batch belongs to (stale batches are rejected).
    pub startup_generation: u64,
    /// RS benchmark policy generation used for this immutable batch.
    pub benchmark_policy_generation: u64,
    /// Legacy batch benchmark retained for compatibility; mixed batches use each result benchmark.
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
            && self.results.iter().all(|result| {
                let expected = policy
                    .resolve_benchmark_for(&result.symbol)
                    .symbol()
                    .clone();
                result.benchmark == expected
                    && result
                        .samples
                        .iter()
                        .all(|(_, sample)| sample.benchmark == expected)
            })
    }
}

pub fn canonical_bar_to_one_minute_bar(
    bar: &crate::CanonicalOhlcvBar,
) -> Result<moo_domain::OneMinuteBar, String> {
    moo_domain::OneMinuteBar::try_new(
        moo_domain::Symbol::parse_qualified(crate::api::helpers::format_symbol(&bar.symbol))
            .map_err(|e| e.to_string())?,
        bar.minute_ts,
        bar.session_id.clone(),
        bar.open,
        bar.high,
        bar.low,
        bar.close,
        bar.volume as i64,
    )
    .map_err(|e| e.to_string())
}

/// Compute the mutable active-minute RS sample from the same canonical
/// forming bars that feed Intraday. Completed bars provide the session anchor;
/// neither leg is allowed to be absent or from another minute/session.
#[allow(clippy::too_many_arguments)]
/// GOV-011 — shared live-tail eligibility contract.
///
/// These pure predicates define the single canonical alignment/echo semantics
/// shared between the forming-minute envelope producer
/// (`recompute_live_rs_from_timeline`) and the panel-model live-tail consumer
/// (`build_rs_intraday_panel_model`). They own no state and perform no I/O.
/// Session alignment: both sides' forming bars belong to the same market session.
pub fn live_session_alignment_ok(
    tracked_forming: &moo_domain::CanonicalFormingBar,
    benchmark_forming: &moo_domain::CanonicalFormingBar,
) -> bool {
    tracked_forming.market_session == benchmark_forming.market_session
}

/// Minute identity alignment: both sides' forming bars cover the same minute.
pub fn live_minute_identity_ok(
    tracked_forming: &moo_domain::CanonicalFormingBar,
    benchmark_forming: &moo_domain::CanonicalFormingBar,
) -> bool {
    tracked_forming.minute_identity == benchmark_forming.minute_identity
}

/// Convenience: session AND minute identity aligned.
pub fn live_pair_alignment_ok(
    tracked_forming: &moo_domain::CanonicalFormingBar,
    benchmark_forming: &moo_domain::CanonicalFormingBar,
) -> bool {
    live_session_alignment_ok(tracked_forming, benchmark_forming)
        && live_minute_identity_ok(tracked_forming, benchmark_forming)
}

/// Revision-echo parity: an installed `LiveRsEnvelope` still matches the
/// CURRENT canonical timeline snapshots. A stale echo must not render as the
/// live tail (the panel model suppresses it until a recompute re-seeds it).
#[allow(clippy::too_many_arguments)]
pub fn live_envelope_revisions_match_current(
    envelope_tracked_completed_revision: u64,
    envelope_tracked_live_revision: u64,
    envelope_benchmark_completed_revision: u64,
    envelope_benchmark_live_revision: u64,
    current_tracked_completed_revision: u64,
    current_tracked_live_revision: u64,
    current_benchmark_completed_revision: u64,
    current_benchmark_live_revision: u64,
) -> bool {
    envelope_tracked_completed_revision == current_tracked_completed_revision
        && envelope_tracked_live_revision == current_tracked_live_revision
        && envelope_benchmark_completed_revision == current_benchmark_completed_revision
        && envelope_benchmark_live_revision == current_benchmark_live_revision
}

pub fn compute_live_rs_sample_from_canonical(
    session_id: SessionId,
    tracked_completed: &[moo_domain::OneMinuteBar],
    benchmark_completed: &[moo_domain::OneMinuteBar],
    tracked_forming: &moo_domain::CanonicalFormingBar,
    benchmark_forming: &moo_domain::CanonicalFormingBar,
) -> Result<(MinuteIndex, RS1mSample), String> {
    if tracked_forming.market_session != benchmark_forming.market_session
        || tracked_forming.market_session
            != format!(
                "{:04}-{:02}-{:02}",
                session_id.market_date.year,
                session_id.market_date.month,
                session_id.market_date.day
            )
        || tracked_forming.minute_identity != benchmark_forming.minute_identity
    {
        return Err("LiveFormingSessionOrMinuteMismatch".into());
    }
    let tracked_anchor = tracked_completed
        .first()
        .ok_or_else(|| "LiveTrackedAnchorMissing".to_string())?;
    let benchmark_anchor = benchmark_completed
        .first()
        .ok_or_else(|| "LiveBenchmarkAnchorMissing".to_string())?;
    let minute = MinuteIndex::from_session_timestamp(session_id, tracked_forming.last_update_ts)
        .map_err(|e| e.to_string())?;
    let mut sample = calculate_cumulative_rs1m(
        &moo_domain::OneMinuteBar::try_new(
            moo_domain::Symbol::parse_qualified(crate::api::helpers::format_symbol(
                &tracked_forming.symbol,
            ))
            .map_err(|e| e.to_string())?,
            tracked_forming.last_update_ts,
            tracked_forming.market_session.clone(),
            tracked_forming.open,
            tracked_forming.high,
            tracked_forming.low,
            tracked_forming.close,
            tracked_forming.volume as i64,
        )
        .map_err(|e| e.to_string())?,
        &moo_domain::OneMinuteBar::try_new(
            moo_domain::Symbol::parse_qualified(crate::api::helpers::format_symbol(
                &benchmark_forming.symbol,
            ))
            .map_err(|e| e.to_string())?,
            benchmark_forming.last_update_ts,
            benchmark_forming.market_session.clone(),
            benchmark_forming.open,
            benchmark_forming.high,
            benchmark_forming.low,
            benchmark_forming.close,
            benchmark_forming.volume as i64,
        )
        .map_err(|e| e.to_string())?,
        tracked_anchor.close,
        benchmark_anchor.close,
    )
    .map_err(|e| e.to_string())?;
    sample.quality.source_kind = moo_domain::SampleSourceKind::LiveRollover;
    Ok((minute, sample))
}

#[allow(clippy::too_many_arguments)]
pub fn compute_symbol_rs_from_canonical(
    session_id: SessionId,
    tracked: &Symbol,
    benchmark: &Symbol,
    tracked_bars: &[moo_domain::OneMinuteBar],
    benchmark_bars: &[moo_domain::OneMinuteBar],
    tracked_key: moo_domain::CanonicalSeriesKey,
    benchmark_key: moo_domain::CanonicalSeriesKey,
    tracked_revision: u64,
    benchmark_revision: u64,
) -> SymbolRsSeries {
    let mut result =
        compute_from_bars(session_id, tracked, benchmark, tracked_bars, benchmark_bars);
    result.canonical_provenance = moo_domain::RsCanonicalProvenance {
        tracked_series_key: Some(tracked_key),
        benchmark_series_key: Some(benchmark_key),
        tracked_revision: moo_domain::CanonicalMinuteRevision {
            completed_revision: tracked_revision,
            live_revision: 0,
        },
        benchmark_revision: moo_domain::CanonicalMinuteRevision {
            completed_revision: benchmark_revision,
            live_revision: 0,
        },
        market_session: Some(format!(
            "{:04}-{:02}-{:02}",
            session_id.market_date.year, session_id.market_date.month, session_id.market_date.day
        )),
        last_completed_minute: result
            .samples
            .last()
            .map(|(_, s)| s.minute_ts.as_unix_millis().to_string()),
        forming_minute: None,
        calculation_version: "cumulative_session_v2".into(),
        trust: moo_domain::CanonicalProvenanceTrust::Canonical,
    };
    result
}

fn compute_from_bars(
    session_id: SessionId,
    tracked: &Symbol,
    benchmark: &Symbol,
    tracked_bars: &[moo_domain::OneMinuteBar],
    benchmark_bars: &[moo_domain::OneMinuteBar],
) -> SymbolRsSeries {
    let tracked_by: std::collections::HashMap<_, _> = tracked_bars
        .iter()
        .filter_map(|b| {
            MinuteIndex::from_session_timestamp(session_id, b.minute_ts)
                .ok()
                .map(|m| (m, b))
        })
        .collect();
    let benchmark_by: std::collections::HashMap<_, _> = benchmark_bars
        .iter()
        .filter_map(|b| {
            MinuteIndex::from_session_timestamp(session_id, b.minute_ts)
                .ok()
                .map(|m| (m, b))
        })
        .collect();
    let mut minutes: std::collections::BTreeSet<_> = tracked_by.keys().copied().collect();
    minutes.extend(benchmark_by.keys().copied());
    let Some(anchor) = minutes
        .iter()
        .find(|m| tracked_by.contains_key(m) && benchmark_by.contains_key(m))
        .copied()
    else {
        return SymbolRsSeries {
            symbol: tracked.clone(),
            canonical_provenance: moo_domain::RsCanonicalProvenance::legacy_private(
                "cumulative-session-v2",
            ),
            benchmark: benchmark.clone(),
            tracked_bars: tracked_bars.to_vec(),
            benchmark_bars: benchmark_bars.to_vec(),
            samples: Vec::new(),
        };
    };
    let mut samples = Vec::new();
    for minute in minutes {
        if let (Some(a), Some(b)) = (tracked_by.get(&minute), benchmark_by.get(&minute)) {
            if let Ok(mut s) = calculate_cumulative_rs1m(
                a,
                b,
                tracked_by[&anchor].close,
                benchmark_by[&anchor].close,
            ) {
                s.quality.source_kind = moo_domain::SampleSourceKind::HistoricalReconstruction;
                samples.push((minute, s));
            }
        }
    }
    SymbolRsSeries {
        symbol: tracked.clone(),
        canonical_provenance: moo_domain::RsCanonicalProvenance::legacy_private(
            "cumulative-session-v2",
        ),
        benchmark: benchmark.clone(),
        tracked_bars: tracked_bars.to_vec(),
        benchmark_bars: benchmark_bars.to_vec(),
        samples,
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
    benchmark_symbol: &Symbol,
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
            canonical_provenance: moo_domain::RsCanonicalProvenance::legacy_private(
                "cumulative-session-v2",
            ),
            benchmark: benchmark_symbol.clone(),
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
        canonical_provenance: moo_domain::RsCanonicalProvenance::legacy_private(
            "cumulative-session-v2",
        ),
        benchmark: benchmark_symbol.clone(),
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

/// GOV-029 — single canonical US-only Symbol→Security identity boundary.
///
/// All Path-B and panel-model consumers use this function instead of
/// independently parsing Symbol suffixes. Rejects non-US qualified prefixes.
pub fn us_security_from_symbol(symbol: &Symbol) -> Option<Security> {
    let (market, code) = symbol.as_str().split_once('.')?;
    if market != "US" {
        return None;
    }
    Some(moo_domain::Security::new(
        moo_domain::Market::Us,
        code.to_string(),
    ))
}
