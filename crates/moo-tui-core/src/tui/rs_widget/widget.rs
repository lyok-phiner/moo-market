use std::cell::Cell;

use crate::tui_renderer::RenderBuffer;

/// Lifecycle state for the curve widget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WidgetState {
    Empty,
    Ready,
    NeedsResize,
}

/// A TUI widget that presents a pre-computed RenderBuffer.
/// The widget consumes only RenderBuffer — no data access.
#[derive(Debug, Clone)]
pub struct CurveWidget {
    buffer: Option<RenderBuffer>,
    state: Cell<WidgetState>,
    pending_resize: Cell<bool>,
}

impl CurveWidget {
    pub fn new() -> Self {
        Self {
            buffer: None,
            state: Cell::new(WidgetState::Empty),
            pending_resize: Cell::new(false),
        }
    }

    pub fn set_buffer(&mut self, buffer: RenderBuffer) {
        self.state.set(WidgetState::Ready);
        self.buffer = Some(buffer);
    }

    pub fn clear(&mut self) {
        self.buffer = None;
        self.state.set(WidgetState::Empty);
    }

    pub fn mark_resize(&self) {
        self.pending_resize.set(true);
        self.state.set(WidgetState::NeedsResize);
    }

    pub fn clear_resize(&self) {
        self.pending_resize.set(false);
        if self.state.get() == WidgetState::NeedsResize {
            self.state.set(if self.buffer.is_some() {
                WidgetState::Ready
            } else {
                WidgetState::Empty
            });
        }
    }

    pub fn state(&self) -> WidgetState {
        self.state.get()
    }
    pub fn needs_resize(&self) -> bool {
        self.pending_resize.get()
    }
    pub fn has_data(&self) -> bool {
        self.buffer.is_some()
    }

    pub fn to_lines(&self) -> Vec<ratatui::text::Line<'static>> {
        match &self.buffer {
            Some(buf) => buf
                .lines
                .iter()
                .map(|line| ratatui::text::Line::from(line.clone()))
                .collect(),
            None => vec![ratatui::text::Line::from("(no data)")],
        }
    }

    pub fn render(&self) -> ratatui::widgets::Paragraph<'_> {
        let lines = self.to_lines();
        ratatui::widgets::Paragraph::new(lines)
            .block(
                ratatui::widgets::Block::default()
                    .borders(ratatui::widgets::Borders::ALL)
                    .title("RS1m Curve"),
            )
            .style(ratatui::style::Style::default())
    }
}

impl Default for CurveWidget {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_buffer(width: u16, height: u16, fill: char) -> RenderBuffer {
        let lines: Vec<String> = (0..height)
            .map(|_| fill.to_string().repeat(width as usize))
            .collect();
        RenderBuffer {
            lines,
            width,
            height,
        }
    }

    #[test]
    fn widget_initial_state_is_empty() {
        let w = CurveWidget::new();
        assert_eq!(w.state(), WidgetState::Empty);
    }
    #[test]
    fn widget_becomes_ready_after_set_buffer() {
        let mut w = CurveWidget::new();
        w.set_buffer(make_buffer(80, 20, '.'));
        assert_eq!(w.state(), WidgetState::Ready);
    }
    #[test]
    fn widget_clear_resets_state() {
        let mut w = CurveWidget::new();
        w.set_buffer(make_buffer(10, 5, '.'));
        w.clear();
        assert_eq!(w.state(), WidgetState::Empty);
    }
    #[test]
    fn widget_to_lines_returns_content() {
        let mut w = CurveWidget::new();
        w.set_buffer(make_buffer(5, 3, 'X'));
        assert_eq!(w.to_lines().len(), 3);
    }
    #[test]
    fn empty_widget_shows_no_data() {
        let w = CurveWidget::new();
        assert_eq!(w.to_lines()[0].to_string(), "(no data)");
    }
    #[test]
    fn resize_lifecycle() {
        let w = CurveWidget::new();
        w.mark_resize();
        assert!(w.needs_resize());
        w.clear_resize();
        assert!(!w.needs_resize());
    }
    #[test]
    fn deterministic_refresh() {
        let mut w = CurveWidget::new();
        w.set_buffer(make_buffer(3, 2, 'A'));
        assert_eq!(w.to_lines(), w.to_lines());
    }
}
