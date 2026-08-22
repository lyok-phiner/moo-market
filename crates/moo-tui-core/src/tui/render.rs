use crate::tui::{
    components::{panel_block, popup_block},
    theme::{BorderRole, StatusRole, SurfaceRole},
};
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    widgets::{Block, Borders, Paragraph, Wrap},
    Frame,
};
#[path = "render_benchmark_picker.rs"]
mod render_benchmark_picker;
#[path = "render_chart_symbol_picker.rs"]
mod render_chart_symbol_picker;
#[path = "render_core_symbols.rs"]
mod render_core_symbols;
#[path = "render_etf_market.rs"]
pub(crate) mod render_etf_market;
#[path = "render_group_picker.rs"]
mod render_group_picker;
#[path = "render_layout.rs"]
pub(crate) mod render_layout;
#[path = "render_market_breadth.rs"]
mod render_market_breadth;
#[cfg(test)]
#[path = "render_market_breadth_tests.rs"]
mod render_market_breadth_tests;
#[path = "render_stock_detail.rs"]
mod render_stock_detail;
use super::app::{App, ScreenState};
pub fn draw(frame: &mut Frame<'_>, app: &App) {
    let frame_area = frame.area();
    if std::env::var("MOO_TRACE_RENDER")
        .is_ok_and(|value| value == "1" || value.eq_ignore_ascii_case("true"))
    {
        tracing::info!(
            target = "render.lifecycle",
            stage = "ROOT_RENDER",
            area_width = frame_area.width,
            area_height = frame_area.height,
            "ROOT_RENDER"
        );
    }

    // P241 — image-safe modal placement. Placement is computed before any
    // rendering: Overlay mode keeps charts untouched and anchors the popup in
    // a region disjoint from all chart image rects; Takeover mode renders an
    // atomic modal-only screen (chart widgets are not rendered in that frame,
    // so their placeholders vanish via the normal buffer diff).
    let exclusions = crate::tui::modal_geometry::chart_image_exclusion_rects(app, frame_area);
    let placement = crate::tui::modal_geometry::active_modal_kind(app).map(|kind| {
        let placement = crate::tui::modal_geometry::modal_placement(kind, frame_area, &exclusions);
        tracing::debug!(
            target = "kitty_pixel",
            "P241_MODAL_PLACEMENT kind={kind:?} mode={:?} rect={:?} image_rects={}",
            placement.mode,
            placement.rect,
            exclusions.len()
        );
        placement
    });
    if let Some(placement) = &placement {
        if placement.mode == crate::tui::modal_geometry::ModalPlacementMode::Takeover {
            frame.render_widget(
                ratatui::widgets::Block::default()
                    .style(app.theme().surface_style(SurfaceRole::Application)),
                frame_area,
            );
            render_modal_overlays(frame, app, placement.rect);
            return;
        }
    }

    frame.render_widget(
        Block::default().style(app.theme().surface_style(SurfaceRole::Application)),
        frame.area(),
    );
    let mut constraints = Vec::new();
    if app.manual_add_open() {
        constraints.push(Constraint::Length(3));
    }
    if app.show_status() {
        constraints.push(Constraint::Length(4));
    }
    constraints.push(Constraint::Min(8));
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(frame.area());
    let mut index = 0;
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
    // SBAR-001: the fixed bottom status-bar surface and its reserved row are
    // removed; main content reclaims the former bottom row. No replacement
    // footer exists.
    render_main_content(frame, app, chunks[index]);

    // P238/P241 — single deterministic overlay section at the placement rect.
    // Overlay popups live in a region disjoint from chart image rects, so no
    // image suppression is needed and charts render normally underneath.
    if let Some(placement) = &placement {
        render_modal_overlays(frame, app, placement.rect);
    }
}

/// Render the active modal popup at the given final rect (P241 shared
/// placement; renderers own no positioning logic).
fn render_modal_overlays(frame: &mut Frame<'_>, app: &App, rect: Rect) {
    if app.picker_open() {
        render_group_picker::render(frame, app, rect);
    }
    if app.chart_symbol_picker_open() {
        render_chart_symbol_picker::render(frame, app, rect);
    }
    if app.benchmark_picker_open() {
        render_benchmark_picker::render(frame, app, rect);
    }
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

    // LCOL-001/002 — stacked left column (Watchlist → Market Breadth →
    // Benchmark) beside the Candle/RS chart area. Watchlist is dense and
    // content-sized (max 10 visible rows); trailing height stays unused.
    let (stack_rect, charts_rect) = render_layout::stack_split(chunks[0]);
    // LCOL-002 — Watchlist height is content-derived: panel overhead (3 rows:
    // borders + group header) plus min(symbol_count, 10) visible dense rows.
    let watchlist_symbol_count = app.visible_rows().len();
    let panels = render_layout::stack_panels(
        stack_rect,
        watchlist_symbol_count,
        render_layout::MARKET_BREADTH_COMPACT_HEIGHT,
    );
    let watchlist_rect = panels.watchlist;
    let breadth_rect = panels.breadth;
    let benchmark_rect = panels.benchmark;
    if std::env::var("MOO_TRACE_RENDER")
        .is_ok_and(|value| value == "1" || value.eq_ignore_ascii_case("true"))
    {
        tracing::info!(
            target = "render.lifecycle",
            stage = "CHART_CONTAINER_RENDER",
            rows_len = app.current_model().map(|m| m.rows.len()).unwrap_or(0),
            selected_index = app.selected(),
            watchlist_width = watchlist_rect.width,
            watchlist_height = watchlist_rect.height,
            "CHART_CONTAINER_RENDER"
        );
    }

    if std::env::var("SBAR_DBG").is_ok() {
        eprintln!(
            "DBGRECTS stack={stack:?} wl={wl:?} br={br:?} bm={bm:?} charts={charts:?}",
            stack = stack_rect,
            wl = watchlist_rect,
            br = breadth_rect,
            bm = benchmark_rect,
            charts = charts_rect,
        );
    }
    // LCOL-003 order (top→bottom): Watchlist → ETF Benchmark → Market Breadth.
    crate::tui::watchlist_charts::panel::render_watchlist_panel(frame, app, watchlist_rect);
    render_etf_market::render_etf_market_panel(frame, app, benchmark_rect);
    render_market_breadth::render_market_breadth_panel(
        frame,
        breadth_rect,
        app.market_breadth(),
        app.theme(),
    );
    crate::tui::watchlist_charts::panel::render_chart_area(frame, app, charts_rect);
    if detail_h > 0 {
        super::render_selected_detail::render_selected_detail(frame, app, chunks[1]);
    }
}

#[path = "render_helpers.rs"]
mod render_helpers;
use render_helpers::*;
