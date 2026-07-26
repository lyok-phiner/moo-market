//! RS-TUI Phase 007 — Dashboard Production Composition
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
use crate::tui::theme::{BorderRole, SelectionRole, TextRole, TuiTheme};
use crate::tui::watchlist_charts::layout::compute_chart_panel_layout;
use crate::tui::watchlist_charts::model::top4_from;
use crate::tui::watchlist_charts::model::{RowView, SeriesState};
use crate::tui::watchlist_charts::renderer::render_chart;
use crate::tui::watchlist_charts::series::rs_series_from;
use moo_domain::Symbol;

/// Render the Top4 watchlist chart panel into the given area.
///
/// This is the production entry point for the new panel.
/// Call from `render_loaded_content()` instead of the inline watchlist table.
pub(crate) fn render_top4_chart_panel(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let theme = app.theme();

    // Compute the layout
    let layout = compute_chart_panel_layout(area, 24);

    // Render the header
    render_header(frame, theme, app, layout.header);

    // Get top4 rows
    let visible = app.visible_rows();
    let panel = top4_from(&visible);

    // Render each row
    for (i, row_view) in panel.rows.iter().enumerate() {
        let row_rects = &layout.rows[i];

        match row_view {
            RowView::Real(row_data) => {
                // Render Info column
                render_info_column(frame, theme, row_rects.info, row_data);

                // Render RS chart
                let sym_str = format_symbol(&row_data.security);
                let symbol = Symbol::parse(&sym_str);
                if let Ok(sym) = symbol {
                    let rs_series = app
                        .rs_runtime
                        .rs_store()
                        .series(&sym)
                        .map(|ds| rs_series_from(ds, &sym))
                        .unwrap_or_else(|| {
                            crate::tui::watchlist_charts::series::SeriesView::empty(
                                SeriesState::Empty,
                                &row_data.symbol,
                            )
                        });
                    render_chart(frame, theme, row_rects.rs_chart, &rs_series);
                } else {
                    let empty = crate::tui::watchlist_charts::series::SeriesView::empty(
                        SeriesState::Empty,
                        &row_data.symbol,
                    );
                    render_chart(frame, theme, row_rects.rs_chart, &empty);
                }

                // Render Intraday placeholder
                crate::tui::watchlist_charts::renderer::render_intraday_placeholder(
                    frame,
                    theme,
                    row_rects.intraday_chart,
                );
            }
            RowView::Placeholder => {
                // Empty placeholder rows
                render_empty_slot(frame, theme, row_rects.info);
                render_empty_slot(frame, theme, row_rects.rs_chart);
                render_empty_slot(frame, theme, row_rects.intraday_chart);
            }
        }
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

fn render_info_column(
    frame: &mut Frame<'_>,
    theme: &TuiTheme,
    area: Rect,
    row: &crate::tui::watchlist_charts::model::WatchlistChartRowView,
) {
    let text = format!("{} {} {}", row.symbol, row.last, row.change_rate);
    let paragraph = Paragraph::new(Line::from(Span::styled(
        text,
        theme.text_style(TextRole::Symbol),
    )));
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
