//! Rolling 3-Minute Change core (R3M-001).
//!
//! Pure, deterministic per-security calculation primitive:
//!
//! ```text
//! rolling_3m_pct(t) = (P(t) / P(anchor) - 1) * 100
//! anchor = latest retained accepted sample with timestamp <= t - 180_000 ms
//! ```
//!
//! Time source is MOOMOO market time supplied by the caller as integer
//! milliseconds (`BasicQuote.update_timestamp` scaled to ms upstream). This
//! type owns no clocks, no timers, no symbol identity, and no I/O.
//!
//! Invariants preserved by every operation:
//! 1. Retained timestamps are strictly increasing.
//! 2. At most one retained entry exists per timestamp.
//! 3. The last retained sample is the latest accepted market sample.
//! 4. No accepted sample has a non-finite or non-positive price.
//! 5. Out-of-order updates never mutate retained history.
//! 6. When status is `Valid`, the anchor timestamp is
//!    `<= latest_timestamp - ROLLING_WINDOW_MILLIS`.
//! 7. No sample older than the preserved predecessor anchor is retained.
//! 8. `reset` removes all calculation history.

use std::collections::VecDeque;

/// Rolling window length in market milliseconds (exactly 180 seconds).
pub const ROLLING_WINDOW_MILLIS: i64 = 180_000;

impl Rolling3mSnapshot {
    /// Market timestamp (ms) of the latest accepted sample represented by this
    /// snapshot. Available in both variants.
    pub const fn current_timestamp_ms(&self) -> i64 {
        match self {
            Self::WarmingUp {
                current_timestamp_ms,
            }
            | Self::Valid {
                current_timestamp_ms,
                ..
            } => *current_timestamp_ms,
        }
    }
}

/// Status of the rolling calculation for the latest accepted sample.
///
/// Invalid states are unrepresentable: a percentage exists only in [`Rolling3mSnapshot::Valid`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Rolling3mSnapshot {
    /// Fewer than the required anchors exist: no accepted sample at or before
    /// `latest_timestamp - ROLLING_WINDOW_MILLIS`.
    WarmingUp { current_timestamp_ms: i64 },
    Valid {
        current_timestamp_ms: i64,
        anchor_timestamp_ms: i64,
        /// `(P(t) / P(anchor) - 1) * 100`. Always finite; never rounded.
        pct: f64,
    },
}

/// Disposition of one submitted sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rolling3mUpdateDisposition {
    /// New strictly-later timestamp accepted and appended.
    Accepted,
    /// Same timestamp as the latest accepted sample: the prior price for that
    /// timestamp was replaced (last-write-wins, no history growth).
    ReplacedLatestTimestamp,
    /// Timestamp older than the latest accepted sample: ignored, state unchanged.
    IgnoredOutOfOrder,
    /// Price was non-finite or `<= 0.0`: rejected, state unchanged.
    RejectedInvalidPrice,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Sample {
    timestamp_ms: i64,
    price: f64,
}

/// One security's rolling 3-minute change buffer.
///
/// Owns only this security's retained samples. Symbol identity belongs to the
/// outer symbol-keyed store added in a later phase.
#[derive(Debug, Default)]
pub struct Rolling3mBuffer {
    samples: VecDeque<Sample>,
}

