//! Watchlist panel + Candle/RS chart composition (P199–P216, LCOL-001/002).
//!
//! Reconstructed during SBAR-003 after an accidental working-tree revert of
//! this file. Dense one-row-per-symbol rendering, R3M-005 cell, and the
//! P241-era Kitty/text dispatch are preserved; behavior is locked by the
//! app_group_picker / r3m005 / r3m007 / sbar001 suites.

use ratatui::{
    layout::Rect,
    style::Modifier,
    text::{Line, Span},
    widgets::Paragraph,
    Frame,
};

use crate::tui::app::App;
use crate::tui::model::MainPanelFocus;
use crate::tui::presentation::list_row::{pad_field, MarketListRow, WatchlistColumns};
use crate::tui::presentation::timeline::{
    rs_chart_header, rs_chart_title_line, rs_header_visible, rs_intraday_render_model,
    RsChartHeader, TimelineRenderModel, ViewportSize, RS_HEADER_ROWS,
};
use crate::tui::theme::{BorderRole, TextRole, TuiTheme};
use crate::tui::watchlist_charts::pixel_renderer::rasterize_timeline;
use crate::tui::watchlist_charts::timeline_renderer::render_timeline;
use crate::tui::{
    price_flash::PriceFlashDirection, watchlist_charts::candle_renderer::render_candles,
};
use crate::tui_rs_data::RSIntradaySeries;
use moo::api::helpers::format_symbol;
use moo_domain::{MarketDate, MinuteIndex, SessionId, Symbol};

type WatchlistTableRowAlias = crate::tui::model::WatchlistTableRow;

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

// Watchlist panel (LCOL-001/002 dense rows)
// ──────────────────────────────────────────────

/// P205 — compact active-group header label with ellipsis truncation.
pub(crate) fn active_group_header_label(label: &str, width: u16) -> String {
    let viewport = width.saturating_sub(6).max(1) as usize;
    let mut text = label.to_string();
    let count = text.chars().count();
    if count > viewport {
        let keep = viewport.saturating_sub(1).max(1);
        text = text.chars().take(keep).collect::<String>() + "…";
    }
    text
}

/// P199/LCOL-001/002 — bordered Watchlist panel: group header + dense
/// one-row-per-symbol body (capacity capped at 10 rows) with a
/// keep-selected-visible window.
pub(crate) fn render_watchlist_panel(frame: &mut Frame<'_>, app: &App, area: Rect) {
    use crate::tui::render::render_layout::WATCHLIST_MAX_VISIBLE_ROWS;

    if area.width < 8 || area.height == 0 {
        return;
    }
    let theme = app.theme();
    let focused = app.main_panel_focus() == MainPanelFocus::Watchlist;
    let block = crate::tui::components::panel_block(
        theme,
        "Watchlist",
        if focused {
            crate::tui::theme::BorderRole::Focused
        } else {
            crate::tui::theme::BorderRole::Normal
        },
    );
    let inner = block.inner(area);
    frame.render_widget(block, area);
    if inner.width < 8 || inner.height == 0 {
        return;
    }

    // R3MCOL-002 — the visible group-name row is removed entirely. The body
    // begins directly below the top border (no blank replacement row). Group
    // identity remains available to non-render consumers via the model.
    let body_y = inner.y;
    let body_h = inner.height;
    if body_h == 0 {
        return;
    }
    let cols =
        crate::tui::presentation::list_row::WatchlistColumns::for_width(inner.width as usize);
    let rows = app.visible_rows();
    let selected = app.selected();
    let total = rows.len();
    let capacity = (body_h as usize).min(WATCHLIST_MAX_VISIBLE_ROWS);
    if capacity == 0 || total == 0 {
        return;
    }
    // Keep the selected row visible (window of `capacity` logical rows).
    let start = selected
        .saturating_sub(capacity.saturating_sub(1))
        .min(total.saturating_sub(capacity));
    for k in 0..capacity {
        let i = start + k;
        if i >= total {
            break;
        }
        let y = body_y + k as u16; // dense: one row per symbol
        render_row(
            frame, app, theme, inner, &rows[i], y, i, selected, focused, &cols,
        );
    }
}

/// Exactly one row (the selected one) shows the selection marker.
pub(crate) const fn row_is_selected(
    focused: bool,
    row_index: usize,
    selected_index: usize,
) -> bool {
    focused && row_index == selected_index
}

