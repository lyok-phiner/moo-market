//! RS1m Phase CV6 — Curve Dashboard Widget.
//!
//! Integrates UnicodeBuffer into the TUI. Consumes only immutable rendering output.
//! No access to RSStore, SessionCache, CurveProvider, Viewport, Sampler, or Renderer.

use std::cell::Cell;

use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Wrap},
    Frame,
};

use crate::curve::{CurveMetadata, UnicodeBuffer};
use crate::tui::theme::{StatusRole, TextRole, TuiTheme};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurveDashboardState {
    Empty,
    Ready,
}

/// TUI curve dashboard widget. Consumes only UnicodeBuffer + CurveMetadata.
#[derive(Debug, Clone)]
pub struct CurveDashboardWidget {
    buffer: Option<UnicodeBuffer>,
    metadata: Option<CurveMetadata>,
    state: Cell<CurveDashboardState>,
}

impl CurveDashboardWidget {
    pub fn new() -> Self {
        Self {
            buffer: None,
            metadata: None,
            state: Cell::new(CurveDashboardState::Empty),
        }
    }

    pub fn set_data(&mut self, buffer: UnicodeBuffer, metadata: CurveMetadata) {
        self.buffer = Some(buffer);
        self.metadata = Some(metadata);
        self.state.set(CurveDashboardState::Ready);
    }

    pub fn clear(&mut self) {
        self.buffer = None;
        self.metadata = None;
        self.state.set(CurveDashboardState::Empty);
    }
    pub fn state(&self) -> CurveDashboardState {
        self.state.get()
    }
    pub fn has_data(&self) -> bool {
        self.buffer.is_some()
    }

    pub fn render(&self, frame: &mut Frame<'_>, area: Rect, theme: &'static TuiTheme) {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(1),
                Constraint::Min(3),
                Constraint::Length(1),
            ])
            .split(area);
        self.render_header(frame, chunks[0], theme);
        self.render_body(frame, chunks[1], theme);
        self.render_footer(frame, chunks[2], theme);
    }

    fn render_header(&self, frame: &mut Frame<'_>, area: Rect, theme: &'static TuiTheme) {
        let text = match &self.metadata {
            Some(m) => Line::from(Span::styled(
                format!(
                    " {}  Benchmark: {}  {}",
                    m.symbol,
                    m.benchmark,
                    fmt_date(&m.session_date)
                ),
                theme.text_style(TextRole::Title),
            )),
            None => Line::from(Span::raw(" RS1m Curve ")),
        };
        frame.render_widget(Paragraph::new(text), area);
    }

    fn render_body(&self, frame: &mut Frame<'_>, area: Rect, theme: &'static TuiTheme) {
        match &self.buffer {
            Some(buf) => {
                let lines: Vec<Line<'_>> = buf
                    .rows
                    .iter()
                    .map(|r| Line::from(Span::raw(&r.0)))
                    .collect();
                frame.render_widget(
                    Paragraph::new(lines).block(Block::default().borders(Borders::NONE)),
                    area,
                );
            }
            None => {
                frame.render_widget(
                    Paragraph::new(" (awaiting data...) ")
                        .style(theme.status_style(StatusRole::Pending))
                        .wrap(Wrap { trim: true }),
                    area,
                );
            }
        }
    }

    fn render_footer(&self, frame: &mut Frame<'_>, area: Rect, theme: &'static TuiTheme) {
        let text = match &self.buffer {
            Some(buf) => Line::from(Span::styled(
                format!(" Rendered: {}×{}", buf.width, buf.height),
                theme.text_style(TextRole::Secondary),
            )),
            None => Line::from(Span::raw("")),
        };
        frame.render_widget(Paragraph::new(text), area);
    }
}

impl Default for CurveDashboardWidget {
    fn default() -> Self {
        Self::new()
    }
}

fn fmt_date(d: &crate::curve::SessionDate) -> String {
    format!("{:04}-{:02}-{:02}", d.year, d.month, d.day)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::{CurvePoint, CurveSeries, Sampler, SessionDate, SessionMinute, Viewport};

    fn meta() -> CurveMetadata {
        CurveMetadata {
            symbol: "AAPL".into(),
            benchmark: "QQQ".into(),
            session_date: SessionDate {
                year: 2026,
                month: 7,
                day: 24,
            },
            expected_points: 390,
        }
    }
    fn series() -> CurveSeries {
        let pts: Vec<_> = (0..390)
            .map(|i| {
                CurvePoint::valid(i, SessionMinute(i), (i as f64 * 0.0001).sin() * 0.005).unwrap()
            })
            .collect();
        CurveSeries::new(meta(), pts).unwrap()
    }
    fn buf() -> (UnicodeBuffer, CurveMetadata) {
        let s = series();
        let v = Viewport::auto().map(&s);
        let sc = Sampler.sample(&v, 80);
        (crate::curve::UnicodeRenderer.render(&sc, 20), s.metadata)
    }

    #[test]
    fn new_empty() {
        assert_eq!(
            CurveDashboardWidget::new().state(),
            CurveDashboardState::Empty
        );
    }
    #[test]
    fn set_ready() {
        let mut w = CurveDashboardWidget::new();
        let (b, m) = buf();
        w.set_data(b, m);
        assert_eq!(w.state(), CurveDashboardState::Ready);
    }
    #[test]
    fn clear_works() {
        let mut w = CurveDashboardWidget::new();
        let (b, m) = buf();
        w.set_data(b, m);
        w.clear();
        assert_eq!(w.state(), CurveDashboardState::Empty);
    }
    #[test]
    fn has_data_true() {
        let mut w = CurveDashboardWidget::new();
        let (b, m) = buf();
        w.set_data(b, m);
        assert!(w.has_data());
    }
    #[test]
    fn deterministic() {
        let (b1, _) = buf();
        let (b2, _) = buf();
        assert_eq!(b1.rows.len(), b2.rows.len());
    }
}
