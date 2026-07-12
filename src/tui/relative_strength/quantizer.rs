use super::model::HeatLevel;

/// Map a relative-strength value (in percentage points) to a discrete heat level.
/// Uses rounding with a fixed step size. Clamps to [-5, +5].
pub fn quantize(value_pp: f64, step: f64) -> HeatLevel {
    if !value_pp.is_finite() || step <= 0.0 || !step.is_finite() {
        return HeatLevel::Neutral;
    }
    let raw = (value_pp / step).round();
    let level = raw.clamp(-5.0, 5.0) as i8;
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
    fn boundary_values_just_above_and_below_thresholds() {
        // Neutral <-> Pos1 boundary at 0.10
        assert_eq!(quantize(0.0999, STEP), HeatLevel::Neutral);
        assert_eq!(quantize(0.1001, STEP), HeatLevel::Pos1);
        // Neutral <-> Neg1 boundary at -0.10
        assert_eq!(quantize(-0.0999, STEP), HeatLevel::Neutral);
        assert_eq!(quantize(-0.1001, STEP), HeatLevel::Neg1);
        // Neg4 <-> Neg5 boundary at -0.90
        assert_eq!(quantize(-0.8999, STEP), HeatLevel::Neg4);
        assert_eq!(quantize(-0.9001, STEP), HeatLevel::Neg5);
        // Pos4 <-> Pos5 boundary at 0.90
        assert_eq!(quantize(0.8999, STEP), HeatLevel::Pos4);
        assert_eq!(quantize(0.9001, STEP), HeatLevel::Pos5);
    }

    #[test]
    fn clamps_extremes() {
        assert_eq!(quantize(10.0, STEP), HeatLevel::Pos5);
        assert_eq!(quantize(-10.0, STEP), HeatLevel::Neg5);
        assert_eq!(quantize(100.0, STEP), HeatLevel::Pos5);
        assert_eq!(quantize(-100.0, STEP), HeatLevel::Neg5);
    }

    #[test]
    fn non_finite_returns_neutral() {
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