/// Render one Watchlist row line at absolute y (dense mapping) with the
/// optional R3M-005 3m% cell appended after Change% when visible.
#[allow(clippy::too_many_arguments)]
fn render_row(
    frame: &mut Frame<'_>,
    app: &App,
    theme: &TuiTheme,
    area: Rect,
    row: &crate::tui::model::WatchlistTableRow,
    y: u16,
    row_index: usize,
    selected_index: usize,
    focused: bool,
    cols: &WatchlistColumns,
) {
    let now = std::time::Instant::now();
    let line = MarketListRow {
        selected: row_is_selected(focused, row_index, selected_index),
        focused: true,
        symbol: &row.symbol,
        last_price: Some(&row.last),
        change_text: Some(&row.change_rate),
        flash_direction: app.price_flash_direction(&row.symbol, now),
    }
    .line(theme, cols);
    // R3M-005 — Rolling 3m% cell appended after Change% when the column is
    // visible; formatting/style come from the shared presentation helper.
    let line = if cols.rolling_3m_width > 0 {
        use crate::tui::presentation::rolling_3m::{format_rolling_3m, rolling_3m_style};
        use crate::tui::presentation::spacing::FIELD_SEPARATOR;
        let mut spans = line.spans;
        spans.push(Span::raw(FIELD_SEPARATOR));
        spans.push(Span::styled(
            pad_field(
                &format_rolling_3m(row.rolling_3m_pct),
                cols.rolling_3m_width,
            ),
            rolling_3m_style(theme, row.rolling_3m_pct),
        ));
        ratatui::text::Line::from(spans)
    } else {
        line
    };
    frame.render_widget(
        ratatui::widgets::Paragraph::new(line),
        Rect {
            x: area.x,
            y,
            width: area.width,
            height: 1,
        },
    );
}

// ──────────────────────────────────────────────
// Chart area (Slot A | Slot B) with Candle + RS per slot
// ──────────────────────────────────────────────

/// P199 — dedicated Candle/RS chart area beside the Watchlist column.
pub(crate) fn render_chart_area(frame: &mut Frame<'_>, app: &App, area: Rect) {
    if area.width < 6 || area.height < 2 {
        return;
    }
    let theme = app.theme();
    let outer_block = ratatui::widgets::Block::default()
        .borders(ratatui::widgets::Borders::ALL)
        .border_style(theme.border_style(BorderRole::Normal));
    let inner = outer_block.inner(area);
    frame.render_widget(outer_block, area);
    if inner.width < 4 || inner.height < 1 {
        return;
    }
    let (left, right) = chart_column_rects(inner);
    render_symbol_chart_slot(
        frame,
        app,
        left,
        crate::tui::chart_view::ChartSlot::A,
        app.chart_view
            .security(crate::tui::chart_view::ChartSlot::A)
            .cloned(),
    );
    render_symbol_chart_slot(
        frame,
        app,
        right,
        crate::tui::chart_view::ChartSlot::B,
        app.chart_view
            .security(crate::tui::chart_view::ChartSlot::B)
            .cloned(),
    );
}

/// Equal slot columns with a one-cell gutter when width permits.
fn chart_column_rects(area: Rect) -> (Rect, Rect) {
    let gutter: u16 = if area.width >= 12 { 1 } else { 0 };
    let avail = area.width.saturating_sub(gutter);
    let left_w = avail / 2 + avail % 2;
    (
        Rect {
            x: area.x,
            y: area.y,
            width: left_w,
            height: area.height,
        },
        Rect {
            x: area.x + left_w + gutter,
            y: area.y,
            width: area.width.saturating_sub(left_w + gutter),
            height: area.height,
        },
    )
}

