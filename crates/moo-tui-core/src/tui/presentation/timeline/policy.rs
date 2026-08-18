use super::{TimelineWidgetModel, TimelineWidgetStatus};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReferenceMode {
    PreviousClose,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RangeMode {
    DataWithPadding,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PaddingMode {
    Standard,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AxisLabelDensity {
    Sparse,
    Normal,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LabelVisibility {
    pub(crate) show_reference: bool,
    pub(crate) show_latest: bool,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct NumericRange {
    pub(crate) min: f64,
    pub(crate) max: f64,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ReferenceLineSpec {
    pub(crate) value: f64,
}
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum RenderStatus {
    None,
    Loading,
    Empty,
    Stale,
    Resyncing,
    Unavailable,
    Error,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct TimelinePresentationPolicy {
    pub(crate) reference_mode: ReferenceMode,
    pub(crate) range_mode: RangeMode,
    pub(crate) padding_mode: PaddingMode,
    pub(crate) axis_density: AxisLabelDensity,
    pub(crate) label_visibility: LabelVisibility,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TimelinePresentationSpec {
    pub(crate) y_domain: Option<NumericRange>,
    pub(crate) reference_line: Option<ReferenceLineSpec>,
    pub(crate) axis_density: AxisLabelDensity,
    pub(crate) label_visibility: LabelVisibility,
    pub(crate) status: RenderStatus,
}

impl Default for TimelinePresentationPolicy {
    fn default() -> Self {
        Self {
            reference_mode: ReferenceMode::PreviousClose,
            range_mode: RangeMode::DataWithPadding,
            padding_mode: PaddingMode::Standard,
            axis_density: AxisLabelDensity::Normal,
            label_visibility: LabelVisibility {
                show_reference: true,
                show_latest: true,
            },
        }
    }
}

impl TimelinePresentationPolicy {
    pub(crate) fn derive(&self, model: &TimelineWidgetModel) -> TimelinePresentationSpec {
        let y_domain = match self.range_mode {
            RangeMode::DataWithPadding => {
                if model.previous_close.is_some() {
                    symmetric_previous_close_range(model, self.padding_mode)
                } else {
                    padded_range(model.raw_min, model.raw_max, self.padding_mode)
                }
            }
        };
        let reference_line = match self.reference_mode {
            ReferenceMode::PreviousClose => model
                .previous_close
                .filter(|value| value.is_finite())
                .map(|value| ReferenceLineSpec { value }),
        };
        let status = match model.status {
            TimelineWidgetStatus::Loading => RenderStatus::Loading,
            TimelineWidgetStatus::Ready => RenderStatus::None,
            TimelineWidgetStatus::ReadyEmpty => RenderStatus::Empty,
            TimelineWidgetStatus::Stale => RenderStatus::Stale,
            TimelineWidgetStatus::Resyncing => RenderStatus::Resyncing,
            TimelineWidgetStatus::Unavailable => RenderStatus::Unavailable,
            TimelineWidgetStatus::Error => RenderStatus::Error,
        };
        if moo::timeline_handoff_trace::enabled() {
            let reason = match model.status {
                TimelineWidgetStatus::Loading => "state_loading",
                TimelineWidgetStatus::Error => "state_error",
                TimelineWidgetStatus::ReadyEmpty => "snapshot_zero_points",
                _ if y_domain.is_none() => "missing_domain",
                _ => "ready",
            };
            tracing::info!(
                target: "timeline_handoff",
                selected_symbol = %model.symbol.code,
                model_status = ?model.status,
                point_count = model.ordered_points.len(),
                has_domain = y_domain.is_some(),
                generation = ?model.generation,
                revision = ?model.revision,
                reason,
                "TIMELINE_HANDOFF_PRESENTATION"
            );
        }
        tracing::info!(
            target: "timeline_pipeline",
            stage = "presentation_spec",
            symbol = %model.symbol.code,
            widget_status = ?model.status,
            render_status = ?status,
            points = model.ordered_points.len(),
            has_domain = y_domain.is_some(),
            "TIMELINE_PIPELINE_STAGE"
        );
        TimelinePresentationSpec {
            y_domain,
            reference_line,
            axis_density: self.axis_density,
            label_visibility: self.label_visibility,
            status,
        }
    }
}

fn symmetric_previous_close_range(
    model: &TimelineWidgetModel,
    mode: PaddingMode,
) -> Option<NumericRange> {
    if let Some(previous_close) = model
        .previous_close
        .filter(|value| value.is_finite() && *value > 0.0)
    {
        let maximum_percent = model
            .ordered_points
            .iter()
            .filter(|point| point.valid && point.price.is_finite())
            .map(|point| ((point.price - previous_close) / previous_close).abs())
            .fold(0.0, f64::max);
        let percent = (maximum_percent * 1.05).max(0.005);
        return Some(NumericRange {
            min: previous_close * (1.0 - percent),
            max: previous_close * (1.0 + percent),
        });
    }
    padded_range(model.raw_min, model.raw_max, mode)
}

fn padded_range(min: Option<f64>, max: Option<f64>, _mode: PaddingMode) -> Option<NumericRange> {
    let (min, max) = (min?, max?);
    if !min.is_finite() || !max.is_finite() {
        return None;
    }
    let span = max - min;
    let base = min.abs().max(max.abs()).max(1.0);
    let padding = if span == 0.0 {
        base * 0.005
    } else {
        (span * 0.05).max(base * 0.001)
    };
    Some(NumericRange {
        min: min - padding,
        max: max + padding,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::presentation::timeline::{
        TimelineWidgetModel, TimelineWidgetStatus, WidgetPoint,
    };
    use moo::{Market, Security};

    fn model(prices: &[f64], previous: Option<f64>) -> TimelineWidgetModel {
        TimelineWidgetModel {
            symbol: Security::new(Market::Us, "AAPL"),
            display_name: "AAPL".into(),
            trading_date: Some("2026-07-28".into()),
            session_label: Some("RTH".into()),
            session_minutes: 390,
            status: TimelineWidgetStatus::Ready,
            previous_close: previous,
            ordered_points: prices
                .iter()
                .enumerate()
                .map(|(index, price)| WidgetPoint {
                    timestamp: String::new(),
                    session_index: Some(index as u16),
                    price: *price,
                    average_price: None,
                    volume: None,
                    valid: true,
                })
                .collect(),
            latest_price: prices.last().copied(),
            price_change: None,
            price_change_percent: None,
            raw_min: prices.iter().copied().reduce(f64::min),
            raw_max: prices.iter().copied().reduce(f64::max),
            generation: Some(1),
            revision: Some(1),
            completed_revision: Some(1),
            live_revision: Some(0),
            forming_minute: None,
            tail_value: None,
        }
    }
    #[test]
    fn multi_point_range_is_padded() {
        let spec =
            TimelinePresentationPolicy::default().derive(&model(&[100.0, 110.0], Some(99.0)));
        assert_eq!(
            spec.y_domain,
            Some(NumericRange {
                min: 87.45,
                max: 110.55
            })
        );
    }
    #[test]
    fn constant_range_is_nonzero() {
        let spec = TimelinePresentationPolicy::default().derive(&model(&[100.0, 100.0], None));
        assert!(spec.y_domain.unwrap().max > spec.y_domain.unwrap().min);
    }
    #[test]
    fn empty_has_no_range_and_empty_status() {
        let mut m = model(&[], None);
        m.status = TimelineWidgetStatus::ReadyEmpty;
        let spec = TimelinePresentationPolicy::default().derive(&m);
        assert_eq!(spec.y_domain, None);
        assert_eq!(spec.status, RenderStatus::Empty);
    }
    #[test]
    fn previous_close_is_only_reference_source() {
        let spec = TimelinePresentationPolicy::default().derive(&model(&[100.0], Some(99.0)));
        assert_eq!(spec.reference_line, Some(ReferenceLineSpec { value: 99.0 }));
        assert!(spec.y_domain.unwrap().min < 99.0);
        assert!(spec.y_domain.unwrap().max > 99.0);
    }
}
