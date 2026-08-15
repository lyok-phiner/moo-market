//! 000O.5/000S.13 — Immutable intraday RS1m snapshot (domain data contract).
//!
//! `RSIntradaySnapshot` is the single immutable view of one tracked symbol's
//! session series handed to chart consumers. It is fully owned (no references
//! into the runtime), carries a data-change revision, and summarizes sample
//! quality so the renderer never needs to touch the mutable store.

use crate::{
    DaySeries, MinuteIndex, RS1mSample, SessionId, Symbol, CUMULATIVE_RS_FORMULA_VERSION,
    CURRENT_RS_BENCHMARK_POLICY_VERSION,
};

/// Complete immutable view of one tracked symbol's RS1m session series.
#[derive(Debug, Clone, PartialEq)]
pub struct RSIntradaySnapshot {
    /// Session identity this snapshot belongs to.
    pub session_id: SessionId,
    /// Tracked symbol.
    pub symbol: Symbol,
    /// Benchmark the tracked symbol is measured against.
    pub benchmark: Symbol,
    /// Latest minute with a stored sample, if any.
    pub completed_minute: Option<MinuteIndex>,
    /// Store data-change revision at snapshot time.
    pub revision: u64,
    /// Formula and benchmark-policy provenance for this RS series.
    pub formula_version: u32,
    pub benchmark_policy_version: u32,
    pub benchmark_policy_generation: u64,
    /// Number of Valid samples.
    pub valid_count: usize,
    /// Number of Pending-class samples.
    pub pending_count: usize,
    /// Number of Missing-class samples.
    pub missing_count: usize,
    /// Number of Invalid-class samples.
    pub invalid_count: usize,
    /// Latest Valid sample, if any.
    pub latest_valid: Option<RS1mSample>,
    /// One slot per session minute (index = minute). Private: read-only via
    /// `samples()` / `sample_at()` / `slots()`.
    samples: Vec<Option<RS1mSample>>,
}

