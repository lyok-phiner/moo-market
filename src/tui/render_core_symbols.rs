use crate::tui::theme::{BorderRole, StatusRole, TextRole};
use ratatui::{
    layout::Constraint,
    text::Line,
    widgets::{Block, Borders, Cell, Row, Table},
    Frame,
};

use crate::tui::app::App;

// Tier A cell width: code(5) + gap(1) + price(7) + gap(1) + change(7) = 21
// Tier B: code(5) + gap(1) + price(7) + gap(1) + change(6) = 20
// Tier C: code(5) + gap(1) + price(5) + gap(1) + change(6) = 18
// Column spacing between cells: 1
// 4 cells + 3 gaps = 4*cell + 3
// Panel inner width needed: Tier A=87, Tier B=83, Tier C=75
// Total terminal width needed = inner + 2 borders

const MIN_SUPPORTED_WIDTH: u16 = 89;

#[allow(dead_code)]
pub(super) fn minimum_supported_width() -> u16 {
    MIN_SUPPORTED_WIDTH
}

pub(super) fn panel_height(core_symbols_nonempty: bool) -> u16 {
    if core_symbols_nonempty {
        3
    } else {
        0
    }
}

pub(super) fn render_core_symbols_panel(
    frame: &mut Frame<'_>,
    app: &App,
    area: ratatui::layout::Rect,
) {
    let symbols = app.core_symbols();
    if symbols.is_empty() {
        return;
    }

    let inner_width = area.width.saturating_sub(2) as usize;
    let total_symbols = symbols.len();
    let display_count = total_symbols.min(4);

    let title = if total_symbols > 4 {
        format!("Core Symbols {display_count}/{total_symbols}")
    } else {
        "Core Symbols".to_string()
    };

    let block = Block::default()
        .title(Line::from(title).style(app.theme().text_style(TextRole::Title)))
        .borders(Borders::ALL)
        .border_style(app.theme().border_style(BorderRole::Normal));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    if (area.width as usize) < MIN_SUPPORTED_WIDTH as usize {
        let warning = Line::from("Terminal too narrow for 4 core symbols")
            .style(app.theme().status_style(StatusRole::Warning));
        frame.render_widget(ratatui::widgets::Paragraph::new(warning), inner);
        return;
    }

    // Determine format tier based on available per-cell width.
    // cell_content_width = (inner_width - (display_count - 1)) / display_count
    let gaps = display_count.saturating_sub(1);
    let cell_width = inner_width.saturating_sub(gaps) / display_count;

    let price_width: usize;
    let change_width: usize;
    if cell_width >= 21 {
        // Tier A: full format
        price_width = 7;
        change_width = 7;
    } else if cell_width >= 20 {
        // Tier B: compact change
        price_width = 7;
        change_width = 6;
    } else {
        // Tier C: compact price and change
        price_width = 5;
        change_width = 6;
    };

    let visible = &symbols[..display_count];
    let mut row_cells = Vec::new();

    for security in visible {
        let view = app.core_quote(security);
        let (code, price, change) = match view {
            Some(v) => {
                let price_raw = v.last_price.as_deref().unwrap_or("--");
                let change_raw = v.change_percent.as_deref().unwrap_or("--%");
                (
                    v.code.clone(),
                    format_field(price_raw, price_width),
                    format_change_field(change_raw, change_width),
                )
            }
            None => (
                crate::tui::core_symbols::symbol_code(security),
                right("--", price_width),
                right("--%", change_width),
            ),
        };
        let direction_style = app.theme().change_style_from_text(&change);
        let cell = Line::from(vec![
            ratatui::text::Span::styled(right(&code, 5), app.theme().text_style(TextRole::Symbol)),
            ratatui::text::Span::raw(" "),
            ratatui::text::Span::styled(price, direction_style),
            ratatui::text::Span::raw(" "),
            ratatui::text::Span::styled(change, direction_style),
        ]);
        row_cells.push(Cell::from(cell));
    }

    let constraints: Vec<Constraint> = (0..display_count)
        .map(|_| Constraint::Length(cell_width as u16))
        .collect();
    let row = Row::new(row_cells);
    let table = Table::new(std::iter::once(row), constraints).column_spacing(1);
    frame.render_widget(table, inner);
}

fn right(value: &str, width: usize) -> String {
    format!("{value:>width$}")
}

/// Format a price field to fit the given width (7 for full, 5 for compact).
fn format_field(value: &str, width: usize) -> String {
    if value.len() <= width {
        return right(value, width);
    }
    // Compact: integer only
    if width == 5 {
        if let Some(dot) = value.find('.') {
            let int_part = &value[..dot];
            if int_part.len() <= width {
                return right(int_part, width);
            }
        }
    }
    value[..width.min(value.len())].to_string()
}

/// Format a change field to fit the given width (7 for full, 6 for compact).
fn format_change_field(value: &str, width: usize) -> String {
    if value.len() <= width {
        return right(value, width);
    }
    // Compact: one decimal
    if width == 6 {
        if let Some(pct) = value.strip_suffix('%') {
            if let Ok(v) = pct.parse::<f64>() {
                let reduced = format!("{v:.1}%");
                if reduced.len() <= width {
                    return right(&reduced, width);
                }
            }
        }
    }
    value[..width.min(value.len())].to_string()
}

#[cfg(test)]
#[path = "render_core_symbols_tests.rs"]
mod render_core_symbols_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn right_pads_short_values() {
        assert_eq!(right("42", 6), "    42");
    }

    #[test]
    fn minimum_supported_width_is_documented() {
        assert_eq!(MIN_SUPPORTED_WIDTH, 89);
    }

    #[test]
    fn format_field_full_and_compact() {
        assert_eq!(format_field("624.31", 7), " 624.31");
        assert_eq!(format_field("--", 7), "     --");
        assert_eq!(format_field("624.31", 5), "  624");
    }

    #[test]
    fn format_change_field_full_and_compact() {
        assert_eq!(format_change_field("+0.42%", 7), " +0.42%");
        // compact (6): one decimal
        let r = format_change_field("+0.42%", 6);
        assert!(r.trim().len() <= 6);
    }

    #[test]
    fn panel_height_zero_when_empty() {
        assert_eq!(panel_height(false), 0);
    }

    #[test]
    fn panel_height_three_when_nonempty() {
        assert_eq!(panel_height(true), 3);
    }
}
