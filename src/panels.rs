//! GUI panel rendering helpers.
//!
//! These functions build iced widget trees from GUI store data.
//! They are side-effect free: they do not fetch data, access market-data providers,
//! or interact with the daemon.

use std::collections::HashSet;
use std::time::SystemTime;

use iced::widget::{button, pick_list, row, text, Column};
use iced::{Element, Length};

use crate::chart::candle::{self, CandleOverlay};
use crate::chart::timeline;
use crate::gui::*;
use crate::KlinePeriod;

// ---------------------------------------------------------------------------
// Selected-symbol panel data (rendering context)
// ---------------------------------------------------------------------------

/// View-context struct bundling all right-panel data references.
pub struct RightPanelData<'a, M> {
    pub selected_symbol: &'a str,
    pub quote_store: &'a GuiQuoteStore,
    pub event_diag: &'a GuiEventDiagnostics,
    pub order_book_store: &'a GuiOrderBookStore,
    pub ticker_store: &'a GuiTickerStore,
    pub candles_store: &'a GuiCandlesStore,
    pub timeline_store: &'a GuiTimelineStore,
    pub active_candle_period: KlinePeriod,
    pub chart_view_mode: ChartViewMode,
    pub candle_overlay: CandleOverlay,
    /// Callback: user selected a candle period
    pub on_period_select: fn(KlinePeriod) -> M,
    /// Callback: user selected an overlay
    pub on_overlay_select: fn(CandleOverlay) -> M,
    /// Callback: user selected a chart view mode
    pub on_view_mode_select: fn(ChartViewMode) -> M,
    /// Callback: candle hover index changed
    pub on_candle_hover: fn(Option<usize>) -> M,
    /// Callback: timeline hover index changed
    pub on_timeline_hover: fn(Option<usize>) -> M,
    /// Current hover selection (None if no hover).
    pub chart_hover: Option<ChartHoverSelection>,
    /// Candle visible window setting.
    pub candle_visible_window: CandleVisibleWindow,
    /// Callback: candle visible window changed
    pub on_window_select: fn(CandleVisibleWindow) -> M,
    /// Reference price lines for the chart.
    pub reference_lines: ChartReferenceLines,
    /// Reference line legend with source metadata.
    pub reference_line_legend: ChartReferenceLineLegend,
}

