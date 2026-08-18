//! RS1m Phase 000O.6 — Cumulative Session RS Intraday Series and Chart Data Model.
//!
//! `RSIntradaySeries` is the production chart-data model: the single,
//! deterministic, side-effect-free transformation
//! `RSIntradaySnapshot → RSIntradaySeries → Renderer`.
//!
//! The model owns the chart semantics the renderer needs:
//! - shared session time axis (`SessionDate` / `SessionMinute`, the same
//!   types the price chart uses);
//! - zero-centered symmetric vertical range (zero line always present);
//! - explicit per-minute kinds (Valid / Pending / Missing / Invalid / Future)
//!   with deterministic gap semantics — only `Valid` minutes are points;
//!   Pending minutes never become points; Missing/Invalid break the curve.
//!
//! No layout or visual rendering lives here.

use crate::curve::{SessionDate, SessionMinute};
use moo_domain::RSIntradaySnapshot;
use moo_domain::{SampleRenderClass, Symbol};

/// Vertical padding applied on top of the observed max absolute displayed
/// relative-performance value (the cumulative index minus 1.0).
pub const VERTICAL_PADDING_FACTOR: f64 = 1.10;
/// Floor for the vertical range so a degenerate/empty series keeps a usable,
/// zero-centered scale (0.1 percentage points).
pub const MIN_VISIBLE_RANGE: f64 = 0.001;

/// Chart-data classification of one minute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeriesPointKind {
    /// A valid, finite value that may be drawn as a curve point.
    Valid,
    /// The minute is open and may still be completed; never a point.
    Pending,
    /// The minute passed without data (or a sample is Missing); a gap.
    Missing,
    /// Data exists but violates the sample contract; a gap that breaks the
    /// curve.
    Invalid,
    /// Beyond the completed minute; blank.
    Future,
}

/// One minute on the shared session time axis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RSIntradayPoint {
    pub minute: SessionMinute,
    pub kind: SeriesPointKind,
    /// Some only for `Valid` minutes. This is the chart projection
    /// `(cumulative_index - 1.0)`; the source RS sample stores the index.
    pub value: Option<f64>,
}

impl RSIntradayPoint {
    /// Only `Valid` minutes are renderable points.
    pub fn is_point(&self) -> bool {
        self.kind == SeriesPointKind::Valid
    }
}

/// Symmetric zero-centered vertical range for the decimal relative-
/// performance projection.
///
/// The range is always `[-padded_max_abs, +padded_max_abs]`, so the zero line
/// is always inside the chart (see `contains_zero`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RSVerticalRange {
    pub min: f64,
    pub max: f64,
    /// Padded max absolute value (`min == -max == ±max_abs`).
    pub max_abs: f64,
}

impl RSVerticalRange {
    /// Zero is always inside a symmetric range (unless degenerate math).
    pub fn contains_zero(&self) -> bool {
        self.min <= 0.0 && self.max >= 0.0
    }

    /// The range is symmetric around zero.
    pub fn is_symmetric(&self) -> bool {
        (self.min + self.max).abs() < 1e-12 && (self.max_abs - self.max).abs() < 1e-12
    }
}

/// Zero-axis contract: the RS1m chart always draws a zero line at this value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RSZeroAxis {
    pub zero_value: f64,
}

impl Default for RSZeroAxis {
    fn default() -> Self {
        Self { zero_value: 0.0 }
    }
}

/// Immutable chart-data model for one tracked symbol's cumulative session RS
/// intraday chart.
#[derive(Debug, Clone, PartialEq)]
pub struct RSIntradaySeries {
    pub symbol: Symbol,
    pub benchmark: Symbol,
    /// Shared session time axis (same date type the price chart uses).
    pub session_date: SessionDate,
    /// One point per session minute (390 slots), in minute order.
    pub points: Vec<RSIntradayPoint>,
    /// Latest minute with any stored sample.
    pub completed_minute: Option<u16>,
    /// Zero-centered symmetric vertical range.
    pub vertical_range: RSVerticalRange,
    /// Zero line is always present.
    pub zero_axis: RSZeroAxis,
    /// Store data-change revision at snapshot time.
    pub revision: u64,
}

