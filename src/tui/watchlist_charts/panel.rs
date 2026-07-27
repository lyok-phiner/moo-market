//! RS-TUI Phase 007/008 — Dashboard Production Composition + Responsive Polish
//!
//! Composes the Top4 dual-chart watchlist panel into the production dashboard.
//! Bridges App data (RS store, visible rows) to the renderer (SeriesView pipeline).

use ratatui::{
    layout::Rect,
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
    Frame,
};

use crate::api::helpers::format_symbol;
use crate::tui::app::App;
use crate::tui::chart_graphics::rasterizer::ChartPixelPoint;
use crate::tui::model::MainPanelFocus;
use crate::tui::theme::{BorderRole, SelectionRole, StatusRole, TextRole, TuiTheme};
use crate::tui::watchlist_charts::layout::{compute_chart_panel_layout, RowDisplayMode};
use crate::tui::watchlist_charts::model::top4_from;
use crate::tui::watchlist_charts::model::{RowView, SeriesState};
use crate::tui::watchlist_charts::renderer::render_chart;
use crate::tui::watchlist_charts::series::rs_series_from;
use crate::tui::watchlist_charts::series::SeriesView;
use moo_domain::Symbol;

/// Render the Top4 watchlist chart panel into the given area.
pub(crate) fn render_top4_chart_panel(frame: &mut Frame<'_>, app: &App, area: Rect) {
    app.graphics_runtime.borrow_mut().poll_results();
    let theme = app.theme();
    let layout = compute_chart_panel_layout(area, 24);
    let display_mode = RowDisplayMode::from_width(area.width);

    render_header(frame, theme, app, layout.header);

    let visible = app.visible_rows();
    let panel = top4_from(&visible);

    for (i, row_view) in panel.rows.iter().enumerate() {
        let row_rects = &layout.rows[i];

        match row_view {
            RowView::Real(row_data) => {
                // Info column: full text in Full/Compact, symbol-only in Narrow
                render_info_column(frame, theme, row_rects.info, row_data, display_mode);

                // RS chart
                let rs_series = build_rs_series(app, row_data);
                render_chart(frame, theme, row_rects.rs_chart, &rs_series);

                // Intraday: always query the data first, then decide how to display
                let intraday_series = build_intraday_series(app, &row_data.security);
                match display_mode {
                    RowDisplayMode::Narrow => {
                        // Narrow: show compact intraday status text in the info area
                        // or directly below the symbol line
                        render_intraday_compact_state(
                            frame,
                            theme,
                            row_rects.info,
                            &intraday_series,
                            &row_data.symbol,
                        );
                    }
                    _ => {
                        render_intraday_chart(
                            frame,
                            app,
                            theme,
                            row_rects.intraday_chart,
                            &row_data.symbol,
                            i,
                            &intraday_series,
                        );
                    }
                }
            }
            RowView::Placeholder => {
                render_empty_slot(frame, theme, row_rects.info);
                render_empty_slot(frame, theme, row_rects.rs_chart);
                if display_mode != RowDisplayMode::Narrow {
                    render_empty_slot(frame, theme, row_rects.intraday_chart);
                }
            }
        }
    }
}

/// Extract RS series for one symbol from the App's RS store.
fn build_rs_series(
    app: &App,
    row_data: &crate::tui::watchlist_charts::model::WatchlistChartRowView,
) -> SeriesView {
    let sym_str = format_symbol(&row_data.security);
    match Symbol::parse(&sym_str) {
        Ok(sym) => app
            .rs_runtime
            .rs_series(&sym)
            .map(|ds| rs_series_from(ds, &sym))
            .unwrap_or_else(|| SeriesView::empty(SeriesState::Empty, &row_data.symbol)),
        Err(_) => SeriesView::empty(SeriesState::Empty, &row_data.symbol),
    }
}

/// Extract intraday price series for one symbol from App's intraday store.
fn build_intraday_series(app: &App, security: &crate::Security) -> SeriesView {
    let sym_str = format_symbol(security);
    if std::env::var("MOO_INTRADAY_FIXTURE").as_deref() == Ok("1") {
        return crate::tui::watchlist_charts::intraday_contract::fixture_intraday_series(&sym_str);
    }
    match app.intraday_series(&sym_str) {
        Some(points) => crate::tui::watchlist_charts::intraday_contract::intraday_points_to_series(
            points, &sym_str,
        ),
        None => SeriesView::empty(SeriesState::Empty, &sym_str),
    }
}