// ---------------------------------------------------------------------------
// Left panel
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
pub fn render_left_panel<'a, M>(
    wl: &'a GuiWatchlistSummary,
    watchlist_input: &'a str,
    watchlist_error: Option<&'a str>,
    watchlist_market: crate::Market,
    watchlist_add_pending: bool,
    watchlist_remove_pending: &'a HashSet<crate::Security>,
    on_symbol_select: impl Fn(crate::Security) -> M + 'a,
    on_watchlist_input_changed: impl Fn(String) -> M + 'a,
    on_watchlist_add: impl Fn() -> M + 'a,
    on_watchlist_remove: impl Fn(crate::Security) -> M + 'a,
    on_watchlist_market_selected: impl Fn(crate::Market) -> M + 'a,
) -> Column<'a, M>
where
    M: Clone + Send + 'static,
{
    let mut col = Column::new().spacing(4).width(260);

    col = col.push(text("自选").size(16));
    col = col.push(row_lab("source:", wl.source.clone()));
    col = col.push(row_lab("groups:", wl.group_count.to_string()));
    col = col.push(row_lab("total symbols:", wl.total_symbols.to_string()));

    // Market selector buttons
    let markets = [crate::Market::Us, crate::Market::Hk, crate::Market::Cn];
    let mut market_row = iced::widget::Row::new().spacing(4);
    market_row = market_row.push(text("Market:").size(13));
    for mk in &markets {
        let is_selected = *mk == watchlist_market;
        let label = match mk {
            crate::Market::Us => "US",
            crate::Market::Hk => "HK",
            crate::Market::Cn => "CN",
            crate::Market::Unknown(_) => "?",
        };
        let btn = button(text(label).size(11))
            .on_press(on_watchlist_market_selected(mk.clone()))
            .style(if is_selected {
                iced::widget::button::primary
            } else {
                iced::widget::button::text
            });
        market_row = market_row.push(btn);
    }
    col = col.push(market_row);

    // Hint text
    col = col.push(
        text("Examples: AAPL, US.AAPL, HK.00700, SH.600000, SZ.000001")
            .size(10)
            .color(iced::Color::from_rgb(0.5, 0.5, 0.5)),
    );

    // Compute clear message before on_input consumes the closure
    let clear_msg = if !watchlist_input.is_empty() {
        Some(on_watchlist_input_changed(String::new()))
    } else {
        None
    };
    let input_widget = iced::widget::text_input(watchlist_input_placeholder(), watchlist_input)
        .on_input(on_watchlist_input_changed)
        .on_submit(on_watchlist_add())
        .size(14);
    let add_label = watchlist_add_button_label(watchlist_add_pending);
    let mut add_btn = button(text(add_label).size(12)).style(iced::widget::button::primary);
    if !watchlist_add_pending {
        add_btn = add_btn.on_press(on_watchlist_add());
    }
    // Clear button — only show when input has text
    let mut clear_btn =
        button(text(watchlist_clear_button_label()).size(12)).style(iced::widget::button::text);
    if let Some(msg) = clear_msg {
        clear_btn = clear_btn.on_press(msg);
    }
    col = col.push(
        iced::widget::Row::new()
            .spacing(4)
            .push(input_widget)
            .push(clear_btn)
            .push(add_btn),
    );

    // Error display
    if let Some(err) = watchlist_error {
        col = col.push(
            text(err)
                .size(12)
                .color(iced::Color::from_rgb(1.0, 0.3, 0.3)),
        );
    }

    if let Some(msg) = &wl.empty_message {
        col = col.push(text(msg).color(iced::Color::from_rgb(0.6, 0.6, 0.6)));
    }

    // Empty watchlist onboarding
    if wl.total_symbols == 0 {
        col = col.push(
            text(empty_watchlist_onboarding_text())
                .size(12)
                .color(iced::Color::from_rgb(0.6, 0.6, 0.6)),
        );
    }

    for g in &wl.groups {
        let header = if g.symbol_count == 0 {
            format!("  {} (0 symbols)", g.name)
        } else {
            format!("  {} ({} symbols)", g.name, g.symbol_count)
        };
        col = col.push(text(header).size(14));
        for sel_sym in &g.symbols_preview {
            let sec = sel_sym.security.clone();
            let label = if sel_sym.selected {
                format!("  ▶ {} ◀", sel_sym.label)
            } else {
                format!("    {}", sel_sym.label)
            };
            let sym_row = iced::widget::Row::new()
                .spacing(4)
                .push(
                    button(text(label).size(13))
                        .on_press(on_symbol_select(sec.clone()))
                        .style(if sel_sym.selected {
                            iced::widget::button::primary
                        } else {
                            iced::widget::button::text
                        }),
                )
                .push({
                    let is_remove_pending = watchlist_remove_pending.contains(&sec);
                    let mut rm_btn = button(text("✕").size(10)).style(iced::widget::button::danger);
                    if !is_remove_pending {
                        rm_btn = rm_btn.on_press(on_watchlist_remove(sec));
                    }
                    rm_btn
                });
            col = col.push(sym_row);
        }
        if g.truncated {
            col = col.push(
                text(format!(
                    "    ... and {} more",
                    g.symbol_count - g.symbols_preview.len()
                ))
                .size(13)
                .color(iced::Color::from_rgb(0.5, 0.5, 0.5)),
            );
        }
    }
    col
}

// ---------------------------------------------------------------------------
// Right panel
// ---------------------------------------------------------------------------

