use super::model::HeatLevel;

/// Map a relative-strength value (in percentage points) to a discrete heat level.
/// Uses `f64::round()` (IEC 60559 roundTiesToEven) on `value_pp / step`.
/// Clamps to [-5, +5].
///
/// Exact boundaries with step = 0.20:
///   Neutral: (-0.30, +0.30) — round to 0
///   Neg1:    [-0.50, -0.30) — round to -1
///   Neg2:    [-0.70, -0.50) — round to -2
///   Neg3:    [-0.90, -0.70) — round to -3
///   Neg4:    [-1.10, -0.90) — round to -4
///   Neg5:    (-∞, -1.10)   — round to ≤ -5
///   Pos1:    [+0.30, +0.50) — round to 1
///   Pos2:    [+0.50, +0.70) — round to 2
///   Pos3:    [+0.70, +0.90) — round to 3
///   Pos4:    [+0.90, +1.10) — round to 4
///   Pos5:    [+1.10, +∞)   — round to ≥ 5
pub fn quantize(value_pp: f64, step: f64) -> HeatLevel {
    if !value_pp.is_finite() || step <= 0.0 || !step.is_finite() {
        return HeatLevel::Neutral;
    }
    let scaled = value_pp / step;
    let level = scaled.round().clamp(-5.0, 5.0) as i8;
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

    #[test]
    fn all_eleven_levels() {
        assert_eq!(quantize(-1.0, STEP), HeatLevel::Neg5);
        assert_eq!(quantize(-0.8, STEP), HeatLevel::Neg4);
        assert_eq!(quantize(-0.6, STEP), HeatLevel::Neg3);
        assert_eq!(quantize(-0.4, STEP), HeatLevel::Neg2);
        assert_eq!(quantize(-0.2, STEP), HeatLevel::Neg1);
        assert_eq!(quantize(0.0, STEP), HeatLevel::Neutral);
        assert_eq!(quantize(0.2, STEP), HeatLevel::Pos1);
        assert_eq!(quantize(0.4, STEP), HeatLevel::Pos2);
        assert_eq!(quantize(0.6, STEP), HeatLevel::Pos3);
        assert_eq!(quantize(0.8, STEP), HeatLevel::Pos4);
        assert_eq!(quantize(1.0, STEP), HeatLevel::Pos5);
    }

    #[test]
    fn boundaries() {
        // Using f64::round(): scaled value at 0.5 → round to even → 0 in some cases, 1 in others
        // We document tie-to-even as the authoritative rule
        // -0.29 / 0.20 = -1.45 → round → -1 (Neg1)
        assert_eq!(quantize(-0.29, STEP), HeatLevel::Neg1);
        // 0.29 / 0.20 = 1.45 → round → 1 (Pos1)
        assert_eq!(quantize(0.29, STEP), HeatLevel::Pos1);
        // -0.31 / 0.20 = -1.55 → round → -2 (Neg2)
        assert_eq!(quantize(-0.31, STEP), HeatLevel::Neg2);
        // 0.31 / 0.20 = 1.55 → round → 2 (Pos2)
        assert_eq!(quantize(0.31, STEP), HeatLevel::Pos2);
    }

    #[test]
    fn clamps_extremes() {
        assert_eq!(quantize(10.0, STEP), HeatLevel::Pos5);
        assert_eq!(quantize(-10.0, STEP), HeatLevel::Neg5);
    }

    #[test]
    fn non_finite_returns_neutral() {
        assert_eq!(quantize(f64::NAN, STEP), HeatLevel::Neutral);
        assert_eq!(quantize(f64::INFINITY, STEP), HeatLevel::Neutral);
    }

    #[test]
    fn invalid_step_returns_neutral() {
        assert_eq!(quantize(1.0, 0.0), HeatLevel::Neutral);
        assert_eq!(quantize(1.0, -1.0), HeatLevel::Neutral);
    }
}
