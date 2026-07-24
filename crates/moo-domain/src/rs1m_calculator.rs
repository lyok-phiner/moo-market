use crate::{DomainError, OneMinuteBar, RS1mSample, Rs1mValue};

/// Stateless return-spread calculator. It contains no history, cache, registry, or session state.
#[derive(Debug, Clone, Copy, Default)]
pub struct Rs1mCalculator;

impl Rs1mCalculator {
    pub fn calculate(
        &self,
        tracked_bar: &OneMinuteBar,
        benchmark_bar: &OneMinuteBar,
    ) -> Result<RS1mSample, DomainError> {
        calculate_rs1m(tracked_bar, benchmark_bar)
    }
}

pub fn calculate_rs1m(
    tracked_bar: &OneMinuteBar,
    benchmark_bar: &OneMinuteBar,
) -> Result<RS1mSample, DomainError> {
    if tracked_bar.minute_ts != benchmark_bar.minute_ts {
        return Err(DomainError::MismatchedMinute {
            tracked: tracked_bar.minute_ts,
            benchmark: benchmark_bar.minute_ts,
        });
    }
    if tracked_bar.symbol == benchmark_bar.symbol {
        return Err(DomainError::SameTrackedAndBenchmarkSymbol {
            symbol: tracked_bar.symbol.clone(),
        });
    }
    let tracked_return = tracked_bar.close / tracked_bar.open - 1.0;
    let benchmark_return = benchmark_bar.close / benchmark_bar.open - 1.0;
    let value = Rs1mValue::try_new(tracked_return - benchmark_return)?;
    Ok(RS1mSample::valid(
        tracked_bar.symbol.clone(),
        benchmark_bar.symbol.clone(),
        tracked_bar.minute_ts,
        tracked_return,
        benchmark_return,
        value,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Symbol, UtcMillis};
    const EPSILON: f64 = 1e-12;
    fn bar(symbol: &str, open: f64, close: f64, minute: i64) -> OneMinuteBar {
        OneMinuteBar::try_new(
            Symbol::parse(symbol).unwrap(),
            UtcMillis::from_unix_millis(minute),
            "session",
            open,
            open.max(close),
            open.min(close),
            close,
            1,
        )
        .unwrap()
    }
    fn calc(a: f64, b: f64) -> f64 {
        calculate_rs1m(
            &bar("AAPL", 100.0, a, 60_000),
            &bar("QQQ", 200.0, b, 60_000),
        )
        .unwrap()
        .value
        .unwrap()
        .as_decimal()
    }
    #[test]
    fn formula_positive_positive() {
        assert!((calc(101.0, 201.0) - 0.005).abs() < EPSILON);
    }
    #[test]
    fn formula_negative_negative() {
        assert!((calc(99.7, 198.4) - 0.005).abs() < EPSILON);
    }
    #[test]
    fn formula_negative_positive() {
        assert!((calc(98.8, 200.8) + 0.016).abs() < EPSILON);
    }
    #[test]
    fn formula_positive_negative() {
        assert!((calc(101.2, 198.0) - 0.022).abs() < EPSILON);
    }
    #[test]
    fn equal_returns_zero() {
        assert!(calc(101.0, 202.0).abs() < EPSILON);
    }
    #[test]
    fn flat_cases() {
        assert!((calc(100.0, 200.0)).abs() < EPSILON);
        assert!((calc(100.0, 201.0) + 0.005).abs() < EPSILON);
    }
    #[test]
    fn alignment_and_identity_are_strict() {
        let tracked = bar("AAPL", 100.0, 101.0, 60_000);
        let benchmark = bar("QQQ", 200.0, 201.0, 120_000);
        assert!(matches!(
            calculate_rs1m(&tracked, &benchmark),
            Err(DomainError::MismatchedMinute { .. })
        ));
        let same = bar("AAPL", 200.0, 201.0, 60_000);
        assert!(matches!(
            calculate_rs1m(&tracked, &same),
            Err(DomainError::SameTrackedAndBenchmarkSymbol { .. })
        ));
    }
    #[test]
    fn output_carries_input_identity_and_minute() {
        let sample = calculate_rs1m(
            &bar("AAPL", 100.0, 101.0, 60_000),
            &bar("QQQ", 200.0, 201.0, 60_000),
        )
        .unwrap();
        assert_eq!(sample.symbol.as_str(), "AAPL");
        assert_eq!(sample.benchmark.as_str(), "QQQ");
        assert_eq!(sample.minute_ts.as_unix_millis(), 60_000);
        assert!(sample.value.unwrap().as_decimal().is_finite());
    }
    #[test]
    fn repeated_and_interleaved_calls_are_identical() {
        let calculator = Rs1mCalculator;
        let a = bar("AAPL", 100.0, 101.0, 60_000);
        let b = bar("QQQ", 200.0, 201.0, 60_000);
        let first = calculator.calculate(&a, &b).unwrap();
        let _unrelated = calculator
            .calculate(
                &bar("MSFT", 10.0, 9.0, 60_000),
                &bar("QQQ", 20.0, 21.0, 60_000),
            )
            .unwrap();
        let second = calculator.calculate(&a, &b).unwrap();
        assert_eq!(first, second);
    }
}
