use ratatui::{
    layout::{Constraint, Direction, Layout},
    style::{Modifier, Style},
    widgets::{Block, Borders, Cell, Paragraph, Row, Table, Wrap},
    Frame,
};
#[path = "render_core_symbols.rs"]
mod render_core_symbols;
#[path = "render_market_breadth.rs"]
mod render_market_breadth;
#[path = "render_rank.rs"]
mod render_rank;
#[path = "render_rs_windows.rs"]
mod render_rs_windows;
use super::app::{App, ScreenState};
use super::model::MainPanelFocus;
use render_rs_windows::{format_rs_window, watchlist_rs_columns};
const LAST_WIDTH: usize = 10;
const CHANGE_RATE_WIDTH: usize = 10;
const SYMBOL_MIN_WIDTH: u16 = 14;
const RS_COLUMN_WIDTH: u16 = 7;
const RS_SHOW_CURRENT_MIN_WIDTH: u16 = required_watchlist_width(1);
const RS_SHOW_CURRENT_1M_MIN_WIDTH: u16 = required_watchlist_width(2);
const RS_SHOW_THROUGH_5M_MIN_WIDTH: u16 = required_watchlist_width(3);
const RS_SHOW_THROUGH_15M_MIN_WIDTH: u16 = required_watchlist_width(4);
const TABLE_BORDER_WIDTH: u16 = 2;
const TABLE_COLUMN_SPACING: u16 = 1;
const TOP30_MIN_WIDTH: u16 = 55;
const RS_SHOW_ALL_MIN_WIDTH: u16 = required_watchlist_width(5);

const fn required_watchlist_width(rs_column_count: u16) -> u16 {
    let fixed_widths = SELECTION_MARKER_WIDTH as u16
        + SYMBOL_MIN_WIDTH
        + LAST_WIDTH as u16
        + CHANGE_RATE_WIDTH as u16;
    let column_count = 4 + rs_column_count;
    TABLE_BORDER_WIDTH
        + fixed_widths
        + rs_column_count * RS_COLUMN_WIDTH
        + (column_count - 1) * TABLE_COLUMN_SPACING
}

