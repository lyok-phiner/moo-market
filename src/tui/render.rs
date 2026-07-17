use crate::tui::theme::{BorderRole, SelectionRole, StatusRole, SurfaceRole, TextRole};
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::Style,
    text::{Line, Span},
    widgets::{Block, Borders, Cell, Paragraph, Row, Table, Wrap},
    Frame,
};
#[path = "render_core_symbols.rs"]
mod render_core_symbols;
#[path = "render_etf_market.rs"]
mod render_etf_market;
#[path = "render_industry_detail.rs"]
mod render_industry_detail;
#[path = "render_market_breadth.rs"]
mod render_market_breadth;
#[cfg(test)]
#[path = "render_market_breadth_tests.rs"]
mod render_market_breadth_tests;
#[path = "render_rank.rs"]
mod render_rank;
#[path = "render_rs_windows.rs"]
mod render_rs_windows;
#[path = "render_stock_detail.rs"]
mod render_stock_detail;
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

const MARKET_BREADTH_STACK_HEIGHT: u16 = 11;
const INDUSTRY_PANEL_MIN_HEIGHT: u16 = 3;

fn left_panel_rects(
    area: ratatui::layout::Rect,
) -> (ratatui::layout::Rect, Option<ratatui::layout::Rect>) {
    if area.height < MARKET_BREADTH_STACK_HEIGHT + INDUSTRY_PANEL_MIN_HEIGHT {
        return (area, None);
    }
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(MARKET_BREADTH_STACK_HEIGHT),
            Constraint::Min(INDUSTRY_PANEL_MIN_HEIGHT),
        ])
        .split(area);
    (chunks[0], Some(chunks[1]))
}