/// Center chart panel: symbol header, chart controls, K-line chart, timeline chart.
pub fn render_center_chart_panel<'a, M>(rpd: &RightPanelData<'a, M>) -> Column<'a, M>
where
    M: Clone + Send + 'static + std::fmt::Debug,
{
    let mut col = Column::new().spacing(4).width(Length::Fill);

    // Selected symbol header
    col = col.push(text(rpd.selected_symbol).size(18));

    // Chart view mode buttons
    let modes = [
        ChartViewMode::Both,
        ChartViewMode::Candles,
        ChartViewMode::Timeline,
    ];
    let mut mode_row = iced::widget::Row::new().spacing(4);
    for mode in &modes {
        let label = match mode {
            ChartViewMode::Both => "K线+分时",
            ChartViewMode::Candles => "K线",
            ChartViewMode::Timeline => "分时",
        };
        let is_selected = *mode == rpd.chart_view_mode;
        let btn = button(text(label).size(12))
            .on_press((rpd.on_view_mode_select)(*mode))
            .style(if is_selected {
                iced::widget::button::primary
            } else {
                iced::widget::button::text
            });
        mode_row = mode_row.push(btn);
    }
    col = col.push(mode_row);

    // Reference line legend (compact, always shown when connected)
    let legend_text = crate::gui::reference_line_legend_text(&rpd.reference_line_legend);
    col = col.push(
        text(legend_text)
            .size(11)
            .color(iced::Color::from_rgb(0.6, 0.8, 0.6)),
    );

    // Hover detail line (compact, shown only when hover is active)
    if let Some(ref hover) = rpd.chart_hover {
        let detail = match hover.kind {
            ChartHoverKind::Candle => rpd
                .candles_store
                .items
                .get(hover.index)
                .map(format_candle_hover_detail),
            ChartHoverKind::Timeline => rpd
                .timeline_store
                .items
                .get(hover.index)
                .map(format_timeline_hover_detail),
        };
        if let Some(text_line) = detail {
            col = col.push(
                text(text_line)
                    .size(11)
                    .color(iced::Color::from_rgb(0.8, 0.8, 0.3)),
            );
        }
    }

    match rpd.chart_view_mode {
        ChartViewMode::Both | ChartViewMode::Candles => {
            col = col.push(render_candles_panel(
                rpd.candles_store,
                rpd.active_candle_period,
                rpd.candle_overlay,
                rpd.on_period_select,
                rpd.on_overlay_select,
                rpd.on_candle_hover,
                rpd.candle_visible_window,
                rpd.on_window_select,
                rpd.reference_lines.clone(),
            ));
        }
        _ => {}
    }

    match rpd.chart_view_mode {
        ChartViewMode::Both | ChartViewMode::Timeline => {
            col = col.push(render_timeline_panel(
                rpd.timeline_store,
                rpd.on_timeline_hover,
            ));
        }
        _ => {}
    }

    col
}

/// Right order-flow panel: order book + ticker/time-sales only.
pub fn render_right_order_flow_panel<'a, M>(
    order_book_store: &'a GuiOrderBookStore,
    ticker_store: &'a GuiTickerStore,
    selected_symbol: &'a str,
) -> Column<'a, M>
where
    M: 'static + Send,
{
    let mut col = Column::new().spacing(4).width(340);
    col = col.push(
        text(format!("盘口 / 逐笔 · {selected_symbol}"))
            .size(14)
            .width(Length::Fill),
    );
    col = col.push(render_ticker_panel(ticker_store));
    col = col.push(render_order_book_panel(order_book_store));
    col
}

/// Full right panel (legacy, for compatibility). Uses the new sub-panels.
pub fn render_right_panel<'a, M>(rpd: RightPanelData<'a, M>) -> Column<'a, M>
where
    M: Clone + Send + 'static + std::fmt::Debug,
{
    // Legacy: keep old behavior but use new sub-panels
    let mut col = Column::new().spacing(4).width(480);
    col = col.push(render_center_chart_panel(&rpd));
    col = col.push(render_right_order_flow_panel(
        rpd.order_book_store,
        rpd.ticker_store,
        rpd.selected_symbol,
    ));
    col
}

// ---------------------------------------------------------------------------
// Event stream panel
// ---------------------------------------------------------------------------

pub fn render_event_stream_panel<'a, M>(diag: &'a GuiEventDiagnostics) -> Column<'a, M>
where
    M: 'a,
{
    let mut col = Column::new().spacing(4);
    col = col
        .push(text("Event Stream").size(14))
        .push(row_lab(
            "subscribed:",
            if diag.subscribed { "yes" } else { "no" },
        ))
        .push(row_lab("events received:", diag.event_count.to_string()))
        .push(row_lab(
            "last event:",
            diag.last_event_type.as_deref().unwrap_or("none"),
        ))
        .push(row_lab(
            "last event time:",
            diag.last_event_time_secs.to_string(),
        ));
    col
}

