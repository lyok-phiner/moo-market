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

use crate::tui::app::App;
use crate::tui::model::MainPanelFocus;
use crate::tui::presentation::list_row::MarketListRow;
use crate::tui::presentation::timeline::{
    rs_chart_header, rs_header_visible, rs_intraday_render_model, select_timeline_widget_cached,
    RsChartHeader, TimelineGeometryAdapter, TimelinePresentationPolicy, TimelineRenderModel,
    ViewportSize, RS_HEADER_ROWS,
};
use crate::tui::theme::{BorderRole, SelectionRole, StatusRole, TextRole, TuiTheme};
use crate::tui::watchlist_charts::layout::{compute_chart_panel_layout, RowDisplayMode};
use crate::tui::watchlist_charts::model::top4_from;
use crate::tui::watchlist_charts::model::RowView;
use crate::tui::watchlist_charts::pixel_renderer::rasterize_timeline;
use crate::tui::watchlist_charts::timeline_renderer::render_timeline;
use crate::tui_rs_data::RSIntradaySeries;
use moo::api::helpers::format_symbol;
use moo_domain::{MarketDate, MinuteIndex, SessionId, Symbol};

#[derive(Debug, Clone)]
pub(crate) struct RSIntradayPanelModel {
    pub series: RSIntradaySeries,
    pub header: RsChartHeader,
    pub completed_len: usize,
    /// The completed semantic points before the optional mutable live tail.
    /// This is derived from the same authoritative series used by rendering.
    pub completed_points: Vec<crate::tui_rs_data::RSIntradayPoint>,
    pub live_tail: Option<crate::tui_rs_data::RSIntradayPoint>,
}

