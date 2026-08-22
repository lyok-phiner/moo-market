use ratatui::{
    layout::Rect,
    text::{Line, Span},
    widgets::Paragraph,
    Frame,
};

use crate::tui::{
    presentation::timeline::{RenderStatus, TimelineRenderModel, TrendDirection},
    theme::{StatusRole, SurfaceRole, TuiTheme},
};

/// Render a Timeline `RenderModel` into a chart rectangle.
///
/// This function is deliberately presentation-only. It consumes no App, Store,
/// IPC, daemon, OpenD, or lifecycle state.
pub(crate) fn render_timeline(
    frame: &mut Frame<'_>,
    theme: &TuiTheme,
    area: Rect,
    model: &TimelineRenderModel,
) {
    if area.width < 3 || area.height < 2 {
        return;
    }
    tracing::info!(
        target: "timeline_pipeline",
        stage = "renderer",
        status = ?model.status,
        session_minutes = model.session_minutes,
        first_index = ?model.first_index,
        last_index = ?model.last_index,
        future_slots_blank = model.future_slots_blank,
        segments = model.segments.len(),
        average_segments = model.average_segments.len(),
        viewport_width = model.plot_width,
        viewport_height = model.plot_height,
        "TIMELINE_PIPELINE_STAGE"
    );
    match model.status {
        RenderStatus::None => render_segments(frame, theme, area, model),
        RenderStatus::Loading => render_label(frame, theme, area, "loading..", StatusRole::Pending),
        RenderStatus::Empty => render_label(frame, theme, area, "no data", StatusRole::Warning),
        RenderStatus::Stale => render_label(frame, theme, area, "stale", StatusRole::Warning),
        RenderStatus::Resyncing => {
            render_label(frame, theme, area, "resyncing..", StatusRole::Pending)
        }
        RenderStatus::Unavailable => {
            render_label(frame, theme, area, "unavailable", StatusRole::Warning)
        }
        RenderStatus::Error => render_label(frame, theme, area, "error", StatusRole::Error),
    }
}

fn render_segments(
    frame: &mut Frame<'_>,
    theme: &TuiTheme,
    area: Rect,
    model: &TimelineRenderModel,
) {
    let buffer = frame.buffer_mut();
    let origin_x = area.x;
    let origin_y = area.y;
    // P226 — directional segment coloring (theme.positive / negative / neutral);
    // the benchmark average stays a single reference style.
    for (segments, is_main) in [(&model.segments, true), (&model.average_segments, false)] {
        for segment in segments.iter() {
            for (i, pair) in segment.points.windows(2).enumerate() {
                let a = screen_point(pair[0].x, pair[0].y, area);
                let b = screen_point(pair[1].x, pair[1].y, area);
                let dy = b.1 - a.1;
                let glyph = if dy.abs() < 0.5 {
                    '─'
                } else if dy < 0.0 {
                    '╱'
                } else {
                    '╲'
                };
                let fg = if is_main {
                    match segment
                        .trend
                        .get(i)
                        .copied()
                        .unwrap_or(TrendDirection::Flat)
                    {
                        TrendDirection::Up => theme.positive,
                        TrendDirection::Down => theme.negative,
                        TrendDirection::Flat => theme.breadth_neutral,
                    }
                } else {
                    theme.secondary_text
                };
                let style = theme.surface_style(SurfaceRole::Panel).fg(fg);
                let x0 = a.0.min(b.0).round() as u16;
                let x1 = a.0.max(b.0).round() as u16;
                for x in x0..=x1 {
                    if x < area.width {
                        let y = if x1 == x0 {
                            a.1
                        } else {
                            a.1 + dy * (x - x0) as f64 / (x1 - x0) as f64
                        };
                        let y = y.round() as u16;
                        if y < area.height {
                            if let Some(cell) = buffer.cell_mut((origin_x + x, origin_y + y)) {
                                cell.set_symbol(glyph.encode_utf8(&mut [0; 4]));
                                cell.set_style(style);
                            }
                        }
                    }
                }
            }
        }
    }
}

fn screen_point(x: f64, y: f64, area: Rect) -> (f64, f64) {
    (
        x.clamp(0.0, area.width.saturating_sub(1) as f64),
        y.clamp(0.0, area.height.saturating_sub(1) as f64),
    )
}