fn main_panel_rects(area: ratatui::layout::Rect) -> (ratatui::layout::Rect, ratatui::layout::Rect) {
    if area.width >= TOP30_MIN_WIDTH.saturating_add(RS_SHOW_ALL_MIN_WIDTH) {
        let chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Min(TOP30_MIN_WIDTH),
                Constraint::Length(RS_SHOW_ALL_MIN_WIDTH),
            ])
            .split(area);
        (chunks[0], chunks[1])
    } else if area.width >= 90 {
        let watchlist_width = area.width.saturating_sub(TOP30_MIN_WIDTH).max(1);
        let chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Min(TOP30_MIN_WIDTH),
                Constraint::Length(watchlist_width),
            ])
            .split(area);
        (chunks[0], chunks[1])
    } else {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Percentage(40), Constraint::Percentage(60)])
            .split(area);
        (chunks[0], chunks[1])
    }
}
pub fn draw(frame: &mut Frame<'_>, app: &App) {
    let mut constraints = Vec::new();
    if app.picker_open() {
        constraints.push(Constraint::Length(5));
    }
    if app.manual_add_open() {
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
    if app.manual_add_open() {
        let input = Paragraph::new(format!(
            "Add Symbol: {}   Enter: Add   Esc: Cancel   Ctrl+U: Clear",
            app.manual_add_value().unwrap_or("")
        ))
        .block(Block::default().title("Add Symbol").borders(Borders::ALL));
        frame.render_widget(input, chunks[index]);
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

    // Determine if we have room for the market breadth panel
    let breadth_height =
        if area.height >= 13 && area.width >= render_market_breadth::BREADTH_MIN_WIDTH {
            crate::tui::market_breadth::BREADTH_PANEL_HEIGHT
        } else if area.height >= 3 && area.width < render_market_breadth::BREADTH_MIN_WIDTH {
            // Room for the hidden message
            1
        } else {
            0
        };

    let remaining = area
        .height
        .saturating_sub(core_panel_h)
        .saturating_sub(breadth_height)
        .max(1);
    let mut constraints = vec![Constraint::Length(core_panel_h), Constraint::Min(remaining)];
    if breadth_height > 0 {
        constraints.push(Constraint::Length(breadth_height));
    }
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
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

    // Render market breadth panel or hidden-message strip
    if breadth_height > 0 && chunks.len() > 2 {
        let breadth_area = chunks[2];
        if breadth_height < crate::tui::market_breadth::BREADTH_PANEL_HEIGHT {
            // Narrow terminal: render hidden message
            let msg = ratatui::widgets::Paragraph::new(
                crate::tui::market_breadth::BREADTH_HIDDEN_MESSAGE,
            )
            .style(app.theme().pending_style());
            frame.render_widget(msg, breadth_area);
        } else if !render_market_breadth::render_market_breadth_panel(
            frame,
            breadth_area,
            app.market_breadth(),
            app.theme(),
        ) {
            // Panel self-rejected — shouldn't happen here
        }
    }
}
fn render_loaded_content(
    frame: &mut Frame<'_>,
    app: &App,
    model: &super::model::LoadedViewModel,
    area: ratatui::layout::Rect,
) {
    let detail_h = super::render_selected_detail::detail_panel_height(app);
    let remaining = area.height.saturating_sub(detail_h).max(1);
    let mut constraints = vec![Constraint::Min(remaining)];
    if detail_h > 0 {
        constraints.push(Constraint::Length(detail_h));
    }
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(area);

    let (rank_rect, watchlist_rect) = main_panel_rects(chunks[0]);
    let rs_columns = watchlist_rs_columns(watchlist_rect.width);
    if let Some(message) = &model.empty_message {
        let empty = Paragraph::new(message.as_str()).block(
            Block::default()
                .title(format!("Watchlist ({})", app.current_group_label()))
                .borders(Borders::ALL)
                .border_style(panel_border_style(app, MainPanelFocus::Watchlist)),
        );
        frame.render_widget(empty, watchlist_rect);
    } else {
        let mut header_cells = vec![
            Cell::from(""),
            Cell::from("Symbol"),
            Cell::from("Change%"),
            Cell::from("Last"),
        ];
        header_cells.extend(rs_columns.iter().map(|window| Cell::from(window.header())));
        let header = Row::new(header_cells).style(Style::default().add_modifier(Modifier::BOLD));
        let visible_rows = app.visible_rows();
        let now = std::time::Instant::now();
        let rows = visible_rows.iter().enumerate().map(|(index, row)| {
            let selected =
                app.main_panel_focus() == MainPanelFocus::Watchlist && index == app.selected();
            let color = change_color(app.theme(), &row.change_rate);
            let marker_style = app.theme().selection_marker_style();
            let security = security_from_render_symbol(&row.symbol);
            let windows = security
                .as_ref()
                .map(|security| app.relative_strength_windows(security))
                .unwrap_or_default();
            let mut cells = vec![
                Cell::from(format_selection_marker(selected)).style(marker_style),
                Cell::from(row.symbol.clone()).style(app.theme().symbol_style()),
                Cell::from(format_change_percent(&row.change_rate))
                    .style(direction_style(app.theme(), color)),
                Cell::from(row.last.clone()).style(price_style(
                    app.theme(),
                    color,
                    app.price_flash_direction(&row.symbol, now),
                )),
            ];
            cells.extend(rs_columns.iter().map(|window| {
                let value = window.value(windows);
                Cell::from(format_rs_window(value)).style(app.theme().change_style(value))
            }));
            Row::new(cells)
        });
        let mut constraints = vec![
            Constraint::Length(SELECTION_MARKER_WIDTH as u16),
            Constraint::Min(SYMBOL_MIN_WIDTH),
            Constraint::Length(CHANGE_RATE_WIDTH as u16),
            Constraint::Length(LAST_WIDTH as u16),
        ];
        constraints.extend(
            rs_columns
                .iter()
                .map(|_| Constraint::Length(RS_COLUMN_WIDTH)),
        );
        let table = Table::new(rows, constraints).header(header).block(
            Block::default()
                .title(format!("Watchlist ({})", app.current_group_label()))
                .borders(Borders::ALL)
                .border_style(panel_border_style(app, MainPanelFocus::Watchlist)),
        );
        frame.render_widget(table, watchlist_rect);
    }
    render_rank::render_rank_panel(frame, app, rank_rect);

    if detail_h > 0 {
        super::render_selected_detail::render_selected_detail(frame, app, chunks[1]);
    }
}

#[cfg(test)]
mod panel_layout_tests {
    use super::*;
    use ratatui::layout::Rect;

    #[test]
    fn wide_layout_puts_top30_left_and_fits_full_watchlist_right() {
        let area = Rect::new(0, 0, 160, 30);
        let (rank, watchlist) = main_panel_rects(area);
        assert_eq!(rank.x, 0);
        assert_eq!(watchlist.x, rank.width);
        assert_eq!(watchlist.width, RS_SHOW_ALL_MIN_WIDTH);
        assert_eq!(rank.width + watchlist.width, area.width);
        assert_eq!(watchlist_rs_columns(watchlist.width).len(), 5);
    }

    #[test]
    fn narrow_layout_is_safe_and_uses_existing_column_degradation() {
        let area = Rect::new(0, 0, 100, 30);
        let (rank, watchlist) = main_panel_rects(area);
        assert_eq!(rank.width + watchlist.width, area.width);
        assert!(rank.width >= TOP30_MIN_WIDTH);
        assert!(watchlist_rs_columns(watchlist.width).len() < 5);
    }
}

fn panel_border_style(app: &App, focus: MainPanelFocus) -> Style {
    if app.main_panel_focus() == focus {
        app.theme().selection_marker_style()
    } else {
        app.theme().border_style()
    }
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
