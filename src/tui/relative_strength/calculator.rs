/// Cumulative return from market open as a percentage.
/// Returns `None` if open is zero, negative, non-finite, or `price` is non-finite.
pub fn cumulative_return_from_open(price: f64, open: f64) -> Option<f64> {
    if open <= 0.0 || !open.is_finite() || !price.is_finite() {
        return None;
    }
    Some((price / open - 1.0) * 100.0)
}

/// Relative strength: symbol return minus benchmark return.
pub fn relative_strength(
    symbol_price: f64,
    symbol_open: f64,
    benchmark_price: f64,
    benchmark_open: f64,
) -> Option<f64> {
    let sym = cumulative_return_from_open(symbol_price, symbol_open)?;
    let bench = cumulative_return_from_open(benchmark_price, benchmark_open)?;
    Some(sym - bench)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn return_from_open_positive() {
        let result = cumulative_return_from_open(110.0, 100.0);
        assert!(result.is_some());
        assert!((result.unwrap() - 10.0).abs() < 0.001);
    }

    #[test]
    fn return_from_open_negative() {
        let result = cumulative_return_from_open(90.0, 100.0);
        assert!(result.is_some());
        assert!((result.unwrap() - (-10.0)).abs() < 0.001);
    }

    #[test]
    fn return_from_open_zero() {
        let result = cumulative_return_from_open(100.0, 100.0);
        assert!(result.is_some());
        assert!((result.unwrap() - 0.0).abs() < 0.001);
    }

    #[test]
    fn zero_open_rejected() {
        assert!(cumulative_return_from_open(100.0, 0.0).is_none());
    }

    #[test]
    fn negative_open_rejected() {
        assert!(cumulative_return_from_open(100.0, -1.0).is_none());
    }

    #[test]
    fn non_finite_price_rejected() {
        assert!(cumulative_return_from_open(f64::NAN, 100.0).is_none());
        assert!(cumulative_return_from_open(f64::INFINITY, 100.0).is_none());
    }

    #[test]
    fn non_finite_open_rejected() {
        assert!(cumulative_return_from_open(100.0, f64::NAN).is_none());
    }

    #[test]
    fn relative_strength_is_return_difference() {
        let rs = relative_strength(110.0, 100.0, 105.0, 100.0).unwrap();
        assert!((rs - 5.0).abs() < 0.001);
    }

    #[test]
    fn relative_strength_negative() {
        let rs = relative_strength(95.0, 100.0, 105.0, 100.0).unwrap();
        assert!((rs - (-10.0)).abs() < 0.001);
    }

    #[test]
    fn relative_strength_missing_symbol_open() {
        assert!(relative_strength(110.0, 0.0, 105.0, 100.0).is_none());
    }

    #[test]
    fn relative_strength_missing_benchmark_open() {
        assert!(relative_strength(110.0, 100.0, 105.0, 0.0).is_none());
    }
}