pub(crate) fn build_rs_intraday_panel_model(
    app: &App,
    rs_sym: &Symbol,
) -> Option<RSIntradayPanelModel> {
    let snap = app.rs_runtime.snapshot(rs_sym)?;
    let completed_len = RSIntradaySeries::from_snapshot(&snap)
        .points
        .iter()
        .filter(|point| {
            point.kind == crate::tui_rs_data::SeriesPointKind::Valid && point.value.is_some()
        })
        .count();
    let mut series = RSIntradaySeries::from_snapshot(&snap);
    let completed_points = series
        .points
        .iter()
        .copied()
        .filter(|point| {
            point.kind == crate::tui_rs_data::SeriesPointKind::Valid && point.value.is_some()
        })
        .collect();
    let current_live = app.rs_runtime.live_rs(rs_sym).filter(|live| {
        if live.symbol != *rs_sym || live.calculation_version != "cumulative_session_v2" {
            return false;
        }
        let Some(benchmark) = app.rs_runtime.tracked_benchmark(rs_sym) else {
            return false;
        };
        if live.benchmark != benchmark {
            return false;
        }
        let Some((_, benchmark_code)) = benchmark.as_str().split_once('.') else {
            return false;
        };
        let tracked_code = rs_sym
            .as_str()
            .split_once('.')
            .map_or(rs_sym.as_str(), |(_, code)| code);
        let tracked_security = moo::Security::new(moo::Market::Us, tracked_code);
        let benchmark_security = moo::Security::new(moo::Market::Us, benchmark_code);
        let Some(tracked_key) = app.data_store.timeline_key_for_symbol(&tracked_security) else {
            return false;
        };
        let Some(benchmark_key) = app.data_store.timeline_key_for_symbol(&benchmark_security)
        else {
            return false;
        };
        let Some(tracked) = app.data_store.timeline_snapshot_by_key(&tracked_key) else {
            return false;
        };
        let Some(benchmark_snapshot) = app.data_store.timeline_snapshot_by_key(&benchmark_key)
        else {
            return false;
        };
        let Some(tracked_forming) = tracked.forming_bar.as_ref() else {
            return false;
        };
        let Some(benchmark_forming) = benchmark_snapshot.forming_bar.as_ref() else {
            return false;
        };
        let (Ok(year), Ok(month), Ok(day)) = (
            tracked_forming.market_session[0..4].parse::<i32>(),
            tracked_forming.market_session[5..7].parse::<u8>(),
            tracked_forming.market_session[8..10].parse::<u8>(),
        ) else {
            return false;
        };
        let session = SessionId::new(MarketDate::new(year, month, day));
        let Ok(minute) =
            MinuteIndex::from_session_timestamp(session, tracked_forming.last_update_ts)
        else {
            return false;
        };
        live.tracked_completed_revision == tracked.completed_revision
            && live.tracked_live_revision == tracked.live_revision
            && live.benchmark_completed_revision == benchmark_snapshot.completed_revision
            && live.benchmark_live_revision == benchmark_snapshot.live_revision
            && live.forming_minute == minute.value().to_string()
            && tracked_forming.market_session == benchmark_forming.market_session
            && tracked_forming.minute_identity == benchmark_forming.minute_identity
    });
    if let Some(live) = current_live {
        series.append_live_tail(live);
    }
    let header = rs_chart_header(&series)?;
    let live_tail = current_live.and_then(|_| {
        series
            .points
            .iter()
            .rev()
            .find(|point| {
                point.kind == crate::tui_rs_data::SeriesPointKind::Valid && point.value.is_some()
            })
            .copied()
    });
    Some(RSIntradayPanelModel {
        series,
        header,
        completed_len,
        completed_points,
        live_tail,
    })
}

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
                RowView::Real(row) => Some(moo::api::helpers::format_symbol(&row.security)),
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
                // immutable snapshot only; a 2-row text legend (title + latest
                // value) sits above the pixel chart.
                // 000P.5: the series/model/raster are rebuilt ONLY when the
                // snapshot revision or viewport changes; unchanged rows reuse
                // the cached model and header (never a per-frame rebuild).
                match Symbol::parse_qualified(format_symbol(&row_data.security)) {
                    Ok(rs_sym) => {
                        let header_rows = if rs_header_visible(row_rects.rs_chart.height) {
                            RS_HEADER_ROWS
                        } else {
                            0
                        };
                        let pixel_rect = Rect {
                            x: row_rects.rs_chart.x,
                            y: row_rects.rs_chart.y + header_rows,
                            width: row_rects.rs_chart.width,
                            height: row_rects.rs_chart.height.saturating_sub(header_rows),
                        };
                        let viewport = (pixel_rect.width, pixel_rect.height);
                        let revision = app.rs_runtime.snapshot_revision(&rs_sym);
                        let cached = revision.map(|rev| {
                            let cache = app.rs_render_cache.borrow();
                            cache.get(&row_data.security, rev, viewport).cloned()
                        });
                        let (model, header) = if let Some(cached) = cached.flatten() {
                            (cached.model, cached.header)
                        } else {
                            let Some(panel_model) = build_rs_intraday_panel_model(app, &rs_sym)
                            else {
                                render_empty_slot(frame, theme, row_rects.rs_chart);
                                continue;
                            };
                            let series = panel_model.series;
                            let header = panel_model.header;
                            let model = rs_intraday_render_model(
                                &series,
                                ViewportSize {
                                    width: pixel_rect.width,
                                    height: pixel_rect.height,
                                },
                            );
                            moo::app::runtime::rs_trace::trace(
                                "rs_render_model",
                                &[
                                    ("symbol", format_symbol(&row_data.security)),
                                    ("segments", model.segments.len().to_string()),
                                    (
                                        "points",
                                        model
                                            .segments
                                            .iter()
                                            .map(|segment| segment.points.len())
                                            .sum::<usize>()
                                            .to_string(),
                                    ),
                                    ("viewport", format!("{}x{}", viewport.0, viewport.1)),
                                    (
                                        "reused",
                                        revision
                                            .map(|rev| rev.to_string())
                                            .unwrap_or_else(|| "none".to_string()),
                                    ),
                                ],
                            );
                            if let Some(rev) = revision {
                                let mut cache = app.rs_render_cache.borrow_mut();
                                cache.insert(
                                    row_data.security.clone(),
                                    rev,
                                    viewport,
                                    model.clone(),
                                    Some(header.clone()),
                                );
                            }
                            (model, Some(header))
                        };
                        if let Some(header) = &header {
                            render_rs_header(
                                frame,
                                theme,
                                Rect {
                                    x: row_rects.rs_chart.x,
                                    y: row_rects.rs_chart.y,
                                    width: row_rects.rs_chart.width,
                                    height: header_rows,
                                },
                                header,
                            );
                        }
                        moo::app::runtime::rs_trace::trace(
                            "rs_panel_geometry",
                            &[
                                ("symbol", format_symbol(&row_data.security)),
                                ("row", i.to_string()),
                                (
                                    "rs_rect",
                                    format!(
                                        "{}x{}@{},{}",
                                        row_rects.rs_chart.width,
                                        row_rects.rs_chart.height,
                                        row_rects.rs_chart.x,
                                        row_rects.rs_chart.y
                                    ),
                                ),
                                ("header_rows", header_rows.to_string()),
                                (
                                    "pixel_rect",
                                    format!(
                                        "{}x{}@{},{}",
                                        pixel_rect.width,
                                        pixel_rect.height,
                                        pixel_rect.x,
                                        pixel_rect.y
                                    ),
                                ),
                            ],
                        );
                        // Evidence frame: raster + PNG at most once per revision.
                        if let Some(rev) = revision {
                            let needed = app
                                .rs_render_cache
                                .borrow()
                                .evidence_needed(&row_data.security, rev);
                            if needed {
                                rs_evidence_save(&model, i, &format_symbol(&row_data.security));
                                app.rs_render_cache
                                    .borrow_mut()
                                    .mark_evidence_saved(&row_data.security, rev);
                            }
                        }
                        app.rs_runtime
                            .health
                            .renderer_invocations_total
                            .set(app.rs_runtime.health.renderer_invocations_total.get() + 1);
                        moo::app::runtime::rs_trace::trace(
                            "rs_renderer_invoked",
                            &[
                                ("symbol", format_symbol(&row_data.security)),
                                ("row", i.to_string()),
                                ("reused", revision.is_none().to_string()),
                            ],
                        );
                        let mut rs_kitty = app.rs_kitty_pixel_renderer.borrow_mut();
                        if let Some(renderer) = rs_kitty.as_mut() {
                            moo::app::runtime::rs_trace::trace(
                                "rs_renderer_selection",
                                &[("mode", "pixel".to_string())],
                            );
                            renderer.render(
                                frame,
                                pixel_rect,
                                i,
                                &model,
                                &format_symbol(&row_data.security),
                                "rs",
                                theme,
                            );
                        } else {
                            moo::app::runtime::rs_trace::trace(
                                "rs_renderer_selection",
                                &[("mode", "fallback".to_string())],
                            );
                            render_timeline(frame, theme, pixel_rect, &model);
                        }
                    }
                    Err(_) => render_empty_slot(frame, theme, row_rects.rs_chart),
                }

                let row_key = app.data_store.timeline_key_for_symbol(&row_data.security);
                let widget = select_timeline_widget_cached(
                    &mut app.timeline_widget_cache.borrow_mut(),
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
                        "intraday",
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

/// Render the RS1m text legend (title + latest value) above the pixel chart.
fn render_rs_header(frame: &mut Frame<'_>, theme: &TuiTheme, area: Rect, header: &RsChartHeader) {
    if area.width < 3 || area.height == 0 {
        return;
    }
    let lines = vec![
        Line::from(Span::styled(
            header.title.clone(),
            theme.text_style(TextRole::Title),
        )),
        Line::from(Span::styled(
            header.latest.clone(),
            theme.text_style(TextRole::Primary),
        )),
    ];
    frame.render_widget(Paragraph::new(lines), area);
}

/// Save a deterministic RS pixel evidence frame when `MOO_L4_ARTIFACT_DIR` is
/// set (production screenshots). Uses the shared rasterizer; no renderer change.
fn rs_evidence_save(model: &TimelineRenderModel, row: usize, symbol: &str) {
    let Ok(dir) = std::env::var("MOO_L4_ARTIFACT_DIR") else {
        return;
    };
    let safe_symbol = symbol.replace(['/', ':', '.'], "_");
    let path = std::path::Path::new(&dir).join(format!("rs-frame-row-{row}-{safe_symbol}.png"));
    let (rgba, _) = rasterize_timeline(model, model.plot_width as u32, model.plot_height as u32);
    let Some(image) =
        image::RgbaImage::from_raw(model.plot_width as u32, model.plot_height as u32, rgba)
    else {
        return;
    };
    if let Err(error) = image::DynamicImage::ImageRgba8(image).save(&path) {
        tracing::warn!(target: "kitty_pixel", ?path, %error, "RS_PIXEL_EVIDENCE_SAVE_FAILED");
    } else {
        tracing::info!(target: "kitty_pixel", ?path, "RS_PIXEL_EVIDENCE_FRAME_SAVED");
    }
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
