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
#[cfg(test)]
#[path = "render_market_breadth_tests.rs"]
mod render_market_breadth_tests;
#[path = "render_rank.rs"]
mod render_rank;
#[path = "render_rs_windows.rs"]
mod render_rs_windows;
#[path = "render_us_industry.rs"]
mod render_us_industry;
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
fn render_industry_detail_page(frame: &mut Frame<'_>, app: &App, area: ratatui::layout::Rect) {
    use crate::tui::model::IndustryDetailLoadState;
    let block = ratatui::widgets::Block::default()
        .title("Industry Detail")
        .borders(ratatui::widgets::Borders::ALL)
        .border_style(app.theme().border_style());
    let inner = block.inner(area);
    frame.render_widget(&block, area);
    match &app.industry_detail {
        None => {
            let text = ratatui::widgets::Paragraph::new("Industry detail unavailable")
                .style(app.theme().error_style());
            frame.render_widget(text, inner);
        }
        Some(state) => match &state.load_state {
            IndustryDetailLoadState::Loading => {
                let text = ratatui::widgets::Paragraph::new(format!(
                    "{}\nCode: {}\n\nLoading industry details...\n\nEsc/q Back",
                    state.industry_name, state.industry_code
                ))
                .style(app.theme().primary_text_style());
                frame.render_widget(text, inner);
            }
            IndustryDetailLoadState::Error(error) => {
                let text = ratatui::widgets::Paragraph::new(format!(
                    "{}\nCode: {}\n\nIndustry detail unavailable: {error}\n\nEsc/q Back",
                    state.industry_name, state.industry_code
                ))
                .style(app.theme().error_style());
                frame.render_widget(text, inner);
            }
            IndustryDetailLoadState::Loaded(result) => {
                render_industry_detail_loaded(frame, app, inner, result);
            }
        },
    }
}

fn render_industry_detail_loaded(
    frame: &mut Frame<'_>,
    app: &App,
    area: ratatui::layout::Rect,
    result: &crate::api::IndustryDetailResult,
) {
    // Section heights:
    //   header 2 (name+code line, change breakdown line)
    //   summary 2 (metrics, last updated)
    //   mover tables get all remaining space (Min 22 for 20 rows + title + header)
    //   footer 1
    let chunks = ratatui::layout::Layout::default()
        .direction(ratatui::layout::Direction::Vertical)
        .constraints([
            ratatui::layout::Constraint::Length(2),
            ratatui::layout::Constraint::Length(2),
            ratatui::layout::Constraint::Min(22),
            ratatui::layout::Constraint::Length(1),
        ])
        .split(area);
    // Header: name, code, change
    let change_str = match result.change_pct {
        Some(pct) if pct.abs() > 0.0 && pct > 0.0 => format!("+{:.2}%", pct),
        Some(pct) if pct.abs() > 0.0 => format!("{:.2}%", pct),
        Some(_) => "0.00%".to_string(),
        None => "--".to_string(),
    };
    let header_text = format!(
        "{}  [{}]  {}",
        result.industry_name, result.industry_code, change_str
    );
    let header_para = ratatui::widgets::Paragraph::new(header_text)
        .style(app.theme().change_style(result.change_pct));
    frame.render_widget(header_para, chunks[0]);
    // Summary: change, up, down, flat, valid, total + last updated
    let last_updated = crate::tui::local_time::format_local_time(
        std::time::UNIX_EPOCH
            + std::time::Duration::from_secs(
                result
                    .fetched_at
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs(),
            ),
    );
    let summary_text = format!(
        "Change: {}  Up: {}  Down: {}  Flat: {}  Valid: {}  Total: {}",
        change_str,
        result.up_count,
        result.down_count,
        result.flat_count,
        result.valid_count,
        result.constituent_count
    );
    let time_text = format!("Last Updated: {}", last_updated);
    let summary_block =
        ratatui::widgets::Block::default().borders(ratatui::widgets::Borders::BOTTOM);
    let summary_chunks = ratatui::layout::Layout::default()
        .direction(ratatui::layout::Direction::Horizontal)
        .constraints([
            ratatui::layout::Constraint::Percentage(70),
            ratatui::layout::Constraint::Percentage(30),
        ])
        .split(chunks[1]);
    frame.render_widget(
        ratatui::widgets::Paragraph::new(summary_text).style(app.theme().primary_text_style()),
        summary_chunks[0],
    );
    frame.render_widget(
        ratatui::widgets::Paragraph::new(time_text).style(app.theme().secondary_text_style()),
        summary_chunks[1],
    );
    // Bottom border for summary row
    let bot_line = ratatui::widgets::Paragraph::new("")
        .style(app.theme().primary_text_style())
        .block(summary_block);
    frame.render_widget(bot_line, chunks[1]);
    // Top Gainers (left) and Top Losers (right)
    let mover_chunks = ratatui::layout::Layout::default()
        .direction(ratatui::layout::Direction::Horizontal)
        .constraints([
            ratatui::layout::Constraint::Percentage(50),
            ratatui::layout::Constraint::Percentage(50),
        ])
        .split(chunks[2]);
    render_mover_table(
        frame,
        app,
        mover_chunks[0],
        "Top Gainers",
        &result.top_gainers,
    );
    render_mover_table(
        frame,
        app,
        mover_chunks[1],
        "Top Losers",
        &result.top_losers,
    );
    // Footer
    let footer =
        ratatui::widgets::Paragraph::new("Esc/q Back").style(app.theme().secondary_text_style());
    frame.render_widget(footer, chunks[3]);
}

