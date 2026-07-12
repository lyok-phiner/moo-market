use ratatui::{
    layout::{Constraint, Direction, Layout},
    style::{Modifier, Style},
    text::{Line, Span},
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
const SYMBOL_MIN_WIDTH: u16 = 14;
const HEAT_MIN_WIDTH: u16 = 8;
fn watchlist_heat_width(area_width: u16) -> u16 {
    let available = area_width.saturating_sub(2 + 4 + SYMBOL_MIN_WIDTH + 10 + 10 + 4);
    if available < HEAT_MIN_WIDTH {
        0
    } else {
        available
    }
}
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
            .style(app.theme().error_style());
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
            Cell::from(""),
            Cell::from("W"),
            Cell::from("Symbol"),
            Cell::from(right("Last", LAST_WIDTH)),
            Cell::from(right("Change%", CHANGE_RATE_WIDTH)),
            Cell::from("RS"),
        ])
        .style(Style::default().add_modifier(Modifier::BOLD));
        let visible_rows = app.visible_rows();
        let now = std::time::Instant::now();
        let heat_width = watchlist_heat_width(upper_chunks[0].width);
        let rows = visible_rows.iter().enumerate().map(|(index, row)| {
            let selected = index == app.selected();
            let color = change_color(app.theme(), &row.change_rate);
            let marker_style = app.theme().selection_marker_style();
            let membership = security_from_render_symbol(&row.symbol).is_some_and(|security| {
                app.membership_view(&security)
                    == crate::tui::watchlist_membership::MembershipView::Member
            });
            Row::new(vec![
                Cell::from(format_selection_marker(selected)).style(marker_style),
                Cell::from(if membership { "★" } else { "" }).style(app.theme().membership_style()),
                Cell::from(row.symbol.clone()).style(app.theme().symbol_style()),
                Cell::from(right(&row.last, LAST_WIDTH)).style(price_style(
                    app.theme(),
                    color,
                    app.price_flash_direction(&row.symbol, now),
                )),
                Cell::from(right(
                    &format_change_percent(&row.change_rate),
                    CHANGE_RATE_WIDTH,
                ))
                .style(direction_style(app.theme(), color)),
                render_heat_cell(app, &row.symbol, heat_width),
            ])
        });
        let table = Table::new(
            rows,
            [
                Constraint::Length(SELECTION_MARKER_WIDTH as u16),
                Constraint::Length(2),
                Constraint::Min(SYMBOL_MIN_WIDTH),
                Constraint::Length(LAST_WIDTH as u16),
                Constraint::Length(CHANGE_RATE_WIDTH as u16),
                Constraint::Length(heat_width),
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
    let selected_security = model
        .selected_detail(app.selected())
        .and_then(|detail| security_from_render_symbol(&detail.symbol));
    let detail_text = render_detail::render_detail_text(
        model.selected_detail(app.selected()),
        app.secondary_feeds(),
        selected_security
            .as_ref()
            .and_then(|security| app.relative_strength_latest(security)),
        &app.relative_strength_benchmark().code,
        app.theme(),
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
fn render_heat_cell(app: &App, symbol: &str, width: u16) -> Cell<'static> {
    if width == 0 {
        return Cell::from("");
    }
    let Some(security) = security_from_render_symbol(symbol) else {
        return Cell::from("");
    };
    let strip = app.relative_strength_strip(&security, width as usize);
    use crate::tui::relative_strength::RelativeStrengthLoadState;
    if strip.cells.is_empty() {
        let marker = match strip.state {
            RelativeStrengthLoadState::Loading | RelativeStrengthLoadState::StaleLoading => "·",
            RelativeStrengthLoadState::Failed => "!",
            _ => "",
        };
        return Cell::from(marker).style(app.theme().pending_style());
    }
    let spans = strip
        .cells
        .into_iter()
        .map(|cell| {
            Span::styled(
                crate::tui::relative_strength::view::heat_glyph(cell.level),
                app.theme()
                    .relative_strength_heat_style(cell.level, cell.quality),
            )
        })
        .collect::<Vec<_>>();
    Cell::from(Line::from(spans))
}

fn security_from_render_symbol(symbol: &str) -> Option<crate::Security> {
    let (market, code) = symbol.split_once('.')?;
    let market = match market {
        "US" => crate::Market::Us,
        "HK" => crate::Market::Hk,
        "CN" => crate::Market::Cn,
        other => crate::Market::Unknown(other.to_string()),
    };
    Some(crate::Security::new(market, code))
}

#[path = "render_helpers.rs"]
mod render_helpers;
use render_helpers::*;
#[cfg(test)]
#[path = "render_tests.rs"]
mod render_tests;
