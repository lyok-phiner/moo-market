use crate::tui::rs_widget::CurveWidget;

use ratatui::{
    layout::Rect,
    widgets::{Block, Borders, Paragraph},
    Frame,
};

/// Configuration for the RS curve panel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RSCurvePanelConfig {
    pub visible: bool,
    pub width_ratio: u16,
    pub height_ratio: u16,
}

impl Default for RSCurvePanelConfig {
    fn default() -> Self {
        Self {
            visible: true,
            width_ratio: 100,
            height_ratio: 30,
        }
    }
}

/// Render the RS curve panel into the given frame area.
///
/// The panel is rendered only when:
/// - `config.visible` is true
/// - `widget` has data
/// - `area` is large enough (at least 10x5 chars)
pub fn render_rs_curve_panel(
    frame: &mut Frame<'_>,
    widget: &CurveWidget,
    config: &RSCurvePanelConfig,
    area: Rect,
) {
    if !config.visible || area.width < 10 || area.height < 5 {
        return;
    }

    if !widget.has_data() {
        let paragraph = Paragraph::new("RS1m: awaiting data...")
            .block(Block::default().borders(Borders::ALL).title("RS1m Curve"));
        frame.render_widget(paragraph, area);
        return;
    }

    let paragraph = widget.render();
    frame.render_widget(paragraph, area);
}

/// Refresh scheduling helper.
/// Returns whether a refresh should be triggered based on elapsed time.
#[derive(Debug, Clone, Copy)]
pub struct RefreshScheduler {
    last_refresh_ms: u64,
    interval_ms: u64,
}

impl RefreshScheduler {
    pub fn new(interval_ms: u64) -> Self {
        Self {
            last_refresh_ms: 0,
            interval_ms,
        }
    }

    /// Check if a refresh should be triggered, and update the timer.
    pub fn should_refresh(&mut self, now_ms: u64) -> bool {
        if now_ms.saturating_sub(self.last_refresh_ms) >= self.interval_ms {
            self.last_refresh_ms = now_ms;
            true
        } else {
            false
        }
    }

    pub fn reset(&mut self) {
        self.last_refresh_ms = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_defaults() {
        let cfg = RSCurvePanelConfig::default();
        assert!(cfg.visible);
        assert_eq!(cfg.width_ratio, 100);
    }

    #[test]
    fn refresh_scheduler_triggers_at_interval() {
        let mut sched = RefreshScheduler::new(1000);
        assert!(sched.should_refresh(1000)); // first call always refreshes
        assert!(!sched.should_refresh(1500)); // not yet 1000ms since last
        assert!(!sched.should_refresh(1999));
        assert!(sched.should_refresh(2000)); // 1000ms elapsed
    }

    #[test]
    fn refresh_scheduler_reset() {
        let mut sched = RefreshScheduler::new(500);
        assert!(sched.should_refresh(500));
        sched.reset();
        assert!(sched.should_refresh(501)); // reset triggers immediate refresh
    }
}
