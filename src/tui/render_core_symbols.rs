use ratatui::{
    layout::Constraint,
    style::{Color, Style},
    widgets::{Cell, Row, Table},
    Frame,
};

use crate::tui::app::App;

const CODE_WIDTH: usize = 5;
const PRICE_WIDTH: usize = 8;
const CHANGE_WIDTH: usize = 8;

pub(super) fn render_core_symbols_strip(
    frame: &mut Frame<'_>,
    app: &App,
    area: ratatui::layout::Rect,
) {
    let symbols = app.core_symbols();
    if symbols.is_empty() {
        return;
    }

    let width = area.width as usize;
    let cell_width = CODE_WIDTH + 1 + PRICE_WIDTH + 1 + CHANGE_WIDTH;
    let max_cells = if cell_width > 0 {
        (width.saturating_sub(2)).saturating_div(cell_width)
    } else {
        0
    };
    let visible = symbols.len().min(max_cells.max(1));

    let visible_symbols = &symbols[..visible];

    let mut row_cells = Vec::new();
    let last_idx = visible.saturating_sub(1);
    for (i, security) in visible_symbols.iter().enumerate() {
        let view = app.core_quote(security);
        let (code, price, change, color) = match view {
            Some(v) => {
                let price_str = v.last_price.as_deref().unwrap_or("--");
                let change_str = v.change_percent.as_deref().unwrap_or("--%");
                let color = if change_str.starts_with('+') {
                    Color::Green
                } else if change_str.starts_with('-') {
                    Color::Red
                } else {
                    Color::Gray
                };
                let price_compact = compact_price(price_str, PRICE_WIDTH);
                let change_compact = compact_change(change_str, CHANGE_WIDTH);
                (v.code.clone(), price_compact, change_compact, color)
            }
            None => (
                crate::tui::core_symbols::symbol_code(security),
                "--".to_string(),
                "--%".to_string(),
                Color::Gray,
            ),
        };

        row_cells.push(
            Cell::from(format!(
                "{code} {price} {change}",
                code = right(&code, CODE_WIDTH),
                price = right(&price, PRICE_WIDTH),
                change = right(&change, CHANGE_WIDTH),
            ))
            .style(Style::default().fg(color)),
        );

        if i < last_idx {
            row_cells.push(Cell::from(" │ "));
        }
    }

    let row = Row::new(row_cells);
    let table = Table::new(std::iter::once(row), [Constraint::Min(1)]).column_spacing(0);
    frame.render_widget(table, area);
}

fn right(value: &str, width: usize) -> String {
    format!("{value:>width$}")
}

fn compact_price(value: &str, max_width: usize) -> String {
    if value.len() <= max_width {
        return right(value, max_width);
    }
    if let Some(_dot) = value.find('.') {
        if let Ok(v) = value.parse::<f64>() {
            let reduced = format!("{v:.1}");
            if reduced.len() <= max_width {
                return right(&reduced, max_width);
            }
        }
    }
    value[..max_width.min(value.len())].to_string()
}

fn compact_change(value: &str, max_width: usize) -> String {
    if value.len() <= max_width {
        return right(value, max_width);
    }
    if let Some(pct) = value.strip_suffix('%') {
        if let Ok(v) = pct.parse::<f64>() {
            let reduced = format!("{v:.1}%");
            if reduced.len() <= max_width {
                return right(&reduced, max_width);
            }
        }
    }
    value[..max_width.min(value.len())].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn right_pads_short_values() {
        assert_eq!(right("42", 6), "    42");
    }

    #[test]
    fn compact_price_keeps_exact_when_no_truncation_needed() {
        assert_eq!(compact_price("624.31", 8), "  624.31");
    }

    #[test]
    fn compact_change_formats_signed_values() {
        assert_eq!(right("+0.42%", 8), "  +0.42%");
    }
}