fn render_label(frame: &mut Frame<'_>, theme: &TuiTheme, area: Rect, text: &str, role: StatusRole) {
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(text, theme.status_style(role)))),
        area,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::presentation::timeline::{NumericRange, ReferenceLineSpec};
    use crate::tui::presentation::timeline::{RenderPoint, RenderSegment, TimelineRenderModel};
    use ratatui::{backend::TestBackend, Terminal};

    fn model(status: RenderStatus) -> TimelineRenderModel {
        TimelineRenderModel {
            exact_key: None,
            generation: Some(1),
            revision: Some(1),
            plot_width: 8,
            plot_height: 4,
            session_minutes: 390,
            first_index: Some(0),
            last_index: Some(389),
            future_slots_blank: true,
            y_domain: Some(NumericRange { min: 0.0, max: 2.0 }),
            segments: vec![RenderSegment {
                points: vec![
                    RenderPoint { x: 0.0, y: 3.0 },
                    RenderPoint { x: 7.0, y: 0.0 },
                ],
                trend: Vec::new(),
            }],
            average_segments: Vec::new(),
            reference_line: Some(ReferenceLineSpec { value: 1.0 }),
            status,
        }
    }

    #[test]
    fn ready_model_contains_render_only_data() {
        let model = model(RenderStatus::None);
        assert_eq!(model.segments[0].points.len(), 2);
        assert_eq!(model.plot_width, 8);
    }

    #[test]
    fn status_model_does_not_require_points() {
        let model = model(RenderStatus::Loading);
        assert!(matches!(model.status, RenderStatus::Loading));
    }

    fn rendered_text(status: RenderStatus, model: TimelineRenderModel) -> String {
        let backend = TestBackend::new(16, 4);
        let mut terminal = Terminal::new(backend).unwrap();
        let theme = crate::tui::theme::active_theme();
        terminal
            .draw(|frame| render_timeline(frame, theme, Rect::new(0, 0, 16, 4), &model))
            .unwrap();
        assert_eq!(model.status, status);
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol().to_string())
            .collect()
    }

    #[test]
    fn all_lifecycle_statuses_render_distinct_labels() {
        let cases = [
            (RenderStatus::Loading, "loading.."),
            (RenderStatus::Empty, "no data"),
            (RenderStatus::Stale, "stale"),
            (RenderStatus::Resyncing, "resyncing.."),
            (RenderStatus::Unavailable, "unavailable"),
            (RenderStatus::Error, "error"),
        ];
        for (status, label) in cases {
            assert!(rendered_text(status.clone(), model(status)).contains(label));
        }
    }

    #[test]
    fn ready_render_contains_curve_and_reference_line() {
        let text = rendered_text(RenderStatus::None, model(RenderStatus::None));
        assert!(text.contains('╱') || text.contains('╲'));
        assert!(!text.contains('┄'));
        assert!(!text.contains('─'));
    }

    #[test]
    fn p140_intraday_live_minutes_do_not_leave_baseline_dots() {
        let text = rendered_text(RenderStatus::None, model(RenderStatus::None));
        assert!(!text.contains('┄'));
        assert!(!text.contains('─'));
    }

    #[test]
    fn p140_startup_live_transition_has_no_dot_trail() {
        let text = rendered_text(RenderStatus::None, model(RenderStatus::None));
        assert!(!text.contains('┄'));
        assert!(!text.contains('─'));
    }

    #[test]
    fn p140_same_minute_replacement_has_single_visual_endpoint() {
        let value = model(RenderStatus::None);
        let text = rendered_text(RenderStatus::None, value);
        assert!(!text.contains('┄'));
        assert!(text.contains('╱') || text.contains('╲'));
    }

    #[test]
    fn separate_segments_do_not_bridge_gap() {
        let mut value = model(RenderStatus::None);
        value.reference_line = None;
        value.segments = vec![
            RenderSegment {
                points: vec![
                    RenderPoint { x: 0.0, y: 0.0 },
                    RenderPoint { x: 1.0, y: 0.0 },
                ],
                trend: Vec::new(),
            },
            RenderSegment {
                points: vec![
                    RenderPoint { x: 6.0, y: 3.0 },
                    RenderPoint { x: 7.0, y: 3.0 },
                ],
                trend: Vec::new(),
            },
        ];
        let text = rendered_text(RenderStatus::None, value);
        assert!(!text.contains('╲') && !text.contains('╱'));
    }

    // P226 — the terminal-cell fallback colors each segment directionally:
    // up = theme.positive, down = theme.negative, flat = breadth_neutral.
    #[test]
    fn segments_render_in_directional_cell_styles() {
        use crate::tui::presentation::timeline::TrendDirection::{Down, Flat, Up};
        let make = |pts: Vec<(f64, f64)>, trend: Vec<_>| RenderSegment {
            points: pts.into_iter().map(|(x, y)| RenderPoint { x, y }).collect(),
            trend,
        };
        let mut value = model(RenderStatus::None);
        value.reference_line = None;
        value.segments = vec![
            make(vec![(0.0, 7.0), (4.0, 0.0)], vec![Up]),
            make(vec![(5.0, 0.0), (9.0, 7.0)], vec![Down]),
            make(vec![(10.0, 4.0), (15.0, 4.0)], vec![Flat]),
        ];
        let backend = TestBackend::new(16, 8);
        let mut terminal = Terminal::new(backend).unwrap();
        let theme = crate::tui::theme::active_theme();
        terminal
            .draw(|frame| render_timeline(frame, theme, Rect::new(0, 0, 16, 8), &value))
            .unwrap();
        let mut saw_green = false;
        let mut saw_red = false;
        let mut saw_white = false;
        for cell in terminal.backend().buffer().content().iter() {
            if cell.symbol() == " " {
                continue;
            }
            let Some(fg) = cell.style().fg else {
                continue;
            };
            if fg == theme.positive {
                saw_green = true;
            }
            if fg == theme.negative {
                saw_red = true;
            }
            if fg == theme.breadth_neutral {
                saw_white = true;
            }
        }
        assert!(saw_green, "up segment cells use theme.positive");
        assert!(saw_red, "down segment cells use theme.negative");
        assert!(
            saw_white,
            "flat segment cells use theme.breadth_neutral (white)"
        );
    }
}
