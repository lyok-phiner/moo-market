use ratatui::{
    layout::Constraint,
    style::{Modifier, Style},
    widgets::{Block, Borders, Cell, Paragraph, Row, Table},
    Frame,
};

use super::app::App;

const DETAIL_MIN_HEIGHT: u16 = 6;

pub fn detail_panel_height(app: &App) -> u16 {
    if !app.show_detail() {
        return 0;
    }
    let detail = match app.current_detail() {
        Some(d) => d,
        None => return DETAIL_MIN_HEIGHT,
    };
    let candle_rows = detail.candles.len() as u16 * 5;
    let error_rows = if detail.errors.is_empty() {
        0
    } else {
        detail.errors.len() as u16 + 1
    };
    let header_rows: u16 = 2;
    let field_rows: u16 = 17;
    header_rows + field_rows + candle_rows + error_rows + 3
}

pub fn render_selected_detail(frame: &mut Frame<'_>, app: &App, area: ratatui::layout::Rect) {
    let detail = match app.current_detail() {
        Some(d) => d,
        None => {
            let no_selection = Paragraph::new("No symbol selected").block(
                Block::default()
                    .title("Symbol Detail")
                    .borders(Borders::ALL),
            );
            frame.render_widget(no_selection, area);
            return;
        }
    };

    let header_row = Row::new(vec![Cell::from("Field"), Cell::from("Value")])
        .style(Style::default().add_modifier(Modifier::BOLD));

    let mut rows: Vec<Row<'_>> = vec![header_row];
    rows.push(Row::new(vec!["Symbol", &detail.symbol]));
    rows.push(Row::new(vec!["Name", &detail.name]));
    rows.push(Row::new(vec!["Snapshot", &detail.snapshot]));
    rows.push(Row::new(vec!["Source", &detail.snapshot_source]));
    rows.push(Row::new(vec!["Last", &detail.last]));
    rows.push(Row::new(vec!["Change", &detail.change]));
    rows.push(Row::new(vec!["Change%", &detail.change_rate]));
    rows.push(Row::new(vec!["Open", &detail.open]));
    rows.push(Row::new(vec!["High", &detail.high]));
    rows.push(Row::new(vec!["Low", &detail.low]));
    rows.push(Row::new(vec!["Prev Close", &detail.prev_close]));
    rows.push(Row::new(vec!["Volume", &detail.volume]));
    rows.push(Row::new(vec!["Turnover", &detail.turnover]));
    rows.push(Row::new(vec!["Turnover%", &detail.turnover_rate]));
    rows.push(Row::new(vec!["Amplitude", &detail.amplitude]));

    rows.push(Row::new(vec!["Market updated", &detail.updated_at]));

    let constraints = vec![Constraint::Length(14), Constraint::Min(20)];

    let error_lines = &detail.errors;
    let diagnostics_title = if error_lines.is_empty() {
        ""
    } else {
        "Diagnostics"
    };

    let has_room_for_extras = area.height.saturating_sub(3)
        > (rows.len() as u16) + detail.candles.len() as u16 * 5 + 2 + error_lines.len() as u16;

    let mut full_rows: Vec<Row<'_>> = rows.clone();
    if has_room_for_extras {
        if !detail.candles.is_empty() {
            for candle in &detail.candles {
                full_rows.push(Row::new(vec!["", ""]));
                full_rows.push(Row::new(vec!["  Period", &candle.period]));
                full_rows.push(Row::new(vec!["  Bars", &candle.bars]));
                full_rows.push(Row::new(vec!["  Status", &candle.status]));
                if candle.latest_time != "-" {
                    full_rows.push(Row::new(vec!["  Market bar time", &candle.latest_time]));
                } else {
                    full_rows.push(Row::new(vec!["  Latest time", &candle.latest_time]));
                }
                full_rows.push(Row::new(vec!["  Error", &candle.error]));
            }
        }
        if !error_lines.is_empty() {
            full_rows.push(Row::new(vec!["", ""]));
            full_rows.push(Row::new(vec![diagnostics_title, ""]));
            for line in error_lines {
                full_rows.push(Row::new(vec!["", line.as_str()]));
            }
        }
    }

    let table = Table::new(full_rows, constraints).block(
        Block::default()
            .title(format!(" {} ", detail.symbol))
            .borders(Borders::ALL),
    );

    frame.render_widget(table, area);
}
