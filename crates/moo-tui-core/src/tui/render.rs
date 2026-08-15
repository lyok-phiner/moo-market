use crate::tui::{
    components::{panel_block, popup_block},
    theme::{BorderRole, StatusRole, SurfaceRole},
};
use ratatui::{
    layout::{Constraint, Direction, Layout},
    widgets::{Block, Borders, Paragraph, Wrap},
    Frame,
};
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
#[path = "render_stock_detail.rs"]
mod render_stock_detail;
use super::app::{App, ScreenState};
pub fn draw(frame: &mut Frame<'_>, app: &App) {
    frame.render_widget(
        Block::default().style(app.theme().surface_style(SurfaceRole::Application)),
        frame.area(),
    );
    let mut constraints = Vec::new();
    if app.picker_open() || app.benchmark_picker_open() {
        constraints.push(Constraint::Length(8));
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
    } else if app.benchmark_picker_open() {
        let text = app
            .benchmark_picker_state()
            .map(|picker| {
                let mut out = format!("Active: {}\n", app.rs_benchmark());
                for (i, item) in picker.items.iter().enumerate() {
                    out.push_str(&format!(
                        "{}{}\n",
                        if i == picker.selected_index {
                            "> "
                        } else {
                            "  "
                        },
                        item.label
                    ));
                }
                out.push_str("Enter: apply  Esc: cancel");
                out
            })
            .unwrap_or_else(|| "Benchmark candidates unavailable".to_string());
        let picker = Paragraph::new(text)
            .style(app.theme().surface_style(SurfaceRole::Popup))
            .wrap(Wrap { trim: true })
            .block(popup_block(app.theme(), "RS Benchmark Picker"));
        frame.render_widget(picker, chunks[index]);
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
    render_main_content(frame, app, chunks[index]);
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
    _model: &super::model::LoadedViewModel,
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

    let (breadth_rect, watchlist_rect) = render_layout::main_panel_rects(chunks[0]);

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

    // Replace old inline watchlist table + RS curve panel with Top4 chart panel
    // The new panel handles both loading, error, empty, and real states internally
    crate::tui::watchlist_charts::panel::render_top4_chart_panel(frame, app, watchlist_rect);
    if detail_h > 0 {
        super::render_selected_detail::render_selected_detail(frame, app, chunks[1]);
    }
}

#[path = "render_helpers.rs"]
mod render_helpers;
use render_helpers::*;
