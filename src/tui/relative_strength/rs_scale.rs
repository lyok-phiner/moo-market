pub const RS_Y_SCALE_LEVELS_PP: &[f64] = &[0.5, 1.0, 2.0, 3.0, 5.0, 8.0, 12.0];

pub fn initial_scale(values: impl IntoIterator<Item = f64>) -> f64 {
    let max_abs = values
        .into_iter()
        .filter(|v| v.is_finite())
        .map(f64::abs)
        .fold(0.0, f64::max);
    fitting_scale(max_abs)
}

pub fn expand_scale(current: f64, value: f64) -> f64 {
    if !value.is_finite() || value.abs() <= current {
        current
    } else {
        fitting_scale(value.abs())
    }
}

pub fn is_overflow(value: f64) -> bool {
    value.is_finite() && value.abs() > *RS_Y_SCALE_LEVELS_PP.last().unwrap()
}

fn fitting_scale(value: f64) -> f64 {
    RS_Y_SCALE_LEVELS_PP
        .iter()
        .copied()
        .find(|level| value <= *level)
        .unwrap_or_else(|| *RS_Y_SCALE_LEVELS_PP.last().unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_scale_uses_smallest_fitting_level() {
        assert_eq!(initial_scale([0.2, -1.32]), 2.0);
    }
    #[test]
    fn scale_expands_but_does_not_shrink() {
        assert_eq!(expand_scale(2.0, 2.14), 3.0);
        assert_eq!(expand_scale(3.0, 0.2), 3.0);
    }
    #[test]
    fn overflow_stays_on_max_fixed_level() {
        assert!(is_overflow(13.0));
        assert_eq!(initial_scale([13.0]), 12.0);
    }
}
