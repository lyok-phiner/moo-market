use crate::tui::{
    components::{panel_block, popup_block, table_header},
    theme::{BorderRole, SelectionRole, StatusRole, SurfaceRole, TextRole},
};
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::Style,
    text::{Line, Span},
    widgets::{Block, Borders, Cell, Paragraph, Row, Table, Wrap},
    Frame,
};
#[path = "render_benchmark_picker.rs"]
mod render_benchmark_picker;
#[path = "render_core_symbols.rs"]
mod render_core_symbols;
#[path = "render_etf_market.rs"]
mod render_etf_market;
#[path = "render_layout.rs"]
mod render_layout;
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

use render_layout::{
    CHANGE_RATE_WIDTH, LAST_WIDTH, RS_BENCHMARK_WIDTH, RS_COLUMN_WIDTH, SYMBOL_MIN_WIDTH,
};
use render_rs_windows::{format_rs_benchmark, format_rs_window, watchlist_rs_columns};
pub fn draw(frame: &mut Frame<'_>, app: &App) {
    frame.render_widget(
        Block::default().style(app.theme().surface_style(SurfaceRole::Application)),
        frame.area(),
    );
    let mut constraints = Vec::new();
    if app.picker_open() {
        constraints.push(Constraint::Length(5));
    }
    if app.benchmark_picker_open() {
        constraints.push(Constraint::Min(8));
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
            .block(popup_block(app.theme(), "Group Picker"));
        frame.render_widget(picker, chunks[index]);
        index += 1;
    }
    if app.benchmark_picker_open() {
        render_benchmark_picker::render(frame, app, chunks[index]);
        index += 1;
    }
    if app.manual_add_open() {
        let input = Paragraph::new(format!(
            "Add Symbol: {}   Enter: Add   Esc: Cancel   Ctrl+U: Clear",
            app.manual_add_value().unwrap_or("")
        ))
        .style(app.theme().surface_style(SurfaceRole::Popup))
        .block(popup_block(app.theme(), "Add Symbol"));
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
            .block(panel_block(app.theme(), "Diagnostics", BorderRole::Normal));
        frame.render_widget(status, chunks[index]);
        index += 1;
    }
    if app.show_rs_inspector() {
        let inspector = Paragraph::new(render_helpers::render_rs_inspector_text(app))
            .style(app.theme().surface_style(SurfaceRole::Popup))
            .block(popup_block(app.theme(), "RS Runtime Inspector"))
            .wrap(Wrap { trim: true });
        frame.render_widget(inspector, chunks[index]);
    } else {
        render_main_content(frame, app, chunks[index]);
    }
    let status_line = render_bottom_status_bar(app);
    frame.render_widget(Paragraph::new(status_line), chunks[chunks.len() - 1]);
}
fn render_main_content(frame: &mut Frame<'_>, app: &App, area: ratatui::layout::Rect) {
    if app.show_help() {
        let help = Paragraph::new(render_help_text())
            .style(app.theme().surface_style(SurfaceRole::Popup))
            .block(popup_block(app.theme(), "Help / Controls"))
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

    let (breadth_rect, rank_rect, watchlist_rect) = render_layout::main_panel_rects(chunks[0]);

    if let Some(left_area) = breadth_rect {
        let (breadth_area, etf_area) = render_layout::left_panel_rects(left_area);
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
        // Real-time scan hierarchy: directional price/change fields lead, then
        // the flexible symbol identity column, then responsive RS context.
        // The selection marker remains first so keyboard focus is unchanged.
        let mut header_cells = vec![
            Cell::from(""),
            Cell::from("Last"),
            Cell::from("Change%"),
            Cell::from("Symbol"),
            Cell::from("RS ETF"),
        ];
        header_cells.extend(rs_columns.iter().map(|window| Cell::from(window.header())));
        let header = table_header(app.theme(), header_cells);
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
                Cell::from(price_cell(
                    app.theme(),
                    &row.change_rate,
                    &row.last,
                    app.price_flash_direction(&row.symbol, now),
                )),
                Cell::from(format_change_percent(&row.change_rate)).style(direction_style),
                Cell::from(row.symbol.clone()).style(app.theme().text_style(TextRole::Symbol)),
            ];
            let benchmark = app.watchlist_benchmark(&row.security);
            let benchmark_cell = benchmark
                .as_ref()
                .map(|resolved| {
                    Cell::from(format_rs_benchmark(Some(&resolved.benchmark)))
                        .style(app.watchlist_benchmark_style(resolved.source))
                })
                .unwrap_or_else(|| Cell::from("-").style(app.theme().text_style(TextRole::Muted)));
            cells.push(benchmark_cell);
            cells.extend(rs_columns.iter().map(|window| {
                let value = window.value(windows);
                crate::tui::diagnostics::emit_rs(
                    "cell_format",
                    app.engine_benchmark_for_subject(&row.security)
                        .as_ref()
                        .map(|benchmark| {
                            crate::tui::diagnostics::trace_id(
                                &crate::api::helpers::format_symbol(&row.security),
                                benchmark,
                                app.benchmark_assignment_generation,
                            )
                        }),
                    Some(crate::api::helpers::format_symbol(&row.security)),
                    app.engine_benchmark_for_subject(&row.security),
                    app.benchmark_assignment_generation,
                    app.runtime_app_id(),
                    app.relative_strength_feature_state_id(),
                    app.engine_id_for_subject(&row.security),
                    windows,
                    Some(window.header().into()),
                );
                Cell::from(format_rs_window(value)).style(app.theme().change_style(value))
            }));
            Row::new(cells)
        });
        let mut constraints = vec![
            Constraint::Length(SELECTION_MARKER_WIDTH as u16),
            Constraint::Length(LAST_WIDTH as u16),
            Constraint::Length(CHANGE_RATE_WIDTH as u16),
            Constraint::Min(SYMBOL_MIN_WIDTH),
            Constraint::Length(RS_BENCHMARK_WIDTH),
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

fn panel_border_style(app: &App, focus: MainPanelFocus) -> Style {
    if app.main_panel_focus() == focus {
        app.theme().border_style(BorderRole::Focused)
    } else {
        app.theme().border_style(BorderRole::Normal)
    }
}

#[cfg(test)]
#[path = "render_column_priority_tests.rs"]
mod render_column_priority_tests;

#[path = "render_helpers.rs"]
mod render_helpers;
use render_helpers::*;
