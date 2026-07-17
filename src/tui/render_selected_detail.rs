use ratatui::{
    layout::Constraint,
    widgets::{Block, Borders, Cell, Paragraph, Row, Table},
    Frame,
};

use super::app::App;
use super::model::MainPanelFocus;
use crate::tui::model::max_detail_scroll_offset;
use crate::tui::theme::{BorderRole, TextRole};

const DETAIL_MIN_HEIGHT: u16 = 6;
const HEADER_ROWS: u16 = 1;
const BORDER_ROWS: u16 = 2;

pub fn detail_panel_height(app: &App) -> u16 {
    if !app.show_detail() {
        return 0;
    }
    let detail = match app.current_detail() {
        Some(d) => d,
        None => return DETAIL_MIN_HEIGHT,
    };
    let candle_rows = detail.candles.len() as u16 * 6;
    let error_rows = if detail.errors.is_empty() {
        0
    } else {
        detail.errors.len() as u16 + 2
    };
    let field_rows: u16 = 17;
    HEADER_ROWS + field_rows + candle_rows + error_rows + 3
}

fn count_data_rows(detail: &super::model::SelectedSymbolDetail) -> usize {
    let fields: usize = 17;
    let candle_rows = detail.candles.len() * 6;
    let error_rows = if detail.errors.is_empty() {
        0
    } else {
        detail.errors.len() + 2
    };
    fields + candle_rows + error_rows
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

    let total_data_rows = count_data_rows(detail);

    let visible_body_rows = area
        .height
        .saturating_sub(BORDER_ROWS)
        .saturating_sub(HEADER_ROWS) as usize;
    let visible_body_rows = visible_body_rows.max(1);

    app.set_detail_visible_body_rows(visible_body_rows);

    let max_offset = max_detail_scroll_offset(total_data_rows, visible_body_rows);
    let offset = app.detail_scroll().offset.min(max_offset);

    let end = if total_data_rows == 0 {
        0
    } else {
        ((offset + visible_body_rows).min(total_data_rows)).max(offset + 1)
    };

    let title = if total_data_rows > visible_body_rows {
        format!(
            " {} [{}-{}/{}] ",
            detail.symbol,
            offset + 1,
            end,
            total_data_rows
        )
    } else {
        format!(" {} ", detail.symbol)
    };

    let border_style = if app.main_panel_focus() == MainPanelFocus::DetailPanel {
        app.theme().border_style(BorderRole::Focused)
    } else {
        app.theme().border_style(BorderRole::Normal)
    };

    let constraints = vec![Constraint::Length(14), Constraint::Min(20)];

    let header_row = Row::new(vec![Cell::from("Field"), Cell::from("Value")])
        .style(app.theme().text_style(TextRole::Header));

    let mut rendered_rows: Vec<Row<'_>> = vec![header_row];
    let mut row_index: usize = 0;

    macro_rules! push_visible {
        ($row:expr) => {
            if row_index >= offset && row_index < offset + visible_body_rows {
                rendered_rows.push($row);
            }
            row_index += 1;
        };
    }

    push_visible!(Row::new(vec!["Symbol", &detail.symbol]));
    push_visible!(Row::new(vec!["Name", &detail.name]));
    push_visible!(Row::new(vec!["Snapshot", &detail.snapshot]));
    push_visible!(Row::new(vec!["Source", &detail.snapshot_source]));
    push_visible!(Row::new(vec!["Last", &detail.last]));
    push_visible!(Row::new(vec!["Change", &detail.change]));
    push_visible!(Row::new(vec!["Change%", &detail.change_rate]));
    push_visible!(Row::new(vec!["Open", &detail.open]));
    push_visible!(Row::new(vec!["High", &detail.high]));
    push_visible!(Row::new(vec!["Low", &detail.low]));
    push_visible!(Row::new(vec!["Prev Close", &detail.prev_close]));
    push_visible!(Row::new(vec!["Volume", &detail.volume]));
    push_visible!(Row::new(vec!["Turnover", &detail.turnover]));
    push_visible!(Row::new(vec!["Turnover%", &detail.turnover_rate]));
    push_visible!(Row::new(vec!["Amplitude", &detail.amplitude]));
    push_visible!(Row::new(vec!["Market updated", &detail.updated_at]));

    if !detail.candles.is_empty() {
        for candle in &detail.candles {
            push_visible!(Row::new(vec!["", ""]));
            push_visible!(Row::new(vec!["  Period", &candle.period]));
            push_visible!(Row::new(vec!["  Bars", &candle.bars]));
            push_visible!(Row::new(vec!["  Status", &candle.status]));
            if candle.latest_time != "-" {
                push_visible!(Row::new(vec!["  Market bar time", &candle.latest_time,]));
            } else {
                push_visible!(Row::new(vec!["  Latest time", &candle.latest_time]));
            }
            push_visible!(Row::new(vec!["  Error", &candle.error]));
        }
    }

    let error_lines = &detail.errors;
    if !error_lines.is_empty() {
        push_visible!(Row::new(vec!["", ""]));
        push_visible!(Row::new(vec!["Diagnostics", ""]));
        for line in error_lines {
            push_visible!(Row::new(vec!["", line.as_str()]));
        }
    }

    let table = Table::new(rendered_rows, constraints).block(
        Block::default()
            .title(title)
            .borders(Borders::ALL)
            .border_style(border_style),
    );

    frame.render_widget(table, area);
}
