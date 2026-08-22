mod geometry;
mod policy;
mod render_model;
mod rs_adapter;
mod selector;
mod widget_model;

pub(crate) use geometry::{TimelineGeometryAdapter, ViewportSize};
pub(crate) use policy::{
    AxisLabelDensity, LabelVisibility, NumericRange, PaddingMode, RangeMode, ReferenceLineSpec,
    ReferenceMode, RenderStatus, TimelinePresentationPolicy, TimelinePresentationSpec,
};
pub(crate) use render_model::{
    trend_direction, RenderPoint, RenderSegment, TimelineRenderModel, TrendDirection,
};
pub(crate) use rs_adapter::{
    adaptive_rs_y_domain, aggregate_rs_to_min3, format_rs_value, rs_chart_header,
    rs_chart_title_data, rs_chart_title_line, rs_header_visible, rs_intraday_render_model,
    rs_pixel_rows, RsChartHeader, RsChartTitleData, RS_HEADER_ROWS, RS_MIN3_SESSION_SLOTS,
    RS_SESSION_MINUTES,
};
pub(crate) use selector::{select_timeline_widget, select_timeline_widget_for_key};
pub(crate) use widget_model::{
    select_timeline_widget_cached, TimelineWidgetCache, TimelineWidgetModel, TimelineWidgetStatus,
    WidgetPoint,
};
