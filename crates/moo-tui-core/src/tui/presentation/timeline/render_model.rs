use super::policy::{NumericRange, ReferenceLineSpec, RenderStatus};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TrendDirection {
    Up,
    Down,
    Flat,
}

/// P226 — directional comparison of two adjacent RS values (numeric, not
/// sign-based). Within a contiguous valid segment `prev`/`next` are finite.
pub(crate) fn trend_direction(prev: f64, next: f64) -> TrendDirection {
    match prev.partial_cmp(&next) {
        Some(std::cmp::Ordering::Less) => TrendDirection::Up,
        Some(std::cmp::Ordering::Greater) => TrendDirection::Down,
        _ => TrendDirection::Flat,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct RenderPoint {
    pub(crate) x: f64,
    pub(crate) y: f64,
}
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RenderSegment {
    pub(crate) points: Vec<RenderPoint>,
    /// P226 — per-adjacent-pair direction: `trend[i]` is the direction of
    /// `points[i] -> points[i+1]` (length == points.len()-1 for a contiguous
    /// run). Hand-built test models with empty `trend` render as Flat/neutral.
    pub(crate) trend: Vec<TrendDirection>,
}
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TimelineRenderModel {
    pub(crate) exact_key: Option<moo::TimelineDatasetKey>,
    pub(crate) generation: Option<u64>,
    pub(crate) revision: Option<u64>,
    pub(crate) plot_width: u16,
    pub(crate) plot_height: u16,
    pub(crate) session_minutes: u16,
    pub(crate) first_index: Option<u16>,
    pub(crate) last_index: Option<u16>,
    pub(crate) future_slots_blank: bool,
    pub(crate) y_domain: Option<NumericRange>,
    pub(crate) segments: Vec<RenderSegment>,
    pub(crate) average_segments: Vec<RenderSegment>,
    pub(crate) reference_line: Option<ReferenceLineSpec>,
    pub(crate) status: RenderStatus,
}

#[cfg(test)]
mod tests {
    use super::*;

    // P226 — direction is numeric, not sign-based.
    #[test]
    fn trend_direction_is_numeric_not_sign_based() {
        assert_eq!(trend_direction(1.0, 2.0), TrendDirection::Up);
        assert_eq!(trend_direction(2.0, 1.0), TrendDirection::Down);
        assert_eq!(trend_direction(1.0, 1.0), TrendDirection::Flat);
        assert_eq!(trend_direction(-2.0, -1.0), TrendDirection::Up);
        assert_eq!(trend_direction(-1.0, -2.0), TrendDirection::Down);
        assert_eq!(trend_direction(-1.0, -1.0), TrendDirection::Flat);
    }

    // P226 — a 5-value sequence yields exactly 4 segment directions, changing at
    // turning points.
    #[test]
    fn segment_sequence_directions() {
        let values = [1.00, 1.10, 1.05, 1.05, 1.20];
        let dirs: Vec<TrendDirection> = values
            .windows(2)
            .map(|pair| trend_direction(pair[0], pair[1]))
            .collect();
        assert_eq!(
            dirs,
            vec![
                TrendDirection::Up,
                TrendDirection::Down,
                TrendDirection::Flat,
                TrendDirection::Up
            ],
            "exactly 4 segments"
        );
    }
}
