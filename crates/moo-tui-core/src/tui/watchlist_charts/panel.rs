//! Watchlist panel + Candle/RS chart composition (P199–P216, LCOL-001/002).
//!
//! Reconstructed during SBAR-003 after an accidental working-tree revert of
//! this file. Dense one-row-per-symbol rendering, R3M-005 cell, and the
//! P241-era Kitty/text dispatch are preserved; behavior is locked by the
//! app_group_picker / r3m005 / r3m007 / sbar001 suites.

use ratatui::{
    layout::Rect,
    text::{Line, Span},
    widgets::Paragraph,
    Frame,
};

use crate::tui::app::App;
use crate::tui::model::MainPanelFocus;
use crate::tui::presentation::list_row::{pad_field, MarketListRow, WatchlistColumns};
use crate::tui::presentation::timeline::{
    rs_header_visible, rs_intraday_render_model, TimelineRenderModel, ViewportSize, RS_HEADER_ROWS,
};
use crate::tui::price_flash::PriceFlashDirection;
use crate::tui::theme::{BorderRole, TextRole, TuiTheme};
use crate::tui::watchlist_charts::pixel_renderer::rasterize_timeline;
use crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model;
use moo::api::helpers::format_symbol;
use moo_domain::Symbol;

type WatchlistTableRowAlias = crate::tui::model::WatchlistTableRow;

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
        flash_direction: app.price_flash_direction(&row.security, now),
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
                let flash = app.price_flash_direction(&row.security, std::time::Instant::now());
                (row.last.clone(), row.change_rate.clone(), flash)
            })
        });
    let block = chart_slot_block(
        theme,
        slot,
        security.as_ref(),
        active,
        quote.as_ref(),
        Some(app),
    );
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
    app_ref: Option<&App>,
) -> ratatui::widgets::Block<'static> {
    ratatui::widgets::Block::default()
        .title(slot_title_text(slot, security, active, quote, app_ref))
        .borders(ratatui::widgets::Borders::ALL)
        .border_style(theme.border_style(if active {
            BorderRole::Focused
        } else {
            BorderRole::Normal
        }))
}