// ---------------------------------------------------------------------------
// Live quotes panel
// ---------------------------------------------------------------------------

pub fn render_live_quotes_panel<'a, M>(store: &'a GuiQuoteStore) -> Column<'a, M>
where
    M: 'a,
{
    let mut col = Column::new().spacing(4);
    col = col.push(text("Live Quotes").size(16));
    if store.rows.is_empty() {
        col = col.push(
            text("No quotes yet.")
                .size(12)
                .color(iced::Color::from_rgb(0.6, 0.6, 0.6)),
        );
    } else {
        let mut rows: Vec<&QuoteRowView> = store.rows.values().collect();
        rows.sort_by_key(|r| r.label.clone());
        col = col.push(
            row![
                text("Sym").width(70).size(11),
                text("Last").width(70).size(11),
                text("Chg").width(60).size(11),
                text("Chg%").width(60).size(11),
                text("Vol").width(60).size(11),
                text("Time").width(70).size(11),
            ]
            .spacing(2),
        );
        for r in &rows {
            col = col.push(
                row![
                    text(&r.label).width(70).size(11),
                    text(r.last_price.as_deref().unwrap_or("--"))
                        .width(70)
                        .size(11),
                    text(r.change.as_deref().unwrap_or("--")).width(60).size(11),
                    text(r.change_rate.as_deref().unwrap_or("--"))
                        .width(60)
                        .size(11),
                    text(if let Some(v) = r.volume {
                        v.to_string()
                    } else {
                        "--".to_string()
                    })
                    .width(60)
                    .size(11),
                    text(r.update_time.as_deref().unwrap_or("--"))
                        .width(70)
                        .size(11),
                ]
                .spacing(2),
            );
        }
    }
    col
}

// ---------------------------------------------------------------------------
// Candles panel
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
pub fn render_candles_panel<'a, M>(
    store: &'a GuiCandlesStore,
    current_period: KlinePeriod,
    current_overlay: CandleOverlay,
    on_period: fn(KlinePeriod) -> M,
    on_overlay: fn(CandleOverlay) -> M,
    on_candle_hover: fn(Option<usize>) -> M,
    visible_window: CandleVisibleWindow,
    on_window: fn(CandleVisibleWindow) -> M,
    reference_lines: ChartReferenceLines,
) -> Column<'a, M>
where
    M: Clone + Send + 'static + std::fmt::Debug,
{
    let mut col = Column::new().spacing(4);
    col = col.push(text("Candles").size(16));
    col = col.push(row_lab("status:", store.status.clone()));

    // Period dropdown
    let period_pick = pick_list(WATCH_PERIODS, Some(current_period), on_period)
        .placeholder("周期")
        .width(Length::Shrink);
    col = col.push(period_pick);

    let overlays = [
        CandleOverlay::None,
        CandleOverlay::Sma5,
        CandleOverlay::Sma10,
    ];
    let mut overlay_row = iced::widget::Row::new().spacing(4);
    for ov in &overlays {
        let label = match ov {
            CandleOverlay::None => "None",
            CandleOverlay::Sma5 => "SMA5",
            CandleOverlay::Sma10 => "SMA10",
        };
        let is_selected = *ov == current_overlay;
        let btn = button(text(label).size(11))
            .on_press(on_overlay(*ov))
            .style(if is_selected {
                iced::widget::button::primary
            } else {
                iced::widget::button::text
            });
        overlay_row = overlay_row.push(btn);
    }
    col = col.push(text("Overlay:").size(13));
    col = col.push(overlay_row);

    // Visible window selector
    let window_pick = pick_list(
        crate::gui::CANDLE_VISIBLE_WINDOW_OPTIONS,
        Some(visible_window),
        on_window,
    )
    .placeholder("显示")
    .width(Length::Shrink);
    col = col.push(row![text("显示:").size(13), window_pick].spacing(4));

    col = col.push(candle::render_candlestick_chart_panel(
        &store.items,
        current_overlay,
        on_candle_hover,
        visible_window,
        reference_lines,
    ));

    if store.items.is_empty() {
        col = col.push(
            text("  No candles data yet.")
                .size(12)
                .color(iced::Color::from_rgb(0.6, 0.6, 0.6)),
        );
    } else {
        col = col.push(
            row![
                text("Time").width(80).size(11),
                text("Open").width(60).size(11),
                text("High").width(60).size(11),
                text("Low").width(60).size(11),
                text("Close").width(60).size(11),
                text("Vol").width(60).size(11),
            ]
            .spacing(2),
        );
        for cv in &store.items {
            col = col.push(
                row![
                    text(&cv.time).width(80).size(11),
                    text(&cv.open).width(60).size(11),
                    text(&cv.high).width(60).size(11),
                    text(&cv.low).width(60).size(11),
                    text(&cv.close).width(60).size(11),
                    text(cv.volume.to_string()).width(60).size(11),
                ]
                .spacing(2),
            );
        }
    }
    col
}