fn render_header(frame: &mut Frame<'_>, theme: &TuiTheme, app: &App, area: Rect) {
    let focused = app.main_panel_focus() == MainPanelFocus::Watchlist
        && app.visible_watchlist_focus() == crate::tui::model::VisibleWatchlistFocus::Groups;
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
            theme.selection_style(SelectionRole::Marker),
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
        let style = if active {
            theme.selection_style(SelectionRole::Marker)
        } else if selected && focused {
            theme.selection_style(SelectionRole::AccentRow)
        } else {
            theme.text_style(TextRole::Secondary)
        };
        spans.push(Span::styled(text, style));
        used += width;
    }
    if offset.saturating_add(spans.len()) < items.len() && used < viewport {
        spans.push(Span::styled(
            "›",
            theme.selection_style(SelectionRole::Marker),
        ));
    }
    let block = Block::default()
        .title(Line::from("Watchlist Groups").style(if focused {
            theme.text_style(TextRole::Title)
        } else {
            theme.text_style(TextRole::Secondary)
        }))
        .borders(Borders::ALL)
        .border_style(if focused {
            theme.selection_style(SelectionRole::Marker)
        } else {
            theme.border_style(BorderRole::Normal)
        });
    frame.render_widget(Paragraph::new(Line::from(spans)).block(block), area);
}

/// Render the info column text.
///
/// In Full/Compact mode: "AAPL 150.00 +1.23%"
/// In Narrow mode: "AAPL" (symbol only)
fn render_info_column(
    frame: &mut Frame<'_>,
    theme: &TuiTheme,
    area: Rect,
    row: &crate::tui::watchlist_charts::model::WatchlistChartRowView,
    mode: RowDisplayMode,
) {
    let text = match mode {
        RowDisplayMode::Narrow => row.symbol.clone(),
        _ => format!("{} {} {}", row.symbol, row.last, row.change_rate),
    };
    let paragraph = Paragraph::new(Line::from(Span::styled(
        text,
        theme.text_style(TextRole::Symbol),
    )));
    frame.render_widget(paragraph, area);
}

/// Render a compact intraday state summary suitable for narrow layouts.
/// Shows point count and status text when a full chart is not possible.
fn render_intraday_compact_state(
    frame: &mut Frame<'_>,
    theme: &TuiTheme,
    area: Rect,
    series: &SeriesView,
    symbol: &str,
) {
    if area.width < 5 || area.height < 1 {
        return;
    }
    let text = match series.state {
        SeriesState::Loading => format!("{}: 1 pt", symbol),
        SeriesState::Ready => format!("{}: {} pts", symbol, series.points.len()),
        SeriesState::Empty => String::new(),
        SeriesState::Stale => format!("{}: stale", symbol),
        SeriesState::Error => format!("{}: err", symbol),
    };
    if !text.is_empty() {
        let paragraph = Paragraph::new(Line::from(Span::styled(
            text,
            theme.text_style(TextRole::Secondary),
        )));
        frame.render_widget(paragraph, area);
    }
}

// ──────────────────────────────────────────────
// Graphics-aware intraday renderer
// ──────────────────────────────────────────────

/// Determines which renderer to use for the intraday chart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IntradayRenderMode {
    Loading,
    NoData,
    Graphics,
    UnicodeFallback,
}

/// Determine the intraday render mode based on series state and backend.
fn determine_intraday_mode(app: &App, series: &SeriesView) -> IntradayRenderMode {
    match series.state {
        SeriesState::Loading => return IntradayRenderMode::Loading,
        SeriesState::Empty => return IntradayRenderMode::NoData,
        SeriesState::Error => return IntradayRenderMode::NoData,
        SeriesState::Ready | SeriesState::Stale => {}
    }
    if series.points.is_empty() {
        return IntradayRenderMode::NoData;
    }
    // Check if a graphics backend is potentially available.
    // Protocol may not be created yet (created lazily in render_graphics_chart).
    let gs = app.chart_graphics.borrow();
    if gs.backend.is_graphical() && gs.picker.is_some() {
        IntradayRenderMode::Graphics
    } else {
        IntradayRenderMode::UnicodeFallback
    }
}

/// Render the intraday chart, dispatching to graphics or Unicode renderer.
fn render_intraday_chart(
    frame: &mut Frame<'_>,
    app: &App,
    theme: &TuiTheme,
    area: Rect,
    symbol: &str,
    slot: usize,
    series: &SeriesView,
) {
    if area.width < 3 || area.height < 2 {
        return;
    }
    let mode = determine_intraday_mode(app, series);
    tracing::info!(
        target: "intraday_diag",
        symbol = %symbol,
        series_state = ?series.state,
        area_width = area.width,
        area_height = area.height,
        "PANEL_DIAG"
    );
    tracing::info!(
        ?symbol,
        ?mode,
        points = series.points.len(),
        "INTRADAY_RENDER_MODE"
    );
    match mode {
        IntradayRenderMode::Loading => {
            render_label_with_theme(frame, theme, area, "loading..", StatusRole::Pending);
        }
        IntradayRenderMode::NoData => {
            render_label_with_theme(frame, theme, area, "no data", StatusRole::Warning);
        }
        IntradayRenderMode::Graphics => {
            render_graphics_chart(frame, app, area, symbol, slot, series);
        }
        IntradayRenderMode::UnicodeFallback => {
            render_chart(frame, theme, area, series);
        }
    }
}

