use super::policy::{NumericRange, ReferenceLineSpec, RenderStatus};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct RenderPoint {
    pub(crate) x: f64,
    pub(crate) y: f64,
}
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RenderSegment {
    pub(crate) points: Vec<RenderPoint>,
}
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TimelineRenderModel {
    pub(crate) exact_key: Option<crate::TimelineDatasetKey>,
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