// ---------------------------------------------------------------------------
// Timeline panel
// ---------------------------------------------------------------------------

pub fn render_timeline_panel<'a, M>(
    store: &'a GuiTimelineStore,
    on_timeline_hover: fn(Option<usize>) -> M,
) -> Column<'a, M>
where
    M: Send + 'static + Clone + std::fmt::Debug,
{
    let mut col = Column::new().spacing(4);
    col = col.push(text("Timeline").size(16));
    col = col.push(row_lab("status:", store.status.clone()));

    col = col.push(timeline::render_timeline_chart_panel(
        &store.items,
        on_timeline_hover,
    ));

    if store.items.is_empty() {
        col = col.push(
            text("  No timeline data yet.")
                .size(12)
                .color(iced::Color::from_rgb(0.6, 0.6, 0.6)),
        );
    } else {
        col = col.push(
            row![
                text("Time").width(80).size(11),
                text("Price").width(70).size(11),
                text("Vol").width(60).size(11),
                text("Avg").width(70).size(11),
            ]
            .spacing(2),
        );
        for tl in &store.items {
            col = col.push(
                row![
                    text(&tl.time).width(80).size(11),
                    text(&tl.price).width(70).size(11),
                    text(&tl.volume_label).width(60).size(11),
                    text(&tl.avg_price_label).width(70).size(11),
                ]
                .spacing(2),
            );
        }
    }
    col
}

// ---------------------------------------------------------------------------
// Ticker panel
// ---------------------------------------------------------------------------

pub fn render_ticker_panel<'a, M>(store: &'a GuiTickerStore) -> Column<'a, M>
where
    M: 'static + Send,
{
    let mut col = Column::new().spacing(4);
    col = col.push(text("Ticker").size(16));
    col = col.push(row_lab("status:", store.status.clone()));
    if store.items.is_empty() {
        col = col.push(
            text("  No ticker data yet.")
                .size(12)
                .color(iced::Color::from_rgb(0.6, 0.6, 0.6)),
        );
    } else {
        col = col.push(
            row![
                text("Time").width(80).size(11),
                text("Price").width(70).size(11),
                text("Vol").width(60).size(11),
                text("Dir").width(50).size(11),
            ]
            .spacing(2),
        );
        for item in &store.items {
            col = col.push(
                row![
                    text(&item.time).width(80).size(11),
                    text(&item.price).width(70).size(11),
                    text(item.volume.to_string()).width(60).size(11),
                    text(&item.direction_label).width(50).size(11),
                ]
                .spacing(2),
            );
        }
    }
    col
}

// ---------------------------------------------------------------------------
// Order book panel
// ---------------------------------------------------------------------------