pub(crate) fn slot_title_text(
    _slot: crate::tui::chart_view::ChartSlot,
    security: Option<&moo::Security>,
    active: bool,
    quote: Option<&(String, String, Option<PriceFlashDirection>)>,
    app_ref: Option<&App>,
) -> ratatui::text::Line<'static> {
    let theme = crate::tui::theme::active_theme();
    let sym = security
        .map(|s| format_symbol(s))
        .unwrap_or_else(|| "\u{2014}".to_string());

    // Phase-004: Remove the brackets [] around the active marker
    let label = if active {
        format!("* {}", sym)
    } else {
        format!("  {}", sym)
    };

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
            theme.text_style(crate::tui::theme::TextRole::Secondary)
        } else {
            crate::tui::presentation::price_flash::style(theme, change, *flash)
                .add_modifier(ratatui::style::Modifier::BOLD)
        };
        spans.push(Span::raw("  "));
        spans.push(Span::styled(price.clone(), price_style));
        spans.push(Span::raw(" "));
        spans.push(Span::styled(change.clone(), change_style));

        if let Some(app) = app_ref {
            // Already handled in the title line via rs_adapter.
            // We just let the title render inside the slot border header.
            // Oh, but the chart frame title also added something in Phase-004.
            // Phase-004 logic was putting the benchmark inside the outer slot brackets.
            // Let's look at the instructions. The user is seeing `[IGV RS -0.43%]`
            // and no IGV -1.23%. This implies the brackets are coming from `slot_title_text`.
            // Wait, yes, the code here pushes:
            // `spans.push(Span::styled(" [", neutral));`
            // `spans.push(Span::styled(bench_code.to_string(), ...))`
            // `spans.push(Span::styled(" RS ", neutral));`
            // then it pushes `rs_value`
            // then it pushes `if let Some(bc) = bench_change { spans.push(Span::styled(" | ", neutral)); ... }`
            // BUT what if `bench_change` is None? It doesn't push `| [N/A]`.
            // That's exactly why the screenshot shows `[IGV RS -0.43%]` and stops!

            if let Some(sec_ref) = security {
                if let Ok(sym) = moo_domain::Symbol::parse_qualified(&format!(
                    "{}.{}",
                    match sec_ref.market {
                        moo::Market::Us => "US",
                        moo::Market::Hk => "HK",
                        _ => "",
                    },
                    sec_ref.code
                )) {
                    if let Some(rs_model) = app.rs_runtime.snapshot(&sym) {
                        let bench_sym = rs_model.benchmark;
                        if let Some(_) = moo::api::helpers::us_security_from_symbol(&bench_sym) {
                            let mut bench_change = None;
                            let mut rs_value = None;

                            // P013 Fix: In Phase-010 we discovered `us_security_from_symbol` creates mismatched Security definitions
                            // compared to `r.security`. So we should match `code` string directly.
                            let bench_code = bench_sym
                                .as_str()
                                .rsplit('.')
                                .next()
                                .unwrap_or(bench_sym.as_str());

                            let core_sec = moo::Security {
                                market: moo::Market::Us, // Assuming benchmark is US.
                                code: bench_code.to_string(),
                                security_type: moo::SecurityType::Unknown,
                            };

                            // 1. ETF Market State (Existing Correct Change% Pattern)
                            if let Some(etf_quote) = app.etf_market.quotes.get(&core_sec) {
                                bench_change = etf_quote.change_rate.clone().map(|raw| {
                                    if raw.contains('%') {
                                        raw
                                    } else {
                                        crate::tui::model::format_percent(&raw)
                                    }
                                });
                            }

                            // 2. Core Quotes (Existing Correct Change% Pattern)
                            if bench_change.is_none() {
                                if let Some(core_quote) = app.core_quote(&core_sec) {
                                    if let Some(pct) = &core_quote.change_percent {
                                        bench_change = Some(crate::tui::model::format_percent(pct));
                                    }
                                }
                            }

                            // 3. visible rows
                            if bench_change.is_none() {
                                for r in app.visible_rows() {
                                    if r.security.code == bench_code {
                                        bench_change = Some(r.change_rate.clone());
                                        break;
                                    }
                                }
                            }

                            // 4. loaded model
                            if bench_change.is_none() {
                                if let Some(model) = app.current_model() {
                                    if let Some(r) =
                                        model.rows.iter().find(|x| x.security.code == bench_code)
                                    {
                                        bench_change = Some(r.change_rate.clone());
                                    }
                                }
                            }

                            // 5. model details
                            if bench_change.is_none() {
                                if let Some(model) = app.current_model() {
                                    if let Some(detail) =
                                        model.details.iter().find(|x| x.security.code == bench_code)
                                    {
                                        bench_change = Some(detail.change_rate.clone());
                                    }
                                }
                            }

                            // Extract the RS canonical value
                            if let Some(rs_sym_ref) = moo_domain::Symbol::parse_qualified(
                                moo::api::helpers::format_symbol(sec_ref).as_str(),
                            )
                            .ok()
                            {
                                if let Some(panel_model) = crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(app, &rs_sym_ref) {
                                    if let Some(rs_data) = crate::tui::presentation::timeline::rs_chart_title_data(&panel_model.series) {
                                        rs_value = Some(rs_data.latest_value);
                                    }
                                }
                            }
                            let neutral = theme.text_style(crate::tui::theme::TextRole::Secondary);
                            let primary = theme.text_style(crate::tui::theme::TextRole::Primary);

                            spans.push(Span::styled(" [", neutral));
                            spans.push(Span::styled(bench_code.to_string(), primary));

                            if let Some(bc) = bench_change {
                                spans.push(Span::raw(" "));
                                let bc_style =
                                    crate::tui::presentation::market_text::change_style(theme, &bc);
                                spans.push(Span::styled(bc, bc_style));
                                spans.push(Span::styled(" | RS ", neutral));
                                let formatted_rv =
                                    crate::tui::presentation::timeline::format_rs_value(
                                        rs_value.unwrap_or(0.0),
                                    );
                                let rv_style = theme.change_style(rs_value);
                                spans.push(Span::styled(formatted_rv, rv_style));
                            } else {
                                spans.push(Span::styled(" [N/A] | RS ", neutral));
                                let formatted_rv =
                                    crate::tui::presentation::timeline::format_rs_value(
                                        rs_value.unwrap_or(0.0),
                                    );
                                let rv_style = theme.change_style(rs_value);
                                spans.push(Span::styled(formatted_rv, rv_style));
                            }

                            spans.push(Span::styled("]", neutral));
                        }
                    }
                }
            }
        }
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
        tracing::warn!(
            target = "kitty_pixel",
            renderer = "candle_pixel",
            row,
            "CANDLE_PIXEL_RENDER_UNAVAILABLE"
        );
        let message = Paragraph::new(Line::from(Span::styled(
            "Candle unavailable",
            theme.status_style(crate::tui::theme::StatusRole::Warning),
        )));
        frame.render_widget(message, rect);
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

    // GOV-017 — resolve effective render generation (completed + live output)
    // BEFORE any expensive panel-series construction. Cheap HashMap lookups.
    let generation = app.rs_runtime.render_generation(&rs_sym);
    let viewport = (pixel_rect.width, pixel_rect.height);

    // Cache-first flow: probe the cache before any expensive work.
    let cached_entry = app
        .rs_render_cache
        .borrow()
        .get(
            security,
            generation.map(|g| g.0).unwrap_or(0),
            generation.map(|g| g.1).unwrap_or(0),
            viewport,
        )
        .map(|entry| (entry.model.clone(), entry.title_line.clone()));

    if let Some((model, title_line)) = cached_entry {
        // HIT: reuse cached model + title.
        if header_rows > 0 {
            if let Some(title) = title_line {
                frame.render_widget(
                    Paragraph::new(title),
                    Rect {
                        x: rect.x,
                        y: rect.y,
                        width: rect.width,
                        height: RS_HEADER_ROWS,
                    },
                );
            }
        }
        render_rs_pixel_or_unavailable(frame, app, theme, pixel_rect, row, security, &model);
        return;
    }

    // MISS: build panel model from canonical inputs.
    let Some(panel_model) = build_rs_intraday_panel_model(app, &rs_sym) else {
        app.rs_render_cache.borrow_mut().clear_symbol(security);
        if app.rs_kitty_pixel_renderer.borrow().is_none() {
            render_rs_unavailable(frame, theme, rect);
        } else {
            render_empty_slot(frame, theme, rect);
        }
        return;
    };

    // RSTTL-001 — draw the RS title line derived from the same canonical series.
    // Wait, the user asked to remove the inner chart text title line entirely since it is redundant.
    // It's removed from rs_adapter, so we don't render it here anymore.
    // (We also changed RS_HEADER_ROWS to 0 so header_rows will be 0)

    let model = rs_intraday_render_model(
        &panel_model.series,
        ViewportSize {
            width: pixel_rect.width,
            height: pixel_rect.height,
        },
    );

    // Insert into cache for next frame.
    let (completed_rev, live_rev) = generation.unwrap_or((0, 0));
    let title_for_cache = None; // No inner title line anymore
    app.rs_render_cache.borrow_mut().insert(
        security.clone(),
        completed_rev,
        live_rev,
        viewport,
        model.clone(),
        title_for_cache,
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

    render_rs_pixel_or_unavailable(frame, app, theme, pixel_rect, row, security, &model);
}

fn render_rs_pixel_or_unavailable(
    frame: &mut Frame<'_>,
    app: &App,
    theme: &TuiTheme,
    area: Rect,
    row: usize,
    security: &moo::Security,
    model: &TimelineRenderModel,
) {
    if app.rs_kitty_pixel_renderer.borrow().is_none() {
        render_rs_unavailable(frame, theme, area);
        return;
    }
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
            area,
            row,
            model,
            &format_symbol(security),
            "rs",
            theme,
        );
    } else {
        tracing::warn!(
            target = "kitty_pixel",
            renderer = "kitty_pixel",
            row,
            symbol = %format_symbol(security),
            "RS_PIXEL_RENDER_UNAVAILABLE"
        );
        let message = Paragraph::new(Line::from(Span::styled(
            "RS unavailable",
            theme.status_style(crate::tui::theme::StatusRole::Warning),
        )));
        frame.render_widget(message, area);
    }
}

fn render_rs_unavailable(frame: &mut Frame<'_>, theme: &TuiTheme, area: Rect) {
    let message = Paragraph::new(Line::from(Span::styled(
        "RS unavailable",
        theme.status_style(crate::tui::theme::StatusRole::Warning),
    )));
    frame.render_widget(message, area);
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