impl RSIntradaySnapshot {
    /// Build a snapshot from a store series.
    ///
    /// `revision` is the store's data-change revision at build time. This is
    /// a pure builder (public for tests/diagnostics); production snapshots are
    /// obtained via `RSPipelineRuntime::snapshot`.
    pub fn from_series(
        session_id: SessionId,
        symbol: Symbol,
        benchmark: Symbol,
        revision: u64,
        series: &DaySeries<RS1mSample>,
    ) -> Self {
        Self::from_series_with_provenance(
            session_id,
            symbol,
            benchmark,
            revision,
            CUMULATIVE_RS_FORMULA_VERSION,
            CURRENT_RS_BENCHMARK_POLICY_VERSION,
            0,
            series,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn from_series_with_provenance(
        session_id: SessionId,
        symbol: Symbol,
        benchmark: Symbol,
        revision: u64,
        formula_version: u32,
        benchmark_policy_version: u32,
        benchmark_policy_generation: u64,
        series: &DaySeries<RS1mSample>,
    ) -> Self {
        let mut samples = Vec::with_capacity(series.capacity_minutes());
        let mut valid_count = 0usize;
        let mut pending_count = 0usize;
        let mut missing_count = 0usize;
        let mut invalid_count = 0usize;
        let mut completed_minute: Option<MinuteIndex> = None;
        let mut latest_valid: Option<RS1mSample> = None;

        for (minute, slot) in series.iter_slots() {
            samples.push(slot.cloned());
            if let Some(sample) = slot {
                completed_minute = Some(minute);
                match sample.status.render_class() {
                    crate::SampleRenderClass::Valid => {
                        valid_count += 1;
                        latest_valid = Some(sample.clone());
                    }
                    crate::SampleRenderClass::Pending => pending_count += 1,
                    crate::SampleRenderClass::Missing => missing_count += 1,
                    crate::SampleRenderClass::Invalid => invalid_count += 1,
                }
            }
        }

        Self {
            session_id,
            symbol,
            benchmark,
            completed_minute,
            revision,
            formula_version,
            benchmark_policy_version,
            benchmark_policy_generation,
            valid_count,
            pending_count,
            missing_count,
            invalid_count,
            latest_valid,
            samples,
        }
    }

    /// Read-only access to the full 390-slot sample array (index = minute).
    pub fn samples(&self) -> &[Option<RS1mSample>] {
        &self.samples
    }

    /// Read-only access to one minute's sample.
    pub fn sample_at(&self, minute: MinuteIndex) -> Option<&RS1mSample> {
        self.samples.get(minute.as_usize()).and_then(Option::as_ref)
    }

    /// Slot iterator in minute order: `(MinuteIndex, Option<&RS1mSample>)`.
    pub fn slots(&self) -> impl Iterator<Item = (MinuteIndex, Option<&RS1mSample>)> {
        self.samples.iter().enumerate().map(|(i, slot)| {
            (
                MinuteIndex::try_new(i as u16).expect("slot index in range"),
                slot.as_ref(),
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MarketDate, RS1mSampleStatus, Rs1mValue, UtcMillis, REGULAR_SESSION_MINUTES};

    fn sample(symbol: &str, status: RS1mSampleStatus, value: Option<f64>) -> RS1mSample {
        RS1mSample {
            symbol: Symbol::parse(symbol).unwrap(),
            benchmark: Symbol::parse("US.QQQ").unwrap(),
            minute_ts: UtcMillis::from_unix_millis(60_000),
            value: value.map(|v| Rs1mValue::try_new(v).unwrap()),
            symbol_return: value,
            benchmark_return: Some(0.0),
            status,
            quality: Default::default(),
        }
    }

    fn build() -> (SessionId, DaySeries<RS1mSample>) {
        let sid = SessionId::new(MarketDate::new(2024, 1, 2));
        let mut series = DaySeries::default();
        series.insert(
            MinuteIndex::try_new(0).unwrap(),
            sample("US.AAPL", RS1mSampleStatus::Valid, Some(0.001)),
        );
        series.insert(
            MinuteIndex::try_new(1).unwrap(),
            sample("US.AAPL", RS1mSampleStatus::Valid, Some(0.002)),
        );
        series.insert(
            MinuteIndex::try_new(2).unwrap(),
            sample("US.AAPL", RS1mSampleStatus::MissingBothBars, None),
        );
        series.insert(
            MinuteIndex::try_new(3).unwrap(),
            sample("US.AAPL", RS1mSampleStatus::InvalidTrackedBar, None),
        );
        (sid, series)
    }

    #[test]
    fn snapshot_summarizes_quality_and_latest() {
        let (sid, series) = build();
        let snap = RSIntradaySnapshot::from_series(
            sid,
            Symbol::parse("US.AAPL").unwrap(),
            Symbol::parse("US.QQQ").unwrap(),
            7,
            &series,
        );
        assert_eq!(snap.revision, 7);
        assert_eq!(snap.valid_count, 2);
        assert_eq!(snap.pending_count, 0);
        assert_eq!(snap.missing_count, 1);
        assert_eq!(snap.invalid_count, 1);
        assert_eq!(
            snap.completed_minute,
            Some(MinuteIndex::try_new(3).unwrap())
        );
        assert_eq!(
            snap.latest_valid
                .as_ref()
                .unwrap()
                .value
                .unwrap()
                .as_decimal(),
            0.002
        );
        assert_eq!(snap.samples().len(), REGULAR_SESSION_MINUTES);
    }

    #[test]
    fn slots_iterate_in_minute_order() {
        let (sid, series) = build();
        let snap = RSIntradaySnapshot::from_series(
            sid,
            Symbol::parse("US.AAPL").unwrap(),
            Symbol::parse("US.QQQ").unwrap(),
            0,
            &series,
        );
        let minutes: Vec<u16> = snap
            .slots()
            .filter(|(_, slot)| slot.is_some())
            .map(|(m, _)| m.value())
            .collect();
        assert_eq!(minutes, vec![0, 1, 2, 3]);
    }

    #[test]
    fn snapshot_is_owned_and_cloneable() {
        let (sid, series) = build();
        let snap = RSIntradaySnapshot::from_series(
            sid,
            Symbol::parse("US.AAPL").unwrap(),
            Symbol::parse("US.QQQ").unwrap(),
            0,
            &series,
        );
        let cloned = snap.clone();
        assert_eq!(cloned, snap);
        // Mutating the source series afterwards must not affect the snapshot.
        let mut series2 = series.clone();
        series2.insert(
            MinuteIndex::try_new(9).unwrap(),
            sample("US.AAPL", RS1mSampleStatus::Valid, Some(9.0)),
        );
        let snap2 = RSIntradaySnapshot::from_series(
            sid,
            Symbol::parse("US.AAPL").unwrap(),
            Symbol::parse("US.QQQ").unwrap(),
            0,
            &series2,
        );
        assert_eq!(snap.samples().len(), snap2.samples().len());
        assert!(snap.sample_at(MinuteIndex::try_new(9).unwrap()).is_none());
        assert!(snap2.sample_at(MinuteIndex::try_new(9).unwrap()).is_some());
    }
}