/// Render the chart using ratatui-image graphics protocol with performance tracing.
fn render_graphics_chart(
    frame: &mut Frame<'_>,
    app: &App,
    area: Rect,
    symbol: &str,
    slot: usize,
    series: &SeriesView,
) {
    let points: Vec<ChartPixelPoint> = series
        .points
        .iter()
        .filter(|p| p.status == crate::curve::model::CurvePointStatus::Valid)
        .map(|p| ChartPixelPoint {
            session_index: p.session_index,
            price: p.value.unwrap_or(0.0),
        })
        .collect();
    if points.is_empty() {
        render_label_with_theme(frame, app.theme(), area, "no data", StatusRole::Warning);
        app.graphics_runtime.borrow_mut().clear_slot(slot);
        return;
    }

    let cell_w = area.width.saturating_sub(2).max(1);
    let cell_h = area.height.saturating_sub(2).max(1);
    let (font_w, font_h) = app
        .chart_graphics
        .borrow()
        .picker
        .as_ref()
        .map(|p| (p.font_size().width, p.font_size().height))
        .unwrap_or((10, 20));
    let pixel_width = cell_w as u32 * font_w as u32;
    let pixel_height = cell_h as u32 * font_h as u32;
    let revision = crate::tui::chart_graphics::state::current_series_revision();
    tracing::info!(
        symbol = %symbol,
        point_count = points.len(),
        series_revision = revision,
        "REFRESH_DIAG stage=series_rebuilt"
    );
    tracing::info!(
        target: "intraday_diag",
        slot,
        symbol = %symbol,
        generation = app.graphics_runtime.borrow().current_generation(slot).0,
        series_revision = revision,
        point_count = points.len(),
        pixel_width,
        pixel_height,
        "GRAPHICS_DIAG stage=request"
    );

    let mut runtime = app.graphics_runtime.borrow_mut();
    let enqueued = runtime.request_render(
        slot,
        symbol,
        revision,
        &points,
        None,
        cell_w,
        cell_h,
        pixel_width,
        pixel_height,
        390,
        series.metadata.session_date.year as i64 * 10_000
            + series.metadata.session_date.month as i64 * 100
            + series.metadata.session_date.day as i64,
    );
    tracing::info!(
        target: "intraday_diag",
        slot,
        symbol = %symbol,
        enqueued,
        "GRAPHICS_DIAG stage=request_result"
    );
    let Some(state) = runtime.slot_state(slot) else {
        render_label_with_theme(frame, app.theme(), area, "loading..", StatusRole::Pending);
        return;
    };
    let key_matches = state.ready_key.as_ref().is_some_and(|key| {
        key.slot == slot
            && key.symbol == symbol
            && key.series_revision == revision
            && key.cell_width == cell_w
            && key.cell_height == cell_h
            && key.pixel_width == pixel_width
            && key.pixel_height == pixel_height
    });
    if !key_matches {
        tracing::debug!(slot, ?symbol, "GRAPHICS_CUTOVER event=loading_rendered");
        render_label_with_theme(frame, app.theme(), area, "loading..", StatusRole::Pending);
        return;
    }
    if !runtime.update_protocol_for_slot(slot) {
        tracing::debug!(slot, ?symbol, "GRAPHICS_CUTOVER event=fallback_rendered");
        render_chart(frame, app.theme(), area, series);
        return;
    }
    if let Some(protocol) = runtime.slot_protocol(slot) {
        tracing::debug!(slot, ?symbol, "GRAPHICS_CUTOVER event=ready_hit");
        frame.render_widget(ratatui_image::Image::new(protocol), area);
    } else {
        render_chart(frame, app.theme(), area, series);
    }
}

/// Render a themed label (helper)
fn render_label_with_theme(
    frame: &mut Frame<'_>,
    theme: &TuiTheme,
    area: Rect,
    text: &str,
    role: StatusRole,
) {
    let paragraph = Paragraph::new(Line::from(Span::styled(text, theme.status_style(role))));
    frame.render_widget(paragraph, area);
}

fn render_empty_slot(frame: &mut Frame<'_>, theme: &TuiTheme, area: Rect) {
    if area.width < 2 || area.height < 1 {
        return;
    }
    let paragraph = Paragraph::new(Line::from(Span::styled(
        "—",
        theme.text_style(TextRole::Muted),
    )));
    frame.render_widget(paragraph, area);
}