impl RSIntradaySeries {
    pub fn append_live_tail(&mut self, envelope: &moo::LiveRsEnvelope) {
        let idx = envelope.forming_minute.parse::<u16>().unwrap_or_else(|_| {
            (envelope.sample.minute_ts.as_unix_millis() / 60_000).rem_euclid(390) as u16
        });
        let value = envelope.sample.value.map(|v| v.as_decimal() - 1.0);
        if let Some(existing) = self.points.iter_mut().find(|point| point.minute.0 == idx) {
            existing.kind = value.map_or(SeriesPointKind::Invalid, |_| SeriesPointKind::Valid);
            existing.value = value;
        } else if let Some(value) = value {
            self.points.push(RSIntradayPoint {
                minute: SessionMinute(idx),
                kind: SeriesPointKind::Valid,
                value: Some(value),
            });
        }
        self.completed_minute = self.completed_minute.max(Some(idx));
        self.revision = self.revision.saturating_add(1);
    }

    /// The single authoritative transformation: immutable snapshot → series.
    ///
    /// Deterministic and side-effect free: the same snapshot always yields the
    /// same series; no store, runtime, or renderer state is read or written.
    pub fn from_snapshot(snapshot: &RSIntradaySnapshot) -> Self {
        let completed = snapshot.completed_minute.map(|m| m.value());
        let mut points = Vec::with_capacity(snapshot.samples().len());
        let mut min_valid = f64::INFINITY;
        let mut max_valid = f64::NEG_INFINITY;
        let mut any_valid = false;

        for (minute_idx, slot) in snapshot.slots() {
            let minute = SessionMinute(minute_idx.value());
            let (kind, value) = match slot {
                Some(sample) => match sample.status.render_class() {
                    SampleRenderClass::Valid => match sample.value {
                        Some(v) if v.as_decimal().is_finite() => {
                            // Storage is the cumulative index (1.0 means
                            // benchmark parity); chart geometry is the
                            // zero-centered decimal projection.
                            let decimal = v.as_decimal() - 1.0;
                            min_valid = min_valid.min(decimal);
                            max_valid = max_valid.max(decimal);
                            any_valid = true;
                            (SeriesPointKind::Valid, Some(decimal))
                        }
                        _ => (SeriesPointKind::Invalid, None),
                    },
                    SampleRenderClass::Pending => (SeriesPointKind::Pending, None),
                    SampleRenderClass::Missing => (SeriesPointKind::Missing, None),
                    SampleRenderClass::Invalid => (SeriesPointKind::Invalid, None),
                },
                // No stored sample: gap if the minute already passed,
                // otherwise blank (future).
                None => {
                    let passed = completed.is_some_and(|c| minute_idx.value() <= c);
                    if passed {
                        (SeriesPointKind::Missing, None)
                    } else {
                        (SeriesPointKind::Future, None)
                    }
                }
            };
            points.push(RSIntradayPoint {
                minute,
                kind,
                value,
            });
        }

        let observed_max_abs = if any_valid {
            min_valid.abs().max(max_valid.abs())
        } else {
            0.0
        };
        let padded = (observed_max_abs * VERTICAL_PADDING_FACTOR).max(MIN_VISIBLE_RANGE);

        Self {
            symbol: snapshot.symbol.clone(),
            benchmark: snapshot.benchmark.clone(),
            session_date: SessionDate {
                year: snapshot.session_id.market_date.year,
                month: snapshot.session_id.market_date.month,
                day: snapshot.session_id.market_date.day,
            },
            points,
            completed_minute: completed,
            vertical_range: RSVerticalRange {
                min: -padded,
                max: padded,
                max_abs: padded,
            },
            zero_axis: RSZeroAxis::default(),
            revision: snapshot.revision,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vertical_padding_constants_are_sane() {
        const { assert!(VERTICAL_PADDING_FACTOR > 1.0) };
        const { assert!(MIN_VISIBLE_RANGE > 0.0) };
    }
}
