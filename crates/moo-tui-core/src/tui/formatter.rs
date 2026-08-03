/// Format a finite TUI number with exactly two decimal places.
///
/// Non-finite values render as `-`. The value is already in display units;
/// this function performs no conversion or scaling.
pub(crate) fn format_decimal_2(value: f64) -> String {
    if value.is_finite() {
        format!("{value:.2}")
    } else {
        "-".to_string()
    }
}

/// Format a finite TUI number with an explicit sign and two decimal places.
///
/// Non-finite values render as `-`. Sign behavior, including negative zero,
/// follows Rust's standard numeric formatting.
pub(crate) fn format_signed_decimal_2(value: f64) -> String {
    if value.is_finite() {
        format!("{value:+.2}")
    } else {
        "-".to_string()
    }
}

/// Format an already-calculated percentage value for signed TUI display.
///
/// Finite values always include a sign, use two decimal places, and retain the
/// percent suffix. Positive and negative zero are normalized to `+0.00%`.
/// Non-finite values are unavailable and render as `--`.
pub(crate) fn format_signed_percent(value: f64) -> String {
    if !value.is_finite() {
        return "--".to_string();
    }

    let normalized = if value == 0.0 { 0.0 } else { value };
    format!("{normalized:+.2}%")
}

#[cfg(test)]
mod tests {
    use super::{format_decimal_2, format_signed_decimal_2, format_signed_percent};

    #[test]
    fn formats_finite_decimal_with_two_places() {
        assert_eq!(format_decimal_2(123.456), "123.46");
        assert_eq!(format_decimal_2(-1.234), "-1.23");
        assert_eq!(format_decimal_2(0.0), "0.00");
        assert_eq!(format_decimal_2(-0.0), "-0.00");
    }

    #[test]
    fn decimal_formatter_rejects_non_finite_values() {
        assert_eq!(format_decimal_2(f64::NAN), "-");
        assert_eq!(format_decimal_2(f64::INFINITY), "-");
        assert_eq!(format_decimal_2(f64::NEG_INFINITY), "-");
    }

    #[test]
    fn formats_signed_finite_decimal_with_two_places() {
        assert_eq!(format_signed_decimal_2(1.234), "+1.23");
        assert_eq!(format_signed_decimal_2(-1.234), "-1.23");
        assert_eq!(format_signed_decimal_2(0.0), "+0.00");
        assert_eq!(format_signed_decimal_2(-0.0), "-0.00");
    }

    #[test]
    fn signed_decimal_formatter_rejects_non_finite_values() {
        assert_eq!(format_signed_decimal_2(f64::NAN), "-");
        assert_eq!(format_signed_decimal_2(f64::INFINITY), "-");
        assert_eq!(format_signed_decimal_2(f64::NEG_INFINITY), "-");
    }

    #[test]
    fn formats_positive_and_negative_values_with_sign_and_two_decimals() {
        assert_eq!(format_signed_percent(1.234), "+1.23%");
        assert_eq!(format_signed_percent(-1.234), "-1.23%");
    }

    #[test]
    fn normalizes_positive_and_negative_zero() {
        assert_eq!(format_signed_percent(0.0), "+0.00%");
        assert_eq!(format_signed_percent(-0.0), "+0.00%");
    }

    #[test]
    fn uses_standard_rust_two_decimal_rounding() {
        assert_eq!(format_signed_percent(1.236), "+1.24%");
        assert_eq!(format_signed_percent(-1.236), "-1.24%");
    }

    #[test]
    fn renders_non_finite_values_as_unavailable() {
        assert_eq!(format_signed_percent(f64::NAN), "--");
        assert_eq!(format_signed_percent(f64::INFINITY), "--");
        assert_eq!(format_signed_percent(f64::NEG_INFINITY), "--");
    }
}