fn render_symbol_chart_slot(
    frame: &mut Frame<'_>,
    app: &App,
    slot_outer: Rect,
    slot: crate::tui::chart_view::ChartSlot,
    security: Option<moo::Security>,
) {
    if slot_outer.width < 4 || slot_outer.height < 2 {
        return;
    }
    let theme = app.theme();
    let active =
        app.chart_view.is_active(slot) && app.main_panel_focus() == MainPanelFocus::ChartArea;
    // CHDR-001 — canonical live quote for THIS slot's bound symbol: the same
    // Watchlist row fields driven by SymbolViewUpdated. Unbound/missing quotes
    // show the project placeholder.
    // CHDR-003 — the underline decision comes from the SAME canonical
    // `PriceFlashState` the Watchlist Price uses, resolved through the slot's
    // own bound row (`row.symbol` display identity, same key the Watchlist
    // row renderer uses). No chart-specific annotation state is created.
    let quote: Option<(String, String, Option<PriceFlashDirection>)> =
        security.as_ref().and_then(|sec| {
            let rows = app.visible_rows();
            rows.iter().find(|row| &row.security == sec).map(|row| {
                let flash = app.price_flash_direction(&row.symbol, std::time::Instant::now());
                (row.last.clone(), row.change_rate.clone(), flash)
            })
        });
    let block = chart_slot_block(theme, slot, security.as_ref(), active, quote.as_ref());
    let inner = block.inner(slot_outer);
    frame.render_widget(block, slot_outer);
    if inner.width < 3 || inner.height < 1 {
        return;
    }
    match security {
        Some(sec) => {
            let (candle_rect, rs_rect) = chart_rects(inner);
            let row = slot_row(slot);
            render_candle_chart(frame, app, theme, candle_rect, &sec, row);
            render_rs_chart(frame, app, theme, rs_rect, &sec, row);
        }
        None => render_empty_slot(frame, theme, inner),
    }
}

fn chart_slot_block(
    theme: &TuiTheme,
    slot: crate::tui::chart_view::ChartSlot,
    security: Option<&moo::Security>,
    active: bool,
    quote: Option<&(String, String, Option<PriceFlashDirection>)>,
) -> ratatui::widgets::Block<'static> {
    ratatui::widgets::Block::default()
        .title(slot_title_text(slot, security, active, quote))
        .borders(ratatui::widgets::Borders::ALL)
        .border_style(theme.border_style(if active {
            BorderRole::Focused
        } else {
            BorderRole::Normal
        }))
}

pub(crate) fn slot_title_text(
    slot: crate::tui::chart_view::ChartSlot,
    security: Option<&moo::Security>,
    active: bool,
    quote: Option<&(String, String, Option<PriceFlashDirection>)>,
) -> ratatui::text::Line<'static> {
    let theme = crate::tui::theme::active_theme();
    let marker = if active { "*" } else { " " };
    let sym = security
        .map(format_symbol)
        .unwrap_or_else(|| "\u{2014}".to_string());
    let label = format!("[{}{}] {}", slot.as_str(), marker, sym);
    let style = if active {
        theme.selection_style(crate::tui::theme::SelectionRole::AccentRow)
    } else {
        crate::tui::theme::active_theme().text_style(crate::tui::theme::TextRole::Primary)
    };

    let mut spans = vec![Span::styled(label, style)];
    // CHDR-001 — append live price + daily Change% keyed to THIS slot's bound
    // symbol. Style spans separately so Change% coloring never recolors the
    // existing title/symbol span.
    if let Some((price, change, flash)) = quote {
        // CHDR-002 — Price shares the same market-direction semantic style as
        // the daily Change% (canonical helper, no re-parsing, no hard-coded
        // colors). Unavailable values fall back to the helper's neutral path.
        let change_style = crate::tui::presentation::market_text::change_style(theme, change);
        // CHDR-002 — an UNAVAILABLE price is never directionally colored even
        // when Change% is present: it stays neutral.
        let price_unavailable = price.trim().is_empty() || price == "-" || price == "--";
        // CHDR-003 — compose onto the existing directional Price style:
        // (1) reuse the exact Watchlist Price underline composition
        //     (change%-driven base colour + canonical `PriceFlashState`
        //     underline via the Watchlist's own `price_flash::style`
        //     helper) and (2) always add BOLD for a valid Price. Change%
        //     stays plain (never Bold/Underlined by this feature). An
        //     unavailable Price is not emphasized (matches Watchlist).
        let price_style = if price_unavailable {
            theme.text_style(TextRole::Secondary)
        } else {
            crate::tui::presentation::price_flash::style(theme, change, *flash)
                .add_modifier(Modifier::BOLD)
        };
        spans.push(Span::raw("  "));
        spans.push(Span::styled(price.clone(), price_style));
        spans.push(Span::raw(" "));
        spans.push(Span::styled(change.clone(), change_style));
    }
    ratatui::text::Line::from(spans)
}

const fn slot_row(slot: crate::tui::chart_view::ChartSlot) -> usize {
    match slot {
        crate::tui::chart_view::ChartSlot::A => 0,
        crate::tui::chart_view::ChartSlot::B => 1,
    }
}

