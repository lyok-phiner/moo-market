//! RS Curve Visualization — Provider Adapter.
//!
//! Consumes the existing read-only RSCurveDataProvider and produces CurveSeries.
//! No direct RSStore or SessionCache access.

use moo_domain::Symbol;

use crate::curve::error::CurveProviderError;
use crate::curve::model::{CurveMetadata, CurvePoint, CurvePointStatus, CurveSeries};
use crate::curve::session_axis::{session_index_for_minute, SessionDate, SessionMinute};
use crate::tui_rs_data::RSCurveDataProvider;

/// Provider trait for curve data.
pub trait CurveProvider {
    fn curve(
        &self,
        symbol: &Symbol,
        session: SessionDate,
    ) -> Result<CurveSeries, CurveProviderError>;
}

/// Adapter that wraps the existing read-only RSCurveDataProvider.
/// No direct RSStore or SessionCache access.
pub struct CurveProviderAdapter {
    data_provider: RSCurveDataProvider,
    default_benchmark: Symbol,
}

impl CurveProviderAdapter {
    pub fn new(data_provider: RSCurveDataProvider) -> Self {
        Self {
            default_benchmark: Symbol::parse("QQQ").unwrap(),
            data_provider,
        }
    }

    pub fn with_benchmark(data_provider: RSCurveDataProvider, default_benchmark: Symbol) -> Self {
        Self {
            data_provider,
            default_benchmark,
        }
    }
}

impl CurveProvider for CurveProviderAdapter {
    fn curve(
        &self,
        symbol: &Symbol,
        _session: SessionDate,
    ) -> Result<CurveSeries, CurveProviderError> {
        let benchmark = &self.default_benchmark;
        let session_minutes = 390u16;

        // Build normalized 390-point series
        let mut points = Vec::with_capacity(session_minutes as usize);

        for i in 0..session_minutes {
            let minute = SessionMinute(i);
            let (hour, min) = index_to_time(i);
            let _ = session_index_for_minute(hour, min)
                .map_err(|_| CurveProviderError::OutOfRangeSessionIndex(i))?;

            // Query the data provider for this symbol at this minute
            let range = crate::tui_rs_data::VisibleRange::new(i, i);
            let snapshot = self.data_provider.query(symbol, range);

            if let Some(sample) = snapshot.samples.first().and_then(|s| s.as_ref()) {
                match sample.value {
                    Some(val) if val.as_decimal().is_finite() => {
                        points.push(CurvePoint::valid(i, minute, val.as_decimal()).map_err(
                            |_| CurveProviderError::InvalidNumericValue { session_index: i },
                        )?);
                    }
                    _ => {
                        // Determine the status from the sample's status
                        let status = match sample.status {
                            moo_domain::RS1mSampleStatus::Valid => CurvePointStatus::Valid,
                            moo_domain::RS1mSampleStatus::MissingTrackedBar => {
                                CurvePointStatus::MissingTrackedBar
                            }
                            moo_domain::RS1mSampleStatus::MissingBenchmarkBar => {
                                CurvePointStatus::MissingBenchmarkBar
                            }
                            _ => CurvePointStatus::InvalidInput,
                        };
                        points.push(CurvePoint::missing(i, minute, status));
                    }
                }
            } else {
                points.push(CurvePoint::missing(
                    i,
                    minute,
                    CurvePointStatus::NotAvailableYet,
                ));
            }
        }

        let metadata = CurveMetadata {
            symbol: symbol.as_str().to_string(),
            benchmark: benchmark.as_str().to_string(),
            session_date: _session,
            expected_points: session_minutes,
        };

        CurveSeries::new(metadata, points)
    }
}

/// Convert session index (0..389) to wall-clock time (hour, minute).
fn index_to_time(index: u16) -> (u8, u8) {
    let total_minutes = 570 + index; // 570 = 09:30 in minutes
    ((total_minutes / 60) as u8, (total_minutes % 60) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::CurvePointStatus;
    use crate::rs_store::RSStore;
    use moo_domain::{MinuteIndex, RS1mSample, RS1mSampleStatus, Rs1mValue, UtcMillis};

    fn make_provider() -> CurveProviderAdapter {
        let mut store = RSStore::new();
        let aapl = Symbol::parse("AAPL").unwrap();
        let qqq = Symbol::parse("QQQ").unwrap();

        // Insert a single valid sample at minute 0
        let m = MinuteIndex::try_new(0).unwrap();
        store.insert_sample(
            aapl.clone(),
            m,
            RS1mSample {
                symbol: aapl.clone(),
                benchmark: qqq,
                minute_ts: UtcMillis::from_unix_millis(0),
                value: Some(Rs1mValue::try_new(0.005).unwrap()),
                symbol_return: Some(0.005),
                benchmark_return: Some(0.0),
                status: RS1mSampleStatus::Valid,
                quality: Default::default(),
            },
        );

        let dp = RSCurveDataProvider::new(store);
        CurveProviderAdapter::new(dp)
    }

    #[test]
    fn full_session_has_390_points() {
        let p = make_provider();
        let s = SessionDate {
            year: 2024,
            month: 1,
            day: 2,
        };
        let curve = p.curve(&Symbol::parse("AAPL").unwrap(), s).unwrap();
        assert_eq!(curve.len(), 390);
    }

    #[test]
    fn first_point_is_valid_with_correct_value() {
        let p = make_provider();
        let s = SessionDate {
            year: 2024,
            month: 1,
            day: 2,
        };
        let curve = p.curve(&Symbol::parse("AAPL").unwrap(), s).unwrap();
        assert_eq!(curve.points[0].status, CurvePointStatus::Valid);
        assert!((curve.points[0].value.unwrap() - 0.005).abs() < 1e-12);
    }

    #[test]
    fn future_minutes_are_not_available_yet() {
        let p = make_provider();
        let s = SessionDate {
            year: 2024,
            month: 1,
            day: 2,
        };
        let curve = p.curve(&Symbol::parse("AAPL").unwrap(), s).unwrap();
        assert_eq!(curve.points[389].status, CurvePointStatus::NotAvailableYet);
    }

    #[test]
    fn metadata_contains_symbol_and_benchmark() {
        let p = make_provider();
        let s = SessionDate {
            year: 2024,
            month: 1,
            day: 2,
        };
        let curve = p.curve(&Symbol::parse("AAPL").unwrap(), s).unwrap();
        assert_eq!(curve.metadata.symbol, "AAPL");
        assert_eq!(curve.metadata.benchmark, "QQQ");
    }
}