impl Rolling3mBuffer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Submit one market sample and return its disposition plus the current
    /// snapshot computed after applying the disposition.
    pub fn update(
        &mut self,
        timestamp_ms: i64,
        price: f64,
    ) -> (Rolling3mUpdateDisposition, Rolling3mSnapshot) {
        if !price.is_finite() || price <= 0.0 {
            return (
                Rolling3mUpdateDisposition::RejectedInvalidPrice,
                self.current(),
            );
        }
        let disposition = match self.samples.back() {
            None => {
                self.samples.push_back(Sample {
                    timestamp_ms,
                    price,
                });
                Rolling3mUpdateDisposition::Accepted
            }
            Some(latest) if timestamp_ms < latest.timestamp_ms => {
                Rolling3mUpdateDisposition::IgnoredOutOfOrder
            }
            Some(latest) if timestamp_ms == latest.timestamp_ms => {
                // Last-write-wins replacement of the latest timestamp.
                self.samples.back_mut().unwrap().price = price;
                Rolling3mUpdateDisposition::ReplacedLatestTimestamp
            }
            Some(_) => {
                self.samples.push_back(Sample {
                    timestamp_ms,
                    price,
                });
                self.prune_retaining_anchor();
                Rolling3mUpdateDisposition::Accepted
            }
        };
        (disposition, self.current())
    }

    /// Current rolling calculation without submitting a new sample.
    pub fn current(&self) -> Rolling3mSnapshot {
        let Some(latest) = self.samples.back() else {
            return Rolling3mSnapshot::WarmingUp {
                current_timestamp_ms: 0,
            };
        };
        let target = latest.timestamp_ms - ROLLING_WINDOW_MILLIS;
        // Retained order is increasing, so scan from the front and keep the
        // last match; pruning guarantees the match is at or near the front.
        let mut anchor: Option<&Sample> = None;
        for sample in &self.samples {
            if sample.timestamp_ms <= target {
                anchor = Some(sample);
            } else {
                break;
            }
        }
        match anchor {
            None => Rolling3mSnapshot::WarmingUp {
                current_timestamp_ms: latest.timestamp_ms,
            },
            Some(anchor) => {
                let pct = (latest.price / anchor.price - 1.0) * 100.0;
                debug_assert!(pct.is_finite(), "finite positive inputs yield finite pct");
                Rolling3mSnapshot::Valid {
                    current_timestamp_ms: latest.timestamp_ms,
                    anchor_timestamp_ms: anchor.timestamp_ms,
                    pct,
                }
            }
        }
    }

    /// Remove all retained history; the buffer returns to warm-up state.
    pub fn reset(&mut self) {
        self.samples.clear();
    }

    /// Drop samples that can no longer become an anchor for any future
    /// monotonic update while preserving the newest sample at or before
    /// `target = latest_timestamp - ROLLING_WINDOW_MILLIS`.
    ///
    /// After this, at most one leading run of samples `<= target` remains, and
    /// it is exactly the newest such sample.
    fn prune_retaining_anchor(&mut self) {
        let Some(latest) = self.samples.back() else {
            return;
        };
        let target = latest.timestamp_ms - ROLLING_WINDOW_MILLIS;
        let mut eligible_front_count = 0usize;
        for sample in &self.samples {
            if sample.timestamp_ms <= target {
                eligible_front_count += 1;
            } else {
                break;
            }
        }
        for _ in 0..eligible_front_count.saturating_sub(1) {
            self.samples.pop_front();
        }
    }

    /// Number of retained samples. Test-only introspection.
    #[cfg(test)]
    fn retained_len(&self) -> usize {
        self.samples.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn update(buffer: &mut Rolling3mBuffer, ts: i64, price: f64) -> Rolling3mSnapshot {
        buffer.update(ts, price).1
    }

    /// Approximate assertion for the Valid variant (floating-point pct).
    fn assert_valid(
        snapshot: Rolling3mSnapshot,
        current_timestamp_ms: i64,
        anchor_timestamp_ms: i64,
        expected_pct: f64,
    ) {
        match snapshot {
            Rolling3mSnapshot::Valid {
                current_timestamp_ms: c,
                anchor_timestamp_ms: a,
                pct,
            } => {
                assert_eq!(c, current_timestamp_ms);
                assert_eq!(a, anchor_timestamp_ms);
                assert!(
                    (pct - expected_pct).abs() < 1e-9,
                    "pct {pct} != {expected_pct}"
                );
            }
            other => panic!("expected Valid, got {other:?}"),
        }
    }

    #[test]
    fn positive_move_yields_positive_pct() {
        let mut buffer = Rolling3mBuffer::new();
        update(&mut buffer, 0, 100.0);
        let snapshot = update(&mut buffer, 180_000, 101.0);
        assert_valid(snapshot, 180_000, 0, 1.0);
    }

    #[test]
    fn negative_move_preserves_sign() {
        let mut buffer = Rolling3mBuffer::new();
        update(&mut buffer, 0, 100.0);
        let snapshot = update(&mut buffer, 180_000, 99.0);
        assert_valid(snapshot, 180_000, 0, -1.0);
    }

    #[test]
    fn zero_move_yields_zero_pct() {
        let mut buffer = Rolling3mBuffer::new();
        update(&mut buffer, 0, 100.0);
        let snapshot = update(&mut buffer, 180_000, 100.0);
        assert_valid(snapshot, 180_000, 0, 0.0);
    }

    #[test]
    fn warming_up_before_exact_boundary() {
        let mut buffer = Rolling3mBuffer::new();
        update(&mut buffer, 0, 100.0);
        assert_eq!(
            update(&mut buffer, 179_999, 101.0),
            Rolling3mSnapshot::WarmingUp {
                current_timestamp_ms: 179_999
            }
        );
    }

    #[test]
    fn exact_boundary_uses_first_sample_as_anchor() {
        let mut buffer = Rolling3mBuffer::new();
        update(&mut buffer, 0, 100.0);
        assert_valid(update(&mut buffer, 180_000, 101.5), 180_000, 0, 1.5);
    }

    #[test]
    fn irregular_spacing_anchor_is_at_or_before_target_not_nearest() {
        let mut buffer = Rolling3mBuffer::new();
        update(&mut buffer, 0, 100.0);
        update(&mut buffer, 120_000, 105.0);
        update(&mut buffer, 179_000, 106.0);
        let snapshot = update(&mut buffer, 181_000, 110.0);
        // target = 1_000; the 120_000 sample is AFTER the target and must not
        // be used even though it is nearest.
        assert_valid(snapshot, 181_000, 0, 10.0);
    }

    #[test]
    fn later_predecessor_selection_uses_latest_at_or_before_target() {
        let mut buffer = Rolling3mBuffer::new();
        update(&mut buffer, 0, 100.0);
        update(&mut buffer, 60_000, 102.0);
        update(&mut buffer, 120_000, 104.0);
        // target = 200_000 - 180_000 = 20_000 → anchor must be 60_000? No:
        // 60_000 > 20_000, so anchor is 0 ms. Advance further so multiple
        // candidates exist below the target.
        let snapshot = update(&mut buffer, 320_000, 110.0);
        // target = 140_000 → newest sample <= 140_000 is 120_000 @ 104.
        assert_valid(snapshot, 320_000, 120_000, ((110.0 / 104.0) - 1.0) * 100.0);
    }

    #[test]
    fn duplicate_latest_timestamp_replaces_price_without_growth() {
        let mut buffer = Rolling3mBuffer::new();
        update(&mut buffer, 0, 100.0);
        update(&mut buffer, 180_000, 101.0);
        let (disposition, snapshot) = buffer.update(180_000, 102.0);
        assert_eq!(
            disposition,
            Rolling3mUpdateDisposition::ReplacedLatestTimestamp
        );
        assert_valid(snapshot, 180_000, 0, 2.0);
        assert_eq!(buffer.retained_len(), 2, "duplicate must not grow history");
    }

    #[test]
    fn out_of_order_sample_is_rejected_and_state_unchanged() {
        let mut buffer = Rolling3mBuffer::new();
        update(&mut buffer, 0, 100.0);
        let valid_before = update(&mut buffer, 200_000, 110.0);
        let len_before = buffer.retained_len();

        let (disposition, snapshot_after) = buffer.update(150_000, 123.0);
        assert_eq!(disposition, Rolling3mUpdateDisposition::IgnoredOutOfOrder);
        assert_eq!(snapshot_after, valid_before);
        assert_eq!(buffer.retained_len(), len_before);

        // Future monotonic samples still compute from correct history.
        let snapshot = update(&mut buffer, 380_000, 121.0);
        // target = 200_000 → anchor is the 200_000 sample @ 110.
        assert_valid(snapshot, 380_000, 200_000, 10.0);
    }

    #[test]
    fn invalid_prices_are_rejected_and_corrupt_nothing() {
        let mut buffer = Rolling3mBuffer::new();
        update(&mut buffer, 0, 100.0);
        let valid_before = update(&mut buffer, 180_000, 101.0);

        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let (disposition, snapshot) = buffer.update(190_000, bad);
            assert_eq!(
                disposition,
                Rolling3mUpdateDisposition::RejectedInvalidPrice
            );
            assert_eq!(snapshot, valid_before);
        }
        assert_eq!(buffer.retained_len(), 2);

        // A later valid sample still computes correctly.
        let snapshot = update(&mut buffer, 360_000, 103.02);
        assert!(matches!(snapshot, Rolling3mSnapshot::Valid { .. }));
    }

    #[test]
    fn reset_returns_to_warm_up_and_clears_history() {
        let mut buffer = Rolling3mBuffer::new();
        update(&mut buffer, 0, 100.0);
        update(&mut buffer, 180_000, 101.0);
        buffer.reset();

        assert_eq!(buffer.retained_len(), 0);
        assert_eq!(
            buffer.current(),
            Rolling3mSnapshot::WarmingUp {
                current_timestamp_ms: 0
            }
        );
        let snapshot = update(&mut buffer, 90_000, 55.0);
        assert_eq!(
            snapshot,
            Rolling3mSnapshot::WarmingUp {
                current_timestamp_ms: 90_000
            }
        );
    }

    #[test]
    fn pruning_keeps_only_necessary_predecessor_anchor() {
        let mut buffer = Rolling3mBuffer::new();
        // Dense early history that becomes prunable as the target advances.
        update(&mut buffer, 0, 100.0);
        update(&mut buffer, 30_000, 100.5);
        update(&mut buffer, 60_000, 101.0);
        update(&mut buffer, 90_000, 101.5);
        update(&mut buffer, 270_000, 103.0);
        // target = 90_000 → newest sample <= 90_000 is 90_000 itself; samples
        // 0/30_000/60_000 can never be an anchor again and must be dropped.
        assert_eq!(buffer.retained_len(), 2, "anchor + latest only");

        // The result still resolves from the retained predecessor.
        let snapshot = update(&mut buffer, 280_000, 104.0);
        // target = 100_000 → anchor stays 90_000 @ 101.5.
        assert_valid(snapshot, 280_000, 90_000, ((104.0 / 101.5) - 1.0) * 100.0);
    }

    #[test]
    fn sparse_history_computes_across_gap_without_inventing_policy() {
        let mut buffer = Rolling3mBuffer::new();
        update(&mut buffer, 0, 100.0);
        update(&mut buffer, 60_000, 101.0);
        // target = 220_000 → newest sample <= 220_000 is 60_000. The pure
        // chronological rule computes across the gap; lifecycle invalidation
        // belongs to a later integration phase.
        let snapshot = update(&mut buffer, 400_000, 110.0);
        assert_valid(snapshot, 400_000, 60_000, ((110.0 / 101.0) - 1.0) * 100.0);
    }

    #[test]
    fn empty_buffer_reports_warm_up_with_zero_timestamp() {
        let mut buffer = Rolling3mBuffer::new();
        assert_eq!(
            buffer.current(),
            Rolling3mSnapshot::WarmingUp {
                current_timestamp_ms: 0
            }
        );
        // Invalid first sample cannot bootstrap state.
        let (disposition, snapshot) = buffer.update(1_000, f64::NAN);
        assert_eq!(
            disposition,
            Rolling3mUpdateDisposition::RejectedInvalidPrice
        );
        assert_eq!(
            snapshot,
            Rolling3mSnapshot::WarmingUp {
                current_timestamp_ms: 0
            }
        );
    }
}
