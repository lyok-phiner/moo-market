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
use crate::tui::model::MainPanelFocus;
use crate::tui::presentation::list_row::MarketListRow;
use crate::tui::presentation::timeline::{
    rs_intraday_render_model, select_timeline_widget_for_key, TimelineGeometryAdapter,
    TimelinePresentationPolicy, ViewportSize,
};
use crate::tui::theme::{BorderRole, SelectionRole, StatusRole, TextRole, TuiTheme};
use crate::tui::watchlist_charts::layout::{compute_chart_panel_layout, RowDisplayMode};
use crate::tui::watchlist_charts::model::top4_from;
use crate::tui::watchlist_charts::model::RowView;
use crate::tui::watchlist_charts::timeline_renderer::render_timeline;
use crate::tui_rs_data::RSIntradaySeries;
use moo_domain::Symbol;

/// Render the Top4 watchlist chart panel into the given area.
pub(crate) fn render_top4_chart_panel(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let theme = app.theme();
    let layout = compute_chart_panel_layout(area, 24);
    let display_mode = RowDisplayMode::from_width(area.width);

    render_header(frame, theme, app, layout.header);

    let visible = app.visible_rows();
    let panel = top4_from(&visible);
    tracing::info!(
        target: "watchlist_source_trace",
        stage = "rendered_rows",
        owner = "Watchlist",
        group = ?app.current_group(),
        symbols = ?panel
            .rows
            .iter()
            .filter_map(|row| match row {
                RowView::Real(row) => Some(crate::api::helpers::format_symbol(&row.security)),
                RowView::Placeholder => None,
            })
            .collect::<Vec<_>>(),
        "WATCHLIST_SOURCE_STAGE"
    );

    if let Some(renderer) = app.kitty_pixel_renderer.borrow_mut().as_mut() {
        renderer.clear_invisible_rows(panel.rows.len());
    }

    for (i, row_view) in panel.rows.iter().enumerate() {
        let row_rects = &layout.rows[i];

        tracing::info!(
            target: "intraday_placement",
            row = i,
            symbol = ?match row_view {
                RowView::Real(row) => Some(format_symbol(&row.security)),
                RowView::Placeholder => None,
            },
            row_rect = ?row_rects.info,
            info_rect = ?row_rects.info,
            rs_rect = ?row_rects.rs_chart,
            intraday_rect = ?row_rects.intraday_chart,
            display_mode = ?display_mode,
            "INTRADAY_PLACEMENT_ROW"
        );

        match row_view {
            RowView::Real(row_data) => {
                // Info column: full text in Full/Compact, symbol-only in Narrow
                render_info_column(
                    frame,
                    app,
                    theme,
                    row_rects.info,
                    row_data,
                    display_mode,
                    app.main_panel_focus() == MainPanelFocus::Watchlist && i == app.selected(),
                );

                // RS1m chart — shared pixel pipeline (same renderer type and
                // fallback as the price chart). The RS rect consumes the
                // immutable snapshot only.
                match Symbol::parse_qualified(&format_symbol(&row_data.security)) {
                    Ok(rs_sym) => {
                        let rs_model = app.rs_runtime.snapshot(&rs_sym).map(|snap| {
                            let series = RSIntradaySeries::from_snapshot(&snap);
                            rs_intraday_render_model(
                                &series,
                                ViewportSize {
                                    width: row_rects.rs_chart.width,
                                    height: row_rects.rs_chart.height,
                                },
                            )
                        });
                        match rs_model {
                            Some(model) => {
                                let mut rs_kitty = app.rs_kitty_pixel_renderer.borrow_mut();
                                if let Some(renderer) = rs_kitty.as_mut() {
                                    renderer.render(
                                        frame,
                                        row_rects.rs_chart,
                                        i,
                                        &model,
                                        &format_symbol(&row_data.security),
                                        theme,
                                    );
                                } else {
                                    render_timeline(frame, theme, row_rects.rs_chart, &model);
                                }
                            }
                            None => render_empty_slot(frame, theme, row_rects.rs_chart),
                        }
                    }
                    Err(_) => render_empty_slot(frame, theme, row_rects.rs_chart),
                }

                let row_key = app.data_store.timeline_key_for_symbol(&row_data.security);
                let widget = select_timeline_widget_for_key(
                    &app.data_store,
                    &row_data.security,
                    row_key.as_ref(),
                );
                let spec = TimelinePresentationPolicy::default().derive(&widget);
                let render_model = TimelineGeometryAdapter.layout(
                    &widget,
                    &spec,
                    ViewportSize {
                        width: row_rects.intraday_chart.width,
                        height: row_rects.intraday_chart.height,
                    },
                );

                let mut kitty = app.kitty_pixel_renderer.borrow_mut();
                if let Some(renderer) = kitty.as_mut() {
                    renderer.render(
                        frame,
                        row_rects.intraday_chart,
                        i,
                        &render_model,
                        &format_symbol(&row_data.security),
                        theme,
                    );
                } else {
                    render_timeline(frame, theme, row_rects.intraday_chart, &render_model);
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
        let active = Some(item.group_name.as_str()) == app.current_group();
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
    app: &App,
    theme: &TuiTheme,
    area: Rect,
    row: &crate::tui::watchlist_charts::model::WatchlistChartRowView,
    mode: RowDisplayMode,
    selected: bool,
) {
    let now = std::time::Instant::now();
    let flash = app.price_flash_direction(&row.symbol, now);
    let line = match mode {
        RowDisplayMode::Narrow => MarketListRow {
            selected,
            focused: true,
            symbol: &row.symbol,
            last_price: None,
            change_text: None,
            flash_direction: None,
        }
        .line(theme),
        _ => MarketListRow {
            selected,
            focused: true,
            symbol: &row.symbol,
            last_price: Some(&row.last),
            change_text: Some(&row.change_rate),
            flash_direction: flash,
        }
        .line(theme),
    };
    frame.render_widget(Paragraph::new(line), area);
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
