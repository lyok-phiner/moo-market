use ratatui::{
    layout::{Constraint, Direction, Layout},
    style::{Color, Modifier, Style},
    widgets::{Block, Borders, Cell, Paragraph, Row, Table, Wrap},
    Frame,
};
#[path = "render_core_symbols.rs"]
mod render_core_symbols;
#[path = "render_detail.rs"]
mod render_detail;
#[path = "render_rank.rs"]
mod render_rank;
use super::app::{App, ScreenState};
const LAST_WIDTH: usize = 10;
const CHANGE_RATE_WIDTH: usize = 10;
pub fn draw(frame: &mut Frame<'_>, app: &App) {
    let mut constraints = Vec::new();
    if app.picker_open() {
        constraints.push(Constraint::Length(5));
    }
    if app.filter_input_open() {
        constraints.push(Constraint::Length(3));
    }
    if app.show_status() {
        constraints.push(Constraint::Length(4));
    }
    constraints.push(Constraint::Min(8));
    let bottom_status = render_bottom_status_bar(app);
    if bottom_status.is_some() {
        constraints.push(Constraint::Length(1));
    }
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(frame.area());
    let mut index = 0;
    if app.picker_open() {
        let picker = Paragraph::new(render_picker_text(app))
            .wrap(Wrap { trim: true })
            .block(Block::default().title("Group Picker").borders(Borders::ALL));
        frame.render_widget(picker, chunks[index]);
        index += 1;
    }
    if app.filter_input_open() {
        let filter = Paragraph::new(format!(
            "Filter input: {}",
            app.filter_input_value().unwrap_or("")
        ))
        .block(Block::default().title("Filter").borders(Borders::ALL));
        frame.render_widget(filter, chunks[index]);
        index += 1;
    }
    if app.show_status() {
        let status_text = match app.state() {
            ScreenState::Loaded { model, last_error } => {
                let mut text = render_expanded_diagnostics_text(app, model);
                if let Some(error) = last_error {
                    text.push_str(&format!(" | reload_error={error}"));
                }
                text
            }
            ScreenState::Loading => "Loading daemon status...".to_string(),
            ScreenState::Error { message } => format!("Disconnected | {message}"),
        };
        let status = Paragraph::new(status_text)
            .block(Block::default().title("Diagnostics").borders(Borders::ALL));
        frame.render_widget(status, chunks[index]);
        index += 1;
    }
    render_main_content(frame, app, chunks[index]);
    if let Some(status) = bottom_status {
        frame.render_widget(Paragraph::new(status), chunks[chunks.len() - 1]);
    }
}
fn render_main_content(frame: &mut Frame<'_>, app: &App, area: ratatui::layout::Rect) {
    if app.show_help() {
        let help = Paragraph::new(render_help_text())
            .block(
                Block::default()
                    .title("Help / Controls")
                    .borders(Borders::ALL),
            )
            .wrap(Wrap { trim: true });
        frame.render_widget(help, area);
        return;
    }

    // Core symbols panel always renders above watchlist content when configured.
    let core_panel_h = render_core_symbols::panel_height(!app.core_symbols().is_empty());
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(core_panel_h), Constraint::Min(1)])
        .split(area);
    if core_panel_h > 0 {
        render_core_symbols::render_core_symbols_panel(frame, app, chunks[0]);
    }
    let content_area = chunks[1];

    match app.state() {
        ScreenState::Loading => {
            let loading = Paragraph::new("Loading watchlist data...")
                .block(Block::default().title("Watchlist").borders(Borders::ALL));
            frame.render_widget(loading, content_area);
        }
        ScreenState::Error { message } => {
            let error = Paragraph::new(format!(
                "Unable to load daemon IPC data.\n\n{message}\n\nPress r to retry or q to quit."
            ))
            .block(
                Block::default()
                    .title("Offline / Error")
                    .borders(Borders::ALL),
            )
            .style(Style::default().fg(Color::Red));
            frame.render_widget(error, content_area);
        }
        ScreenState::Loaded { model, .. } => render_loaded_content(frame, app, model, content_area),
    }
}
fn render_loaded_content(
    frame: &mut Frame<'_>,
    app: &App,
    model: &super::model::LoadedViewModel,
    area: ratatui::layout::Rect,
) {
    let detail_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(8), Constraint::Length(12)])
        .split(area);
    let upper_area = detail_chunks[0];
    let upper_chunks = if area.width >= 90 {
        Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(60), Constraint::Percentage(40)])
            .split(upper_area)
    } else {
        Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Percentage(60), Constraint::Percentage(40)])
            .split(upper_area)
    };
    if let Some(message) = &model.empty_message {
        let empty = Paragraph::new(message.as_str()).block(
            Block::default()
                .title(format!("Watchlist ({})", app.current_group_label()))
                .borders(Borders::ALL),
        );
        frame.render_widget(empty, upper_chunks[0]);
    } else {
        let header = Row::new(vec![
            Cell::from("Symbol"),
            Cell::from(right("Last", LAST_WIDTH)),
            Cell::from(right("Change%", CHANGE_RATE_WIDTH)),
        ])
        .style(Style::default().add_modifier(Modifier::BOLD));
        let visible_rows = app.visible_rows();
        let now = std::time::Instant::now();
        let rows = visible_rows.iter().enumerate().map(|(index, row)| {
            let selected = index == app.selected();
            let color = change_color(&row.change_rate);
            let row_style = if selected {
                Style::default().bg(Color::DarkGray)
            } else {
                Style::default()
            };
            let symbol_style = if selected {
                Style::default()
                    .fg(Color::White)
                    .bg(Color::DarkGray)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD)
            };
            Row::new(vec![
                Cell::from(row.symbol.clone()).style(symbol_style),
                Cell::from(right(&row.last, LAST_WIDTH)).style(price_style(
                    color,
                    app.price_flash_direction(&row.symbol, now),
                    selected,
                )),
                Cell::from(right(
                    &format_change_percent(&row.change_rate),
                    CHANGE_RATE_WIDTH,
                ))
                .style(direction_style(color, selected)),
            ])
            .style(row_style)
        });
        let table = Table::new(
            rows,
            [
                Constraint::Min(14),
                Constraint::Length(LAST_WIDTH as u16),
                Constraint::Length(CHANGE_RATE_WIDTH as u16),
            ],
        )
        .header(header)
        .block(
            Block::default()
                .title(format!("Watchlist ({})", app.current_group_label()))
                .borders(Borders::ALL),
        );
        frame.render_widget(table, upper_chunks[0]);
    }
    render_rank::render_rank_panel(frame, app, upper_chunks[1]);
    let detail_text = render_detail::render_detail_text(
        model.selected_detail(app.selected()),
        app.secondary_feeds(),
    );
    let detail = Paragraph::new(detail_text)
        .block(
            Block::default()
                .title("Selected Symbol Detail")
                .borders(Borders::ALL),
        )
        .wrap(Wrap { trim: true });
    frame.render_widget(detail, detail_chunks[1]);
}
#[path = "render_helpers.rs"]
mod render_helpers;
use render_helpers::*;
#[cfg(test)]
#[path = "render_tests.rs"]
mod render_tests;
