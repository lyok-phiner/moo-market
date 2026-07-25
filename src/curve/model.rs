//! RS Curve Visualization — Domain Model.
//!
//! CurvePoint, CurvePointStatus, CurveMetadata, CurveSeries.
//! Immutable, validated, no NaN/infinity, no renderer dependency.

use crate::curve::session_axis::{SessionDate, SessionMinute};
use crate::curve::CurveProviderError;

/// Status of an individual curve point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurvePointStatus {
    Valid,
    MissingTrackedBar,
    MissingBenchmarkBar,
    InvalidInput,
    NotAvailableYet,
}

/// One point on an RS curve at a specific session minute.
#[derive(Debug, Clone, PartialEq)]
pub struct CurvePoint {
    pub session_index: u16,
    pub minute: SessionMinute,
    pub value: Option<f64>,
    pub status: CurvePointStatus,
}

impl CurvePoint {
    pub fn valid(
        session_index: u16,
        minute: SessionMinute,
        value: f64,
    ) -> Result<Self, CurveProviderError> {
        if !value.is_finite() {
            return Err(CurveProviderError::InvalidNumericValue { session_index });
        }
        Ok(Self {
            session_index,
            minute,
            value: Some(value),
            status: CurvePointStatus::Valid,
        })
    }

    pub fn missing(session_index: u16, minute: SessionMinute, status: CurvePointStatus) -> Self {
        assert!(
            status != CurvePointStatus::Valid,
            "use valid() for valid points"
        );
        Self {
            session_index,
            minute,
            value: None,
            status,
        }
    }
}

/// Metadata describing a curve series.
#[derive(Debug, Clone, PartialEq)]
pub struct CurveMetadata {
    pub symbol: String,
    pub benchmark: String,
    pub session_date: SessionDate,
    pub expected_points: u16,
}

/// Immutable, validated RS curve series.
/// Points are ordered by ascending session_index.
/// No NaN or infinity is allowed in values.
#[derive(Debug, Clone, PartialEq)]
pub struct CurveSeries {
    pub metadata: CurveMetadata,
    pub points: Vec<CurvePoint>,
}

impl CurveSeries {
    /// Build a new CurveSeries, validating all invariants.
    pub fn new(
        metadata: CurveMetadata,
        points: Vec<CurvePoint>,
    ) -> Result<Self, CurveProviderError> {
        if points.len() > metadata.expected_points as usize {
            return Err(CurveProviderError::InvariantViolation(format!(
                "{} points exceeds expected {}",
                points.len(),
                metadata.expected_points
            )));
        }
        let mut seen = std::collections::BTreeSet::new();
        for (i, pt) in points.iter().enumerate() {
            if pt.session_index >= metadata.expected_points {
                return Err(CurveProviderError::OutOfRangeSessionIndex(pt.session_index));
            }
            if !seen.insert(pt.session_index) {
                return Err(CurveProviderError::DuplicateSessionIndex(pt.session_index));
            }
            if pt.status == CurvePointStatus::Valid {
                match pt.value {
                    None => {
                        return Err(CurveProviderError::InvariantViolation(format!(
                            "Valid point at index {} has no value",
                            pt.session_index
                        )))
                    }
                    Some(v) if !v.is_finite() => {
                        return Err(CurveProviderError::InvalidNumericValue {
                            session_index: pt.session_index,
                        })
                    }
                    _ => {}
                }
            } else {
                if pt.value.is_some() {
                    return Err(CurveProviderError::InvariantViolation(format!(
                        "Non-valid point at index {} has a value",
                        pt.session_index
                    )));
                }
            }
            if i > 0 && pt.session_index <= points[i - 1].session_index {
                return Err(CurveProviderError::InvariantViolation(
                    "Points must be sorted by ascending session_index".into(),
                ));
            }
        }
        Ok(Self { metadata, points })
    }

    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }
    pub fn len(&self) -> usize {
        self.points.len()
    }

    /// Get the last valid value, if any.
    pub fn last_value(&self) -> Option<f64> {
        self.points.iter().rev().find_map(|p| p.value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta() -> CurveMetadata {
        CurveMetadata {
            symbol: "AAPL".into(),
            benchmark: "QQQ".into(),
            session_date: SessionDate {
                year: 2024,
                month: 1,
                day: 2,
            },
            expected_points: 390,
        }
    }

    fn pt(index: u16, value: Option<f64>, status: CurvePointStatus) -> CurvePoint {
        let minute = SessionMinute(index);
        match value {
            Some(v) => CurvePoint::valid(index, minute, v).unwrap(),
            None => CurvePoint::missing(index, minute, status),
        }
    }

    #[test]
    fn empty_series_ok() {
        let s = CurveSeries::new(meta(), vec![]).unwrap();
        assert!(s.is_empty());
    }

    #[test]
    fn valid_390_point_series() {
        let pts: Vec<_> = (0..390u16)
            .map(|i| pt(i, Some(i as f64 * 0.001), CurvePointStatus::Valid))
            .collect();
        let s = CurveSeries::new(meta(), pts).unwrap();
        assert_eq!(s.len(), 390);
    }

    #[test]
    fn unsorted_points_rejected() {
        let pts = vec![
            pt(1, Some(0.01), CurvePointStatus::Valid),
            pt(0, Some(0.02), CurvePointStatus::Valid),
        ];
        assert!(CurveSeries::new(meta(), pts).is_err());
    }

    #[test]
    fn duplicate_index_rejected() {
        let pts = vec![
            pt(5, Some(0.01), CurvePointStatus::Valid),
            pt(5, Some(0.02), CurvePointStatus::Valid),
        ];
        assert!(CurveSeries::new(meta(), pts).is_err());
    }

    #[test]
    fn out_of_range_index_rejected() {
        let pts = vec![pt(400, Some(0.01), CurvePointStatus::Valid)];
        assert!(CurveSeries::new(meta(), pts).is_err());
    }

    #[test]
    fn nan_rejected_at_point_construction() {
        assert!(CurvePoint::valid(0, SessionMinute(0), f64::NAN).is_err());
    }

    #[test]
    fn infinity_rejected() {
        assert!(CurvePoint::valid(0, SessionMinute(0), f64::INFINITY).is_err());
        assert!(CurvePoint::valid(0, SessionMinute(0), f64::NEG_INFINITY).is_err());
    }

    #[test]
    fn valid_with_none_rejected() {
        let pt = CurvePoint {
            session_index: 0,
            minute: SessionMinute(0),
            value: None,
            status: CurvePointStatus::Valid,
        };
        assert!(CurveSeries::new(meta(), vec![pt]).is_err());
    }

    #[test]
    fn non_valid_with_value_rejected() {
        let pt = CurvePoint {
            session_index: 0,
            minute: SessionMinute(0),
            value: Some(0.01),
            status: CurvePointStatus::MissingTrackedBar,
        };
        assert!(CurveSeries::new(meta(), vec![pt]).is_err());
    }

    #[test]
    fn last_value_returns_latest_valid() {
        let pts = vec![
            pt(0, Some(0.01), CurvePointStatus::Valid),
            pt(1, None, CurvePointStatus::MissingBenchmarkBar),
            pt(2, Some(0.03), CurvePointStatus::Valid),
        ];
        let s = CurveSeries::new(meta(), pts).unwrap();
        assert!((s.last_value().unwrap() - 0.03).abs() < 1e-12);
    }
}