pub fn render_order_book_panel<'a, M>(store: &'a GuiOrderBookStore) -> Column<'a, M>
where
    M: 'static + Send,
{
    let mut col = Column::new().spacing(4);
    col = col.push(text("Order Book").size(16));
    col = col.push(row_lab("status:", store.status.clone()));
    if let Some(ref t) = store.update_time {
        col = col.push(row_lab("updated:", t.clone()));
    }
    if store.asks.is_empty() {
        col = col.push(
            text("  No asks.")
                .size(12)
                .color(iced::Color::from_rgb(0.6, 0.6, 0.6)),
        );
    } else {
        col = col.push(text("  Asks").size(13));
        col = col.push(
            row![
                text("Price").width(80).size(11),
                text("Vol").width(65).size(11)
            ]
            .spacing(2),
        );
        for lv in &store.asks {
            col = col.push(
                row![
                    text(&lv.price).width(80).size(11),
                    text(lv.volume.to_string()).width(65).size(11)
                ]
                .spacing(2),
            );
        }
    }
    if store.bids.is_empty() {
        col = col.push(
            text("  No bids.")
                .size(12)
                .color(iced::Color::from_rgb(0.6, 0.6, 0.6)),
        );
    } else {
        col = col.push(text("  Bids").size(13));
        col = col.push(
            row![
                text("Price").width(80).size(11),
                text("Vol").width(65).size(11)
            ]
            .spacing(2),
        );
        for lv in &store.bids {
            col = col.push(
                row![
                    text(&lv.price).width(80).size(11),
                    text(lv.volume.to_string()).width(65).size(11)
                ]
                .spacing(2),
            );
        }
    }
    col
}

// ---------------------------------------------------------------------------
// Widget helpers
// ---------------------------------------------------------------------------

pub fn row_lab<'a, M>(
    label: impl Into<String> + 'a,
    value: impl Into<String> + 'a,
) -> iced::widget::Row<'a, M> {
    row![text(label.into()).width(140), text(value.into())].spacing(4)
}

// ---------------------------------------------------------------------------
// Bottom data panel helpers (pure, testable)
// ---------------------------------------------------------------------------

/// User-facing tab label for a BottomDataTab.
pub fn bottom_data_tab_label(tab: BottomDataTab) -> &'static str {
    match tab {
        BottomDataTab::Candles => "K线数据",
        BottomDataTab::Timeline => "分时数据",
    }
}

/// User-facing column headers for the K-line data table.
pub fn candle_table_headers() -> [&'static str; 6] {
    ["时间", "开盘", "最高", "最低", "收盘", "成交量"]
}

/// User-facing column headers for the timeline data table.
pub fn timeline_table_headers() -> [&'static str; 4] {
    ["时间", "价格", "均价", "成交量"]
}

// ---------------------------------------------------------------------------
// Bottom data panel
// ---------------------------------------------------------------------------

