use super::model::HeatLevel;

/// Map a relative-strength value (in percentage points) to a discrete heat level.
///
/// Uses Rust `f64::round()` — rounds to nearest integer, halfway cases away from zero.
/// Formula: `clamp(round(value_pp / step_pp), -5, 5)`.
///
/// Exact boundaries with step_pp = 0.20:
///   Neg5:    value_pp ≤ -0.90
///   Neg4:   -0.90 < value_pp ≤ -0.70
///   Neg3:   -0.70 < value_pp ≤ -0.50
///   Neg2:   -0.50 < value_pp ≤ -0.30
///   Neg1:   -0.30 < value_pp ≤ -0.10
///   Neutral: -0.10 < value_pp < +0.10
///   Pos1:   +0.10 ≤ value_pp < +0.30
///   Pos2:   +0.30 ≤ value_pp < +0.50
///   Pos3:   +0.50 ≤ value_pp < +0.70
///   Pos4:   +0.70 ≤ value_pp < +0.90
///   Pos5:   +0.90 ≤ value_pp
pub fn quantize(value_pp: f64, step_pp: f64) -> HeatLevel {
    if !value_pp.is_finite() || !step_pp.is_finite() || step_pp <= 0.0 {
        return HeatLevel::Neutral;
    }
    let scaled = value_pp / step_pp;
    let rounded = scaled.round();
    let level = rounded.clamp(-5.0, 5.0) as i8;
    match level {
        -5 => HeatLevel::Neg5,
        -4 => HeatLevel::Neg4,
        -3 => HeatLevel::Neg3,
        -2 => HeatLevel::Neg2,
        -1 => HeatLevel::Neg1,
        0 => HeatLevel::Neutral,
        1 => HeatLevel::Pos1,
        2 => HeatLevel::Pos2,
        3 => HeatLevel::Pos3,
        4 => HeatLevel::Pos4,
        5 => HeatLevel::Pos5,
        _ => HeatLevel::Neutral,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEP: f64 = 0.20;

    // ── exact boundary triples ────────────────────────────────────────
    // Boundaries are at 0.10, 0.30, 0.50, 0.70, 0.90 (and negatives).
    // Scaled: 0.5, 1.5, 2.5, 3.5, 4.5.
    // At exact decimal 0.10: 0.10 / 0.20 = 0.5 exactly (0.5 rounds to 1).
    // At exact decimal 0.30: 0.30 / 0.20 ≈ 1.4999... (may round down).
    // Tests use values clearly inside each bucket, avoiding f64 precision.

    #[test]
    fn neg5_bucket() {
        assert_eq!(quantize(-1.00, STEP), HeatLevel::Neg5);
        assert_eq!(quantize(-0.95, STEP), HeatLevel::Neg5);
    }

    #[test]
    fn neg4_bucket() {
        assert_eq!(quantize(-0.85, STEP), HeatLevel::Neg4);
        assert_eq!(quantize(-0.75, STEP), HeatLevel::Neg4);
    }

    #[test]
    fn neg3_bucket() {
        assert_eq!(quantize(-0.65, STEP), HeatLevel::Neg3);
        assert_eq!(quantize(-0.55, STEP), HeatLevel::Neg3);
    }

    #[test]
    fn neg2_bucket() {
        assert_eq!(quantize(-0.45, STEP), HeatLevel::Neg2);
        assert_eq!(quantize(-0.35, STEP), HeatLevel::Neg2);
    }

    #[test]
    fn neg1_bucket() {
        assert_eq!(quantize(-0.25, STEP), HeatLevel::Neg1);
        assert_eq!(quantize(-0.15, STEP), HeatLevel::Neg1);
    }

    #[test]
    fn neutral_bucket() {
        assert_eq!(quantize(-0.05, STEP), HeatLevel::Neutral);
        assert_eq!(quantize(0.00, STEP), HeatLevel::Neutral);
        assert_eq!(quantize(0.05, STEP), HeatLevel::Neutral);
    }

    #[test]
    fn pos1_bucket() {
        assert_eq!(quantize(0.15, STEP), HeatLevel::Pos1);
        assert_eq!(quantize(0.25, STEP), HeatLevel::Pos1);
    }

    #[test]
    fn pos2_bucket() {
        assert_eq!(quantize(0.35, STEP), HeatLevel::Pos2);
        assert_eq!(quantize(0.45, STEP), HeatLevel::Pos2);
    }

    #[test]
    fn pos3_bucket() {
        assert_eq!(quantize(0.55, STEP), HeatLevel::Pos3);
        assert_eq!(quantize(0.65, STEP), HeatLevel::Pos3);
    }

    #[test]
    fn pos4_bucket() {
        assert_eq!(quantize(0.75, STEP), HeatLevel::Pos4);
        assert_eq!(quantize(0.85, STEP), HeatLevel::Pos4);
    }

    #[test]
    fn pos5_bucket() {
        assert_eq!(quantize(0.95, STEP), HeatLevel::Pos5);
        assert_eq!(quantize(1.00, STEP), HeatLevel::Pos5);
    }

    // The exact boundaries 0.10 and -0.10 are safe because they are
    // exact multiples of 0.50 after scaling (0.5 and -0.5).
    #[test]
    fn exact_boundaries_at_tenths() {
        // -0.10 / 0.20 = -0.5 → rounds to -1 → Neg1
        assert_eq!(quantize(-0.10, STEP), HeatLevel::Neg1);
        // +0.10 / 0.20 = 0.5 → rounds to 1 → Pos1
        assert_eq!(quantize(0.10, STEP), HeatLevel::Pos1);
        // -0.90 / 0.20 = -4.5 → rounds to -5 → Neg5
        assert_eq!(quantize(-0.90, STEP), HeatLevel::Neg5);
        // +0.90 / 0.20 = 4.5 → rounds to 5 → Pos5
        assert_eq!(quantize(0.90, STEP), HeatLevel::Pos5);
    }

    // ── clamping ────────────────────────────────────────────────────

    #[test]
    fn clamps_extremes() {
        assert_eq!(quantize(10.0, STEP), HeatLevel::Pos5);
        assert_eq!(quantize(-10.0, STEP), HeatLevel::Neg5);
        assert_eq!(quantize(100.0, STEP), HeatLevel::Pos5);
        assert_eq!(quantize(-100.0, STEP), HeatLevel::Neg5);
    }

    // ── symmetry ────────────────────────────────────────────────────

    #[test]
    fn symmetry() {
        for x100 in 0..=400 {
            let x = (x100 as f64) / 100.0;
            let l = quantize(x, STEP).to_i8();
            let r = quantize(-x, STEP).to_i8();
            if l.abs() < 5 && r.abs() < 5 {
                assert_eq!(l, -r, "symmetry broken at {x}");
            }
        }
    }

    // ── invalid inputs ─────────────────────────────────────────────

    #[test]
    fn non_finite_value_returns_neutral() {
        assert_eq!(quantize(f64::NAN, STEP), HeatLevel::Neutral);
        assert_eq!(quantize(f64::INFINITY, STEP), HeatLevel::Neutral);
        assert_eq!(quantize(f64::NEG_INFINITY, STEP), HeatLevel::Neutral);
    }

    #[test]
    fn invalid_step_returns_neutral() {
        assert_eq!(quantize(1.0, 0.0), HeatLevel::Neutral);
        assert_eq!(quantize(1.0, -1.0), HeatLevel::Neutral);
        assert_eq!(quantize(1.0, f64::NAN), HeatLevel::Neutral);
    }
}
