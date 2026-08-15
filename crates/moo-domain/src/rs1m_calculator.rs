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

/// Legacy instantaneous open-to-close return spread.
///
/// The active RS runtime uses `calculate_cumulative_rs1m`; this function is
/// retained for legacy contracts and comparison tests.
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

/// Calculate the session-anchored cumulative relative-strength index.
///
/// The returned value is an index with baseline 1.0 at the first aligned
/// completed minute. The two optional return fields carry cumulative tracked
/// and benchmark returns for diagnostics/display consumers.
pub fn calculate_cumulative_rs1m(
    tracked_bar: &OneMinuteBar,
    benchmark_bar: &OneMinuteBar,
    tracked_anchor_close: f64,
    benchmark_anchor_close: f64,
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
    if !tracked_anchor_close.is_finite()
        || !benchmark_anchor_close.is_finite()
        || tracked_anchor_close <= 0.0
        || benchmark_anchor_close <= 0.0
    {
        return Err(DomainError::InvalidOneMinuteBar {
            reason: "cumulative RS anchors must be finite and positive",
        });
    }
    let tracked_cumulative = tracked_bar.close / tracked_anchor_close;
    let benchmark_cumulative = benchmark_bar.close / benchmark_anchor_close;
    let value = Rs1mValue::try_new(tracked_cumulative / benchmark_cumulative)?;
    Ok(RS1mSample::valid(
        tracked_bar.symbol.clone(),
        benchmark_bar.symbol.clone(),
        tracked_bar.minute_ts,
        tracked_cumulative - 1.0,
        benchmark_cumulative - 1.0,
        value,
    ))
}

/// Append one cumulative value using the previous matched closes. The anchor
/// arguments keep the diagnostic cumulative-return fields consistent with the
/// direct session-anchor calculation.
pub fn calculate_cumulative_rs1m_append(
    tracked_bar: &OneMinuteBar,
    benchmark_bar: &OneMinuteBar,
    tracked_anchor_close: f64,
    benchmark_anchor_close: f64,
    previous_tracked_close: f64,
    previous_benchmark_close: f64,
    previous_value: f64,
) -> Result<RS1mSample, DomainError> {
    let direct = calculate_cumulative_rs1m(
        tracked_bar,
        benchmark_bar,
        tracked_anchor_close,
        benchmark_anchor_close,
    )?;
    if !previous_tracked_close.is_finite()
        || !previous_benchmark_close.is_finite()
        || previous_tracked_close <= 0.0
        || previous_benchmark_close <= 0.0
        || !previous_value.is_finite()
        || previous_value <= 0.0
    {
        return Err(DomainError::InvalidOneMinuteBar {
            reason: "cumulative RS previous state must be finite and positive",
        });
    }
    let value = Rs1mValue::try_new(
        previous_value
            * (tracked_bar.close / previous_tracked_close)
            / (benchmark_bar.close / previous_benchmark_close),
    )?;
    Ok(RS1mSample::valid(
        direct.symbol,
        direct.benchmark,
        direct.minute_ts,
        direct.symbol_return.expect("cumulative sample return"),
        direct
            .benchmark_return
            .expect("cumulative benchmark return"),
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
    fn cumulative_anchor_is_one_at_anchor() {
        let tracked = bar("AAPL", 100.0, 101.0, 60_000);
        let benchmark = bar("QQQ", 200.0, 201.0, 60_000);
        let sample = calculate_cumulative_rs1m(&tracked, &benchmark, 101.0, 201.0).unwrap();
        assert!((sample.value.unwrap().as_decimal() - 1.0).abs() < EPSILON);
    }

    #[test]
    fn cumulative_anchor_and_recursive_forms_match() {
        let tracked_anchor = 101.0;
        let benchmark_anchor = 201.0;
        let tracked = bar("AAPL", 101.0, 102.01, 120_000);
        let benchmark = bar("QQQ", 201.0, 202.005, 120_000);
        let direct = calculate_cumulative_rs1m(
            &tracked,
            &benchmark,
            tracked_anchor,
            benchmark_anchor,
        )
        .unwrap()
        .value
        .unwrap()
        .as_decimal();
        let previous = 1.0;
        let recursive = calculate_cumulative_rs1m_append(
            &tracked,
            &benchmark,
            tracked_anchor,
            benchmark_anchor,
            tracked_anchor,
            benchmark_anchor,
            previous,
        )
        .unwrap()
        .value
        .unwrap()
        .as_decimal();
        assert!((direct - recursive).abs() < EPSILON);
    }

    #[test]
    fn five_minute_cumulative_display_example_matches_contract() {
        let stock = [
            (100.0, 101.0),
            (101.0, 100.495),
            (100.495, 101.49995),
            (101.49995, 101.49995),
            (101.49995, 102.00744975),
        ];
        let benchmark = [
            (200.0, 201.0),
            (201.0, 201.201),
            (201.201, 200.999799),
            (200.999799, 201.401798598),
            (201.401798598, 200.998995000804),
        ];
        let expected = [0.004975, -0.001049, 0.009951, 0.007935, 0.015005];
        for (index, ((stock_open, stock_close), (bench_open, bench_close))) in
            stock.into_iter().zip(benchmark).enumerate()
        {
            let tracked = bar("AAPL", stock_close, stock_close, (index as i64 + 1) * 60_000);
            let benchmark_bar = bar("QQQ", bench_close, bench_close, (index as i64 + 1) * 60_000);
            let sample = calculate_cumulative_rs1m(
                &tracked,
                &benchmark_bar,
                100.0,
                200.0,
            )
            .unwrap();
            let _ = (stock_open, bench_open);
            let displayed = (sample.value.unwrap().as_decimal() - 1.0) * 100.0;
            assert!((displayed - expected[index] * 100.0).abs() < 1e-4);
        }
    }

    #[test]
    fn cumulative_gap_step_uses_last_matched_closes() {
        let anchor_tracked = bar("AAPL", 100.0, 101.0, 60_000);
        let anchor_benchmark = bar("QQQ", 200.0, 201.0, 60_000);
        let later_tracked = bar("AAPL", 102.0, 103.02, 180_000);
        let later_benchmark = bar("QQQ", 202.0, 203.01, 180_000);
        let direct = calculate_cumulative_rs1m(
            &later_tracked,
            &later_benchmark,
            anchor_tracked.close,
            anchor_benchmark.close,
        )
        .unwrap();
        let appended = calculate_cumulative_rs1m_append(
            &later_tracked,
            &later_benchmark,
            anchor_tracked.close,
            anchor_benchmark.close,
            anchor_tracked.close,
            anchor_benchmark.close,
            1.0,
        )
        .unwrap();
        assert!((direct.value.unwrap().as_decimal() - appended.value.unwrap().as_decimal()).abs() < EPSILON);
        assert_eq!(later_tracked.minute_ts.as_unix_millis(), 180_000);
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
