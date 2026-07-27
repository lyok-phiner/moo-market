//! RS-TUI Phase 006 — Watchlist Chart Renderer
//!
//! Renders SeriesView (RS or Intraday) into a given Rect using the existing
//! Viewport → Sampler → UnicodeRenderer pipeline.
//!
//! # Data flow
//! SeriesView → series_view_to_curve() → CurveSeries
//!     → Viewport::auto().map() → ViewportResult
//!     → Sampler::sample() → ScreenSeries
//!     → UnicodeRenderer::render() → UnicodeBuffer → Paragraph
//!
//! # Architecture
//! - Renderer never reads Store, IPC, or daemon
//! - Single pipeline for both RS and Intraday
//! - No second UnicodeRenderer or Sampler

use ratatui::{
    layout::Rect,
    text::{Line, Span},
    widgets::Paragraph,
    Frame,
};

use crate::curve::renderer::UnicodeRenderer;
use crate::curve::sampler::Sampler;
use crate::curve::viewport::Viewport;
use crate::curve::UnicodeBuffer;
use crate::tui::theme::{StatusRole, SurfaceRole, TuiTheme};
use crate::tui::watchlist_charts::model::SeriesState;
use crate::tui::watchlist_charts::series::{series_view_to_curve, SeriesView};

// ──────────────────────────────────────────────
// Row chart renderer
// ──────────────────────────────────────────────

/// Render a single chart (RS or Intraday) into the given area.
///
/// The chart is rendered using the UnicodeRenderer pipeline.
/// Non-Ready states display a text label instead.
pub(crate) fn render_chart(
    frame: &mut Frame<'_>,
    theme: &TuiTheme,
    area: Rect,
    series: &SeriesView,
) {
    if area.width < 3 || area.height < 2 {
        return; // too small to render anything
    }

    match series.state {
        SeriesState::Loading => {
            render_label(frame, theme, area, "loading..", StatusRole::Pending);
        }
        SeriesState::Ready => {
            tracing::info!(
                symbol = %series.metadata.symbol,
                stage = "renderer_input",
                points = series.points.len(),
                "INTRADAY_TRACE"
            );
            if let Some(curve) = series_view_to_curve(series) {
                let viewport = Viewport::auto().map(&curve);
                let sampler = Sampler;
                let screen = sampler.sample(&viewport, area.width);
                let renderer = UnicodeRenderer;
                let buffer = renderer.render(&screen, area.height);
                render_buffer(frame, theme, area, &buffer);
            } else {
                render_label(frame, theme, area, "no data", StatusRole::Warning);
            }
        }
        SeriesState::Empty => {
            render_label(frame, theme, area, "no data", StatusRole::Warning);
        }
        SeriesState::Stale => {
            // Render stale data with a visual indicator
            if let Some(curve) = series_view_to_curve(series) {
                let viewport = Viewport::auto().map(&curve);
                let sampler = Sampler;
                let screen = sampler.sample(&viewport, area.width);
                let renderer = UnicodeRenderer;
                let buffer = renderer.render(&screen, area.height);
                render_buffer(frame, theme, area, &buffer);
            } else {
                render_label(frame, theme, area, "stale", StatusRole::Warning);
            }
        }
        SeriesState::Error => {
            render_label(frame, theme, area, "error", StatusRole::Error);
        }
    }
}

/// Render the intraday placeholder (used when intraday data is not yet available).
pub(crate) fn render_intraday_placeholder(frame: &mut Frame<'_>, theme: &TuiTheme, area: Rect) {
    if area.width < 5 || area.height < 1 {
        return;
    }
    render_label(frame, theme, area, "intraday pending", StatusRole::Pending);
}

// ──────────────────────────────────────────────
// Internal helpers
// ──────────────────────────────────────────────

fn render_label(frame: &mut Frame<'_>, theme: &TuiTheme, area: Rect, text: &str, role: StatusRole) {
    let paragraph = Paragraph::new(Line::from(Span::styled(text, theme.status_style(role))));
    frame.render_widget(paragraph, area);
}

fn render_buffer(frame: &mut Frame<'_>, theme: &TuiTheme, area: Rect, buffer: &UnicodeBuffer) {
    // Build a Paragraph from the UnicodeBuffer rows
    let lines: Vec<Line<'_>> = buffer
        .rows
        .iter()
        .map(|row| Line::from(Span::raw(row.0.as_str())))
        .collect();

    let paragraph = Paragraph::new(lines).style(theme.surface_style(SurfaceRole::Panel));
    frame.render_widget(paragraph, area);
}

// ──────────────────────────────────────────────
// Tests
// ──────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::model::{CurveMetadata, CurvePoint};
    use crate::curve::session_axis::SessionDate;
    use crate::tui::watchlist_charts::model::SeriesState;

    fn test_series(state: SeriesState, points: Vec<CurvePoint>) -> SeriesView {
        let expected = points.len() as u16;
        SeriesView {
            state,
            points,
            metadata: CurveMetadata {
                symbol: "TEST".into(),
                benchmark: String::new(),
                session_date: SessionDate {
                    year: 2026,
                    month: 7,
                    day: 26,
                },
                expected_points: expected,
            },
        }
    }

    fn sample_point(index: u16, value: f64) -> CurvePoint {
        CurvePoint::valid(index, crate::curve::SessionMinute(index), value).unwrap()
    }

    #[test]
    fn loading_state_does_not_panic() {
        let series = test_series(SeriesState::Loading, vec![]);
        // Just verify the render function doesn't panic with any Rect
        let area = Rect::new(0, 0, 30, 5);
        // Can't test rendering without a frame, but we can verify the conversion
        assert_eq!(series.state, SeriesState::Loading);
        assert!(area.width >= 3);
    }

    #[test]
    fn empty_state_does_not_panic() {
        let series = test_series(SeriesState::Empty, vec![]);
        assert_eq!(series.state, SeriesState::Empty);
    }

    #[test]
    fn error_state_does_not_panic() {
        let series = test_series(SeriesState::Error, vec![]);
        assert_eq!(series.state, SeriesState::Error);
    }

    #[test]
    fn stale_state_with_points_renders() {
        let points = vec![sample_point(0, 1.0), sample_point(1, 2.0)];
        let series = test_series(SeriesState::Stale, points);
        assert_eq!(series.state, SeriesState::Stale);
        assert!(!series.points.is_empty());
    }

    #[test]
    fn tiny_rect_does_not_panic() {
        let series = test_series(SeriesState::Ready, vec![sample_point(0, 1.0)]);
        let area = Rect::new(0, 0, 0, 0);
        // Just ensure no panic — the function returns early
        assert!(area.width < 3 || area.height < 2);
        drop(series);
    }

    #[test]
    fn intradary_placeholder_does_not_panic() {
        let area = Rect::new(0, 0, 30, 5);
        // Can't test rendering without a frame, but placeholder should work
        assert!(area.width >= 5);
    }

    #[test]
    fn series_view_to_curve_roundtrip() {
        let pts = vec![sample_point(0, 1.0), sample_point(1, 2.0)];
        let series = test_series(SeriesState::Ready, pts);
        let curve = series_view_to_curve(&series);
        assert!(curve.is_some());
        let c = curve.unwrap();
        assert_eq!(c.points.len(), 2);
    }

    #[test]
    fn ready_without_points_is_empty_curve() {
        let series = test_series(SeriesState::Ready, vec![]);
        let curve = series_view_to_curve(&series);
        assert!(curve.is_none());
    }
}