fn main_panel_rects(
    area: ratatui::layout::Rect,
) -> (
    Option<ratatui::layout::Rect>,
    ratatui::layout::Rect,
    ratatui::layout::Rect,
) {
    const WATCHLIST_BASE_MIN_WIDTH: u16 = 40;
    const HORIZONTAL_MAIN_MIN_WIDTH: u16 = TOP30_MIN_WIDTH + WATCHLIST_BASE_MIN_WIDTH;

    let breadth_width = area
        .width
        .saturating_sub(HORIZONTAL_MAIN_MIN_WIDTH)
        .min(render_market_breadth::BREADTH_PREFERRED_WIDTH);
    let show_breadth = breadth_width >= render_market_breadth::BREADTH_MIN_WIDTH;

    if show_breadth {
        let remaining = area.width.saturating_sub(breadth_width);
        let watchlist_width = remaining
            .saturating_sub(TOP30_MIN_WIDTH)
            .clamp(WATCHLIST_BASE_MIN_WIDTH, RS_SHOW_ALL_MIN_WIDTH);
        let chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Length(breadth_width),
                Constraint::Min(TOP30_MIN_WIDTH),
                Constraint::Length(watchlist_width),
            ])
            .split(area);
        (Some(chunks[0]), chunks[1], chunks[2])
    } else if area.width >= HORIZONTAL_MAIN_MIN_WIDTH {
        let watchlist_width = area
            .width
            .saturating_sub(TOP30_MIN_WIDTH)
            .clamp(WATCHLIST_BASE_MIN_WIDTH, RS_SHOW_ALL_MIN_WIDTH);
        let chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Min(TOP30_MIN_WIDTH),
                Constraint::Length(watchlist_width),
            ])
            .split(area);
        (None, chunks[0], chunks[1])
    } else {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Percentage(40), Constraint::Percentage(60)])
            .split(area);
        (None, chunks[0], chunks[1])
    }
}
pub fn draw(frame: &mut Frame<'_>, app: &App) {
    frame.render_widget(
        Block::default().style(app.theme().surface_style(SurfaceRole::Application)),
        frame.area(),
    );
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
    // Fixed one-row status bar at the bottom.
    constraints.push(Constraint::Length(1));
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(frame.area());
    let mut index = 0;
    if app.picker_open() {
        let picker = Paragraph::new(render_picker_text(app))
            .style(app.theme().surface_style(SurfaceRole::Popup))
            .wrap(Wrap { trim: true })
            .block(
                Block::default()
                    .title(
                        Line::from("Group Picker").style(app.theme().text_style(TextRole::Title)),
                    )
                    .borders(Borders::ALL)
                    .border_style(app.theme().border_style(BorderRole::Focused)),
            );
        frame.render_widget(picker, chunks[index]);
        index += 1;
    }
    if app.manual_add_open() {
        let input = Paragraph::new(format!(
            "Add Symbol: {}   Enter: Add   Esc: Cancel   Ctrl+U: Clear",
            app.manual_add_value().unwrap_or("")
        ))
        .style(app.theme().surface_style(SurfaceRole::Popup))
        .block(
            Block::default()
                .title(Line::from("Add Symbol").style(app.theme().text_style(TextRole::Title)))
                .borders(Borders::ALL)
                .border_style(app.theme().border_style(BorderRole::Focused)),
        );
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
            .style(app.theme().surface_style(SurfaceRole::Panel))
            .block(
                Block::default()
                    .title(Line::from("Diagnostics").style(app.theme().text_style(TextRole::Title)))
                    .borders(Borders::ALL)
                    .border_style(app.theme().border_style(BorderRole::Normal)),
            );
        frame.render_widget(status, chunks[index]);
        index += 1;
    }
    render_main_content(frame, app, chunks[index]);
    let status_line = render_bottom_status_bar(app);
    frame.render_widget(Paragraph::new(status_line), chunks[chunks.len() - 1]);
}
fn render_main_content(frame: &mut Frame<'_>, app: &App, area: ratatui::layout::Rect) {
    if app.show_help() {
        let help = Paragraph::new(render_help_text())
            .style(app.theme().surface_style(SurfaceRole::Popup))
            .block(
                Block::default()
                    .title(
                        Line::from("Help / Controls")
                            .style(app.theme().text_style(TextRole::Title)),
                    )
                    .borders(Borders::ALL)
                    .border_style(app.theme().border_style(BorderRole::Focused)),
            )
            .wrap(Wrap { trim: true });
        frame.render_widget(help, area);
        return;
    }

    // Core symbols panel always renders above watchlist content when configured.
    let core_panel_h = render_core_symbols::panel_height(!app.core_symbols().is_empty());

    let remaining = area.height.saturating_sub(core_panel_h).max(1);
    let constraints = vec![Constraint::Length(core_panel_h), Constraint::Min(remaining)];
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(area);

    if core_panel_h > 0 {
        render_core_symbols::render_core_symbols_panel(frame, app, chunks[0]);
    }
    let content_area = chunks[1];

    match app.page {
        crate::tui::model::TuiPage::IndustryDetail => {
            render_industry_detail::render_industry_detail_page(frame, app, content_area);
            return;
        }
        crate::tui::model::TuiPage::StockDetail => {
            render_stock_detail::render_stock_detail_page(frame, app, content_area);
            return;
        }
        crate::tui::model::TuiPage::Dashboard => {}
    }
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
            .style(app.theme().status_style(StatusRole::Error));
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

    let (breadth_rect, rank_rect, watchlist_rect) = main_panel_rects(chunks[0]);

    if let Some(left_area) = breadth_rect {
        let (breadth_area, etf_area) = left_panel_rects(left_area);
        render_market_breadth::render_market_breadth_panel(
            frame,
            breadth_area,
            app.market_breadth(),
            app.theme(),
        );
        if let Some(etf_area) = etf_area {
            render_etf_market::render_etf_market_panel(frame, app, etf_area);
        }
    }

    let watchlist_parts = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(3)])
        .split(watchlist_rect);
    render_visible_group_tabs(frame, app, watchlist_parts[0]);
    let symbols_rect = watchlist_parts[1];
    let rs_columns = watchlist_rs_columns(symbols_rect.width);
    if let Some(group) = app.group_activation_pending_label() {
        let loading = Paragraph::new(format!("Loading Watchlist group: {group}")).block(
            Block::default()
                .title(
                    Line::from(format!("Watchlist ({})", app.current_group_label())).style(
                        if app.main_panel_focus() == MainPanelFocus::Watchlist {
                            app.theme().text_style(TextRole::Title)
                        } else {
                            app.theme().text_style(TextRole::Secondary)
                        },
                    ),
                )
                .borders(Borders::ALL)
                .border_style(panel_border_style(app, MainPanelFocus::Watchlist)),
        );
        frame.render_widget(loading, symbols_rect);
    } else if let Some(message) = app.group_activation_error() {
        let error = Paragraph::new(message).block(
            Block::default()
                .title(
                    Line::from(format!("Watchlist ({})", app.current_group_label())).style(
                        if app.main_panel_focus() == MainPanelFocus::Watchlist {
                            app.theme().text_style(TextRole::Title)
                        } else {
                            app.theme().text_style(TextRole::Secondary)
                        },
                    ),
                )
                .borders(Borders::ALL)
                .border_style(panel_border_style(app, MainPanelFocus::Watchlist)),
        );
        frame.render_widget(error, symbols_rect);
    } else if let Some(message) = &model.empty_message {
        let empty = Paragraph::new(message.as_str()).block(
            Block::default()
                .title(
                    Line::from(format!("Watchlist ({})", app.current_group_label())).style(
                        if app.main_panel_focus() == MainPanelFocus::Watchlist {
                            app.theme().text_style(TextRole::Title)
                        } else {
                            app.theme().text_style(TextRole::Secondary)
                        },
                    ),
                )
                .borders(Borders::ALL)
                .border_style(panel_border_style(app, MainPanelFocus::Watchlist)),
        );
        frame.render_widget(empty, symbols_rect);
    } else {
        let mut header_cells = vec![
            Cell::from(""),
            Cell::from("Symbol"),
            Cell::from("Change%"),
            Cell::from("Last"),
        ];
        header_cells.extend(rs_columns.iter().map(|window| Cell::from(window.header())));
        let header = Row::new(header_cells).style(app.theme().text_style(TextRole::Header));
        let visible_rows = app.visible_rows();
        let now = std::time::Instant::now();
        let rows = visible_rows.iter().enumerate().map(|(index, row)| {
            let selected =
                app.main_panel_focus() == MainPanelFocus::Watchlist && index == app.selected();
            let direction_style = app.theme().change_style_from_text(&row.change_rate);
            let marker_style = app.theme().selection_style(SelectionRole::Marker);
            let windows = app.relative_strength_windows(&row.security);
            let mut cells = vec![
                Cell::from(format_selection_marker(selected)).style(marker_style),
                Cell::from(row.symbol.clone()).style(app.theme().text_style(TextRole::Symbol)),
                Cell::from(format_change_percent(&row.change_rate)).style(direction_style),
                Cell::from(price_cell(
                    app.theme(),
                    &row.change_rate,
                    &row.last,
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
                .title(
                    Line::from(format!("Watchlist ({})", app.current_group_label())).style(
                        if app.main_panel_focus() == MainPanelFocus::Watchlist {
                            app.theme().text_style(TextRole::Title)
                        } else {
                            app.theme().text_style(TextRole::Secondary)
                        },
                    ),
                )
                .borders(Borders::ALL)
                .border_style(panel_border_style(app, MainPanelFocus::Watchlist)),
        );
        frame.render_widget(table, symbols_rect);
    }
    render_rank::render_rank_panel(frame, app, rank_rect);

    if detail_h > 0 {
        super::render_selected_detail::render_selected_detail(frame, app, chunks[1]);
    }
}

fn render_visible_group_tabs(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let focused = app.main_panel_focus() == MainPanelFocus::Watchlist
        && app.visible_watchlist_focus() == super::model::VisibleWatchlistFocus::Groups;
    let viewport = area.width.saturating_sub(2) as usize;
    app.set_visible_group_viewport_width(viewport);
    let items = app.visible_group_items();
    let offset = app
        .visible_group_scroll_offset()
        .min(items.len().saturating_sub(1));
    let mut used = usize::from(offset > 0);
    let mut spans = Vec::new();
    if offset > 0 {
        spans.push(Span::styled(
            "‹",
            app.theme().selection_style(SelectionRole::Marker),
        ));
    }
    for (index, item) in items.iter().enumerate().skip(offset) {
        let available = viewport.saturating_sub(used);
        if available < 4 {
            break;
        }
        let selected = index == app.visible_group_index();
        let active = item.group_name.as_deref() == app.current_group();
        let max_label = available.saturating_sub(3).min(24);
        let mut label: String = item.label.chars().take(max_label).collect();
        if item.label.chars().count() > max_label && max_label > 1 {
            label.pop();
            label.push('…');
        }
        let text = format!("[{label}] ");
        let width = text.chars().count();
        if used.saturating_add(width) > viewport {
            break;
        }
        let style = if selected && focused {
            app.theme().selection_style(SelectionRole::AccentRow)
        } else if active {
            app.theme().selection_style(SelectionRole::Row)
        } else {
            app.theme().text_style(TextRole::Secondary)
        };
        spans.push(Span::styled(text, style));
        used += width;
    }
    if offset.saturating_add(spans.len()) < items.len() && used < viewport {
        spans.push(Span::styled(
            "›",
            app.theme().selection_style(SelectionRole::Marker),
        ));
    }
    let block = Block::default()
        .title(Line::from("Watchlist Groups").style(if focused {
            app.theme().text_style(TextRole::Title)
        } else {
            app.theme().text_style(TextRole::Secondary)
        }))
        .borders(Borders::ALL)
        .border_style(if focused {
            app.theme().selection_style(SelectionRole::Marker)
        } else {
            app.theme().border_style(BorderRole::Normal)
        });
    frame.render_widget(Paragraph::new(Line::from(spans)).block(block), area);
}

#[cfg(test)]
mod panel_layout_tests {
    use super::*;
    use ratatui::layout::Rect;

    #[test]
    fn wide_layout_puts_breadth_left_top30_middle_watchlist_right() {
        let area = Rect::new(0, 0, 200, 30);
        let (breadth, rank, watchlist) = main_panel_rects(area);
        let breadth = breadth.unwrap();
        assert_eq!(breadth.x, 0);
        assert_eq!(
            breadth.width,
            render_market_breadth::BREADTH_PREFERRED_WIDTH
        );
        assert_eq!(rank.x, breadth.width);
        assert_eq!(watchlist.x, rank.x + rank.width);
        assert_eq!(watchlist.width, RS_SHOW_ALL_MIN_WIDTH);
        assert_eq!(breadth.width + rank.width + watchlist.width, area.width);
        assert_eq!(watchlist_rs_columns(watchlist.width).len(), 5);
    }

    #[test]
    fn constrained_three_column_layout_shrinks_breadth_before_hiding_it() {
        let area = Rect::new(0, 0, 125, 30);
        let (breadth, rank, watchlist) = main_panel_rects(area);
        let breadth = breadth.expect("breadth remains visible at its minimum width");
        assert_eq!(breadth.width, 30);
        assert_eq!(rank.width, TOP30_MIN_WIDTH);
        assert_eq!(watchlist.width, 40);
        assert_eq!(watchlist.x, rank.x + rank.width);
    }

    #[test]
    fn narrow_layout_hides_only_breadth_and_preserves_top30() {
        let area = Rect::new(0, 0, 100, 30);
        let (breadth, rank, watchlist) = main_panel_rects(area);
        assert!(breadth.is_none(), "breadth should not show at width 100");
        assert_eq!(rank.width + watchlist.width, area.width);
        assert!(rank.width >= TOP30_MIN_WIDTH);
        assert!(watchlist.width >= 40);
    }

    #[test]
    fn tiny_layout_stacks_top30_and_watchlist_without_panicking() {
        let area = Rect::new(0, 0, 20, 5);
        let (breadth, rank, watchlist) = main_panel_rects(area);
        assert!(breadth.is_none());
        assert_eq!(rank.width, area.width);
        assert_eq!(watchlist.width, area.width);
        assert_eq!(rank.height + watchlist.height, area.height);
    }

    #[test]
    fn left_panels_are_adjacent_and_disjoint_at_normal_height() {
        let area = Rect::new(0, 3, 42, 40);
        let (breadth, industry) = left_panel_rects(area);
        let industry = industry.expect("industry panel visible");
        assert_eq!(breadth.x, industry.x);
        assert_eq!(breadth.width, industry.width);
        assert_eq!(breadth.y + breadth.height, industry.y);
        assert_eq!(breadth.height, MARKET_BREADTH_STACK_HEIGHT);
        assert_eq!(industry.y + industry.height, area.y + area.height);
    }

    #[test]
    fn industry_collapses_before_breadth_at_short_heights() {
        for height in 0..(MARKET_BREADTH_STACK_HEIGHT + INDUSTRY_PANEL_MIN_HEIGHT) {
            let area = Rect::new(0, 0, 42, height);
            let (breadth, industry) = left_panel_rects(area);
            assert_eq!(breadth, area);
            assert!(industry.is_none());
        }
    }

    #[test]
    fn minimum_both_panel_height_preserves_breadth_rows_and_borders() {
        let height = MARKET_BREADTH_STACK_HEIGHT + INDUSTRY_PANEL_MIN_HEIGHT;
        let area = Rect::new(0, 0, 42, height);
        let (breadth, industry) = left_panel_rects(area);
        assert_eq!(breadth.height, MARKET_BREADTH_STACK_HEIGHT);
        assert_eq!(industry.unwrap().height, INDUSTRY_PANEL_MIN_HEIGHT);
    }
}

fn panel_border_style(app: &App, focus: MainPanelFocus) -> Style {
    if app.main_panel_focus() == focus {
        app.theme().border_style(BorderRole::Focused)
    } else {
        app.theme().border_style(BorderRole::Normal)
    }
}
#[path = "render_helpers.rs"]
mod render_helpers;
use render_helpers::*;
#[cfg(test)]
#[path = "render_tests.rs"]
mod render_tests;