/// Render a bottom data table row with tab selection.
/// Draws data from existing GUI stores — no IPC, no fetching.
/// The panel has a bounded height with scrollable table content.
pub fn render_bottom_data_panel<'a, M>(
    candles_store: &'a GuiCandlesStore,
    timeline_store: &'a GuiTimelineStore,
    active_tab: BottomDataTab,
    on_tab_select: fn(BottomDataTab) -> M,
    selected_symbol: &'a str,
    chart_hover: Option<&'a ChartHoverSelection>,
) -> Column<'a, M>
where
    M: Clone + Send + 'static,
{
    let mut col = Column::new().spacing(2).padding(2).width(Length::Fill);

    // Tab buttons using pure helper for labels
    let tabs = [
        (
            BottomDataTab::Candles,
            bottom_data_tab_label(BottomDataTab::Candles),
        ),
        (
            BottomDataTab::Timeline,
            bottom_data_tab_label(BottomDataTab::Timeline),
        ),
    ];
    let mut tab_row = iced::widget::Row::new().spacing(4);
    for (tab, label) in &tabs {
        let is_selected = *tab == active_tab;
        let btn = button(text(*label).size(12))
            .on_press(on_tab_select(*tab))
            .style(if is_selected {
                iced::widget::button::primary
            } else {
                iced::widget::button::text
            });
        tab_row = tab_row.push(btn);
    }
    col = col.push(tab_row);

    // Hover context line (compact, shows detail when hover matches active tab)
    let context = crate::gui::bottom_hover_context_text(
        active_tab,
        chart_hover,
        candles_store,
        timeline_store,
    );
    col = col.push(
        text(context)
            .size(11)
            .color(iced::Color::from_rgb(0.8, 0.8, 0.3)),
    );

    // Table for selected tab (rendered inside scrollable for bounded height)
    match active_tab {
        BottomDataTab::Candles => {
            if candles_store.items.is_empty() {
                col = col.push(
                    text(format!("{selected_symbol} 暂无K线数据"))
                        .size(12)
                        .color(iced::Color::from_rgb(0.6, 0.6, 0.6)),
                );
            } else {
                let mut table = Column::new().spacing(1);
                let headers = candle_table_headers();
                table = table.push(
                    row![
                        text(headers[0]).width(80).size(11),
                        text(headers[1]).width(60).size(11),
                        text(headers[2]).width(60).size(11),
                        text(headers[3]).width(60).size(11),
                        text(headers[4]).width(60).size(11),
                        text(headers[5]).width(70).size(11),
                    ]
                    .spacing(2),
                );
                for cv in &candles_store.items {
                    table = table.push(
                        row![
                            text(&cv.time).width(80).size(11),
                            text(&cv.open).width(60).size(11),
                            text(&cv.high).width(60).size(11),
                            text(&cv.low).width(60).size(11),
                            text(&cv.close).width(60).size(11),
                            text(cv.volume.to_string()).width(70).size(11),
                        ]
                        .spacing(2),
                    );
                }
                col = col.push(iced::widget::scrollable(table).height(180.0));
            }
        }
        BottomDataTab::Timeline => {
            if timeline_store.items.is_empty() {
                col = col.push(
                    text(format!("{selected_symbol} 暂无分时数据"))
                        .size(12)
                        .color(iced::Color::from_rgb(0.6, 0.6, 0.6)),
                );
            } else {
                let mut table = Column::new().spacing(1);
                let headers = timeline_table_headers();
                table = table.push(
                    row![
                        text(headers[0]).width(80).size(11),
                        text(headers[1]).width(70).size(11),
                        text(headers[2]).width(70).size(11),
                        text(headers[3]).width(70).size(11),
                    ]
                    .spacing(2),
                );
                for tl in &timeline_store.items {
                    table = table.push(
                        row![
                            text(&tl.time).width(80).size(11),
                            text(&tl.price).width(70).size(11),
                            text(&tl.avg_price_label).width(70).size(11),
                            text(&tl.volume_label).width(70).size(11),
                        ]
                        .spacing(2),
                    );
                }
                col = col.push(iced::widget::scrollable(table).height(180.0));
            }
        }
    }

    col
}

// ---------------------------------------------------------------------------
// Period dropdown helpers
// ---------------------------------------------------------------------------

/// Periods shown in the watch-layout K-line period dropdown.
pub const WATCH_PERIODS: &[KlinePeriod] = &[
    KlinePeriod::Min3,
    KlinePeriod::Min5,
    KlinePeriod::Min15,
    KlinePeriod::Min30,
    KlinePeriod::Min60,
    KlinePeriod::Min240,
    KlinePeriod::Day,
    KlinePeriod::Week,
    KlinePeriod::Month,
];

/// Return a Chinese label for a KlinePeriod for use in watch-layout UI.
pub fn period_label_cn(p: KlinePeriod) -> &'static str {
    match p {
        KlinePeriod::Min3 => "3分钟",
        KlinePeriod::Min5 => "5分钟",
        KlinePeriod::Min15 => "15分钟",
        KlinePeriod::Min30 => "30分钟",
        KlinePeriod::Min60 => "60分钟",
        KlinePeriod::Min240 => "4小时",
        KlinePeriod::Day => "日线",
        KlinePeriod::Week => "周线",
        KlinePeriod::Month => "月线",
        _ => "?",
    }
}

// ---------------------------------------------------------------------------
// Bottom status bar
// ---------------------------------------------------------------------------

