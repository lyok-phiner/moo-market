use std::cell::Cell;

use crate::watchlist_runtime::{RankedEntry, RankingResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WatchlistWidgetState {
    Empty,
    Ready,
}

/// TUI watchlist widget that renders RankingResult.
/// Consumes only RankingResult — no direct service/data/store access.
#[derive(Debug, Clone)]
pub struct WatchlistWidget {
    result: Option<RankingResult>,
    selected_index: Cell<Option<usize>>,
    state: Cell<WatchlistWidgetState>,
}

impl WatchlistWidget {
    pub fn new() -> Self {
        Self {
            result: None,
            selected_index: Cell::new(None),
            state: Cell::new(WatchlistWidgetState::Empty),
        }
    }

    pub fn set_result(&mut self, result: RankingResult) {
        self.state.set(WatchlistWidgetState::Ready);
        let len = result.ranked.len();
        self.result = Some(result);
        if let Some(idx) = self.selected_index.get() {
            if idx >= len {
                self.selected_index.set(None);
            }
        }
    }

    pub fn clear(&mut self) {
        self.result = None;
        self.selected_index.set(None);
        self.state.set(WatchlistWidgetState::Empty);
    }
    pub fn state(&self) -> WatchlistWidgetState {
        self.state.get()
    }
    pub fn has_data(&self) -> bool {
        self.result.is_some()
    }

    pub fn select_index(&self, idx: usize) {
        if let Some(ref r) = self.result {
            if idx < r.ranked.len() {
                self.selected_index.set(Some(idx));
            }
        }
    }

    pub fn selected_index(&self) -> Option<usize> {
        self.selected_index.get()
    }
    pub fn selected_entry(&self) -> Option<&RankedEntry> {
        self.selected_index
            .get()
            .and_then(|i| self.result.as_ref()?.ranked.get(i))
    }

    pub fn to_lines(&self) -> Vec<ratatui::text::Line<'static>> {
        match &self.result {
            Some(result) => {
                let mut lines = vec![ratatui::text::Line::from(format!(
                    " Watchlist ({} ranked/{} total) ",
                    result.ranked_symbols, result.total_symbols
                ))];
                for (i, entry) in result.ranked.iter().enumerate() {
                    let sel = self.selected_index.get() == Some(i);
                    let rs = match entry.rs_value {
                        Some(v) => format!("{:+.4}", v),
                        None => " N/A ".into(),
                    };
                    lines.push(ratatui::text::Line::from(format!(
                        "{} {:>3}. {:<8} RS: {}",
                        if sel { "▸" } else { " " },
                        entry.rank,
                        entry.symbol.as_str(),
                        rs
                    )));
                }
                lines
            }
            None => vec![ratatui::text::Line::from(" Watchlist: no data ")],
        }
    }

    pub fn render(&self) -> ratatui::widgets::Paragraph<'_> {
        ratatui::widgets::Paragraph::new(self.to_lines())
            .block(
                ratatui::widgets::Block::default()
                    .borders(ratatui::widgets::Borders::ALL)
                    .title("RS Watchlist"),
            )
            .style(ratatui::style::Style::default())
    }
}

impl Default for WatchlistWidget {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moo_domain::{Symbol, UtcMillis};

    fn make(count: usize) -> RankingResult {
        let ranked: Vec<RankedEntry> = (0..count)
            .map(|i| RankedEntry {
                symbol: Symbol::parse(format!("S{i:03}")).unwrap(),
                benchmark: Symbol::parse("QQQ").unwrap(),
                rank: (i + 1) as u32,
                rs_value: Some((count - i) as f64 * 0.001),
            })
            .collect();
        RankingResult {
            generated_at: UtcMillis::from_unix_millis(0),
            total_symbols: count as u32,
            ranked_symbols: count as u32,
            ranked,
        }
    }

    #[test]
    fn empty_on_new() {
        assert_eq!(WatchlistWidget::new().state(), WatchlistWidgetState::Empty);
    }
    #[test]
    fn ready_after_set() {
        let mut w = WatchlistWidget::new();
        w.set_result(make(3));
        assert_eq!(w.state(), WatchlistWidgetState::Ready);
    }
    #[test]
    fn clear_works() {
        let mut w = WatchlistWidget::new();
        w.set_result(make(3));
        w.clear();
        assert_eq!(w.state(), WatchlistWidgetState::Empty);
    }
    #[test]
    fn index_selection() {
        let mut w = WatchlistWidget::new();
        w.set_result(make(5));
        w.select_index(2);
        assert_eq!(w.selected_index(), Some(2));
    }
    #[test]
    fn index_out_of_range_ignored() {
        let mut w = WatchlistWidget::new();
        w.set_result(make(3));
        w.select_index(10);
        assert_eq!(w.selected_index(), None);
    }
    #[test]
    fn to_lines_contains_symbols() {
        let mut w = WatchlistWidget::new();
        w.set_result(make(3));
        assert!(w.to_lines()[1].to_string().contains("S000"));
    }
    #[test]
    fn empty_to_lines() {
        assert!(WatchlistWidget::new().to_lines()[0]
            .to_string()
            .contains("no data"));
    }
    #[test]
    fn selected_entry_matches() {
        let mut w = WatchlistWidget::new();
        w.set_result(make(3));
        w.select_index(2);
        assert_eq!(w.selected_entry().unwrap().symbol.as_str(), "S002");
    }
}