/// Candle (upper ~2/3) above RS (lower remainder) inside one slot.
fn chart_rects(inner: Rect) -> (Rect, Rect) {
    let candle_h = (inner.height * 2 / 3)
        .max(1)
        .min(inner.height.saturating_sub(1));
    (
        Rect {
            x: inner.x,
            y: inner.y,
            width: inner.width,
            height: candle_h,
        },
        Rect {
            x: inner.x,
            y: inner.y + candle_h,
            width: inner.width,
            height: inner.height - candle_h,
        },
    )
}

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

#[allow(clippy::too_many_arguments)]
fn render_candle_chart(
    frame: &mut Frame<'_>,
    app: &App,
    theme: &TuiTheme,
    rect: Rect,
    security: &moo::Security,
    row: usize,
) {
    if rect.width < 2 || rect.height < 2 {
        return;
    }
    let candle_state = app.data_store.candles.get(security);
    // R3M-002-era dispatch: Kitty pixel renderer when the backend exists,
    // character fallback otherwise (backend availability only).
    if let Some(renderer) = app.candle_pixel_renderer.borrow_mut().as_mut() {
        tracing::debug!(
            target = "kitty_pixel",
            renderer = "candle_pixel",
            row,
            "P241_CHART_RENDER kind=candle mode=image"
        );
        renderer.render(
            frame,
            rect,
            row,
            candle_state,
            &format_symbol(security),
            theme,
        );
    } else {
        tracing::debug!(
            target = "kitty_pixel",
            renderer = "candle_pixel",
            row,
            "P241_CHART_RENDER kind=candle mode=text_fallback"
        );
        render_candles(frame, theme, rect, candle_state);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_rs_chart(
    frame: &mut Frame<'_>,
    app: &App,
    theme: &TuiTheme,
    rect: Rect,
    security: &moo::Security,
    row: usize,
) {
    if rect.width < 3 || rect.height < 2 {
        return;
    }
    let Ok(rs_sym) = Symbol::parse_qualified(format_symbol(security)) else {
        render_empty_slot(frame, theme, rect);
        return;
    };
    let header_rows = if rs_header_visible(rect.height) {
        RS_HEADER_ROWS
    } else {
        0
    };
    let pixel_rect = Rect {
        x: rect.x,
        y: rect.y + header_rows,
        width: rect.width,
        height: rect.height.saturating_sub(header_rows),
    };

    let Some(panel_model) = build_rs_intraday_panel_model(app, &rs_sym) else {
        render_empty_slot(frame, theme, rect);
        return;
    };

    // RSTTL-001 — draw the RS title line (current RS value + benchmark
    // identity) into the reserved header row. Derived from the same canonical
    // series as the pixel model in the same render pass, so it refreshes on
    // the existing revision/redraw lifecycle and can never pair a new slot
    // symbol with an old series.
    if header_rows > 0 {
        if let Some(title_line) = rs_chart_title_line(theme, &panel_model.series) {
            frame.render_widget(
                Paragraph::new(title_line),
                Rect {
                    x: rect.x,
                    y: rect.y,
                    width: rect.width,
                    height: RS_HEADER_ROWS,
                },
            );
        }
    }

    let model = rs_intraday_render_model(
        &panel_model.series,
        ViewportSize {
            width: pixel_rect.width,
            height: pixel_rect.height,
        },
    );

    // Evidence capture (semantics preserved from the pre-revert file).
    if let Some(rev) = app.rs_runtime.snapshot_revision(&rs_sym) {
        if app.rs_render_cache.borrow().evidence_needed(security, rev) {
            rs_evidence_save(&model, row, &format_symbol(security));
            app.rs_render_cache
                .borrow_mut()
                .mark_evidence_saved(security, rev);
        }
    }

    app.rs_runtime
        .health
        .renderer_invocations_total
        .set(app.rs_runtime.health.renderer_invocations_total.get() + 1);

    if let Some(renderer) = app.rs_kitty_pixel_renderer.borrow_mut().as_mut() {
        tracing::debug!(
            target = "kitty_pixel",
            renderer = "kitty_pixel",
            row,
            symbol = %format_symbol(security),
            "P241_CHART_RENDER kind=rs mode=image"
        );
        renderer.render(
            frame,
            pixel_rect,
            row,
            &model,
            &format_symbol(security),
            "rs",
            theme,
        );
    } else {
        tracing::debug!(
            target = "kitty_pixel",
            renderer = "kitty_pixel",
            row,
            symbol = %format_symbol(security),
            "P241_CHART_RENDER kind=rs mode=text_fallback"
        );
        render_timeline(frame, theme, pixel_rect, &model);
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