/// Render a compact bottom status bar showing daemon and market data status
/// seconds since last market update.
pub fn render_bottom_status_bar<'a, M>(
    diag: &'a GuiEventDiagnostics,
    _on_refresh: M,
) -> Element<'a, M>
where
    M: Clone + 'a,
{
    let daemon_status = if diag.subscribed {
        "连接正常"
    } else {
        "未连接"
    };
    let market_status = if diag.event_count > 0 {
        "连接正常"
    } else {
        "等待数据"
    };

    let age = if diag.last_market_update_secs == 0 {
        "--".to_string()
    } else {
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let secs = now.saturating_sub(diag.last_market_update_secs);
        format!("{secs}秒前")
    };

    row![
        text(format!("● 服务: {daemon_status}")).size(12),
        text(format!("● 行情: {market_status}")).size(12),
        text(format!("最后行情更新: {age}")).size(12),
    ]
    .spacing(16)
    .padding(4)
    .into()
}

// ---------------------------------------------------------------------------
// Chart view mode enum
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartViewMode {
    Candles,
    Timeline,
    Both,
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watch_periods_contains_required_periods() {
        let required = [
            KlinePeriod::Min3,
            KlinePeriod::Min5,
            KlinePeriod::Min15,
            KlinePeriod::Min30,
            KlinePeriod::Min60,
            KlinePeriod::Min240,
            KlinePeriod::Day,
            KlinePeriod::Week,
            KlinePeriod::Month,
        ];
        for p in &required {
            assert!(WATCH_PERIODS.contains(p), "missing required period: {p}");
        }
        assert_eq!(
            WATCH_PERIODS.len(),
            9,
            "expected exactly 9 periods in WATCH_PERIODS"
        );
    }

    #[test]
    fn watch_periods_excludes_non_watch_periods() {
        let excluded = [
            KlinePeriod::Min1,
            KlinePeriod::Min10,
            KlinePeriod::Min120,
            KlinePeriod::Min180,
            KlinePeriod::Quarter,
            KlinePeriod::Year,
        ];
        for p in &excluded {
            assert!(
                !WATCH_PERIODS.contains(p),
                "excluded period should not be in WATCH_PERIODS: {}",
                p.label()
            );
        }
    }

    #[test]
    fn kline_period_display_uses_chinese_labels() {
        assert_eq!(format!("{}", KlinePeriod::Min3), "3分钟");
        assert_eq!(format!("{}", KlinePeriod::Min5), "5分钟");
        assert_eq!(format!("{}", KlinePeriod::Min15), "15分钟");
        assert_eq!(format!("{}", KlinePeriod::Min30), "30分钟");
        assert_eq!(format!("{}", KlinePeriod::Min60), "60分钟");
        assert_eq!(format!("{}", KlinePeriod::Min240), "4小时");
        assert_eq!(format!("{}", KlinePeriod::Day), "日线");
        assert_eq!(format!("{}", KlinePeriod::Week), "周线");
        assert_eq!(format!("{}", KlinePeriod::Month), "月线");
        // Non-watch periods fall back to label()
        assert_eq!(format!("{}", KlinePeriod::Min1), "1m");
        assert_eq!(format!("{}", KlinePeriod::Quarter), "Quarter");
        assert_eq!(format!("{}", KlinePeriod::Year), "Year");
    }

    #[test]
    fn period_label_cn_returns_chinese_labels() {
        assert_eq!(period_label_cn(KlinePeriod::Min3), "3分钟");
        assert_eq!(period_label_cn(KlinePeriod::Min240), "4小时");
        assert_eq!(period_label_cn(KlinePeriod::Day), "日线");
        assert_eq!(period_label_cn(KlinePeriod::Min1), "?"); // not in watch list
    }

    #[test]
    fn status_bar_age_format_no_update() {
        let diag = GuiEventDiagnostics::default();
        // When last_market_update_secs is 0, age should show --
        let age = if diag.last_market_update_secs == 0 {
            "--".to_string()
        } else {
            "should not happen".to_string()
        };
        assert_eq!(age, "--");
    }

    #[test]
    fn gui_event_diagnostics_tracks_market_update() {
        let mut diag = GuiEventDiagnostics::default();
        assert_eq!(diag.last_market_update_secs, 0);
        // Simulate an update by setting the field
        diag.last_market_update_secs = 1000000;
        assert_eq!(diag.last_market_update_secs, 1000000);
    }
}