fn render_mover_table(
    frame: &mut Frame<'_>,
    app: &App,
    area: ratatui::layout::Rect,
    title: &str,
    entries: &[crate::api::IndustryConstituentQuote],
) {
    let visible = area.height.saturating_sub(2) as usize;
    let rows: Vec<_> = entries
        .iter()
        .take(visible)
        .map(|entry| {
            ratatui::widgets::Row::new(vec![
                ratatui::widgets::Cell::from(entry.symbol.as_str())
                    .style(app.theme().symbol_style()),
                ratatui::widgets::Cell::from(us_industry_truncate_name(
                    &entry.name,
                    (area.width.saturating_sub(25).max(1)) as usize,
                ))
                .style(app.theme().primary_text_style()),
                ratatui::widgets::Cell::from(format_last(entry.last))
                    .style(app.theme().change_style(Some(entry.change_rate))),
                ratatui::widgets::Cell::from(us_industry_format_change(entry.change_rate))
                    .style(app.theme().change_style(Some(entry.change_rate))),
            ])
        })
        .collect();
    if rows.is_empty() {
        let text =
            ratatui::widgets::Paragraph::new("No data").style(app.theme().secondary_text_style());
        frame.render_widget(text, area);
        return;
    }
    let widths = [
        ratatui::layout::Constraint::Length(10),
        ratatui::layout::Constraint::Min(5),
        ratatui::layout::Constraint::Length(10),
        ratatui::layout::Constraint::Length(10),
    ];
    let header = ratatui::widgets::Row::new(vec![
        ratatui::widgets::Cell::from("Sym"),
        ratatui::widgets::Cell::from("Name"),
        ratatui::widgets::Cell::from("Last"),
        ratatui::widgets::Cell::from("Chg%"),
    ])
    .style(ratatui::style::Style::default().add_modifier(ratatui::style::Modifier::BOLD));
    let table = ratatui::widgets::Table::new(rows, widths)
        .header(header)
        .block(
            ratatui::widgets::Block::default()
                .title(title)
                .borders(ratatui::widgets::Borders::LEFT),
        );
    frame.render_widget(table, area);
}

fn us_industry_truncate_name(value: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    let count = value.chars().count();
    if count <= width {
        return value.to_string();
    }
    if width == 1 {
        return "…".into();
    }
    let mut result: String = value.chars().take(width - 1).collect();
    result.push('…');
    result
}

fn us_industry_format_change(value: f64) -> String {
    if value > 0.0 {
        format!("+{value:.2}%")
    } else {
        format!("{value:.2}%")
    }
}

fn format_last(value: f64) -> String {
    if value < 1.0 && value > -1.0 {
        format!("{:.4}", value)
    } else {
        format!("{:.2}", value)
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
    // Fixed one-row status bar at the bottom.
    constraints.push(Constraint::Length(1));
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
    let status_line = render_bottom_status_bar(app);
    frame.render_widget(Paragraph::new(status_line), chunks[chunks.len() - 1]);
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

    if app.page != crate::tui::model::TuiPage::Dashboard {
        render_industry_detail_page(frame, app, content_area);
        return;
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
        let (breadth_area, industry_area) = left_panel_rects(left_area);
        render_market_breadth::render_market_breadth_panel(
            frame,
            breadth_area,
            app.market_breadth(),
            app.theme(),
        );
        if let Some(industry_area) = industry_area {
            render_us_industry::render_us_industry_panel(frame, app, industry_area);
        }
    }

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
            let windows = app.relative_strength_windows(&row.security);
            let mut cells = vec![
                Cell::from(format_selection_marker(selected)).style(marker_style),
                Cell::from(row.symbol.clone()).style(app.theme().symbol_style()),
                Cell::from(format_change_percent(&row.change_rate))
                    .style(direction_style(app.theme(), color)),
                Cell::from(price_cell(
                    app.theme(),
                    color,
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
        app.theme().selection_marker_style()
    } else {
        app.theme().border_style()
    }
}
#[path = "render_helpers.rs"]
mod render_helpers;
use render_helpers::*;
#[cfg(test)]
#[path = "render_tests.rs"]
mod render_tests;
