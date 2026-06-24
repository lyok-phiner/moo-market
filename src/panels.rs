//! GUI panel rendering helpers.
//!
//! These functions build iced widget trees from GUI store data.
//! They are side-effect free: they do not fetch data, access OpenD,
//! or interact with the daemon.

use std::collections::HashSet;

use iced::widget::{button, row, text, Column};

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
}

// ---------------------------------------------------------------------------
// Left panel
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
pub fn render_left_panel<'a, M>(
    status: &'a GuiStatusSummary,
    bq_policy: &'a GuiBasicQuotePolicySummary,
    ob_policy: &'a GuiOrderBookPolicySummary,
    tk_policy: &'a GuiTickerPolicySummary,
    kl_policy: &'a GuiKlinePolicySummary,
    tl_policy: &'a GuiTimelinePolicySummary,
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
    let mut col = Column::new().spacing(4).width(320);

    col = col
        .push(text("Daemon Status").size(16))
        .push(row_lab("subscribers:", status.subscriber_count.to_string()))
        .push(row_lab(
            "subscriptions:",
            status.subscription_count.to_string(),
        ))
        .push(row_lab(
            "pending unsub:",
            status.pending_unsubscribe_count.to_string(),
        ));

    col = col
        .push(text("Basic Quote Policy").size(16))
        .push(row_lab(
            "active leases:",
            bq_policy.active_lease_count.to_string(),
        ))
        .push(row_lab(
            "active symbols:",
            bq_policy.active_symbol_count.to_string(),
        ))
        .push(row_lab(
            "subscribed symbols:",
            bq_policy.backend_subscribed_count.to_string(),
        ))
        .push(row_lab(
            "pending delayed unsub:",
            bq_policy.pending_unsubscribe_count.to_string(),
        ))
        .push(row_lab(
            "subscribe failures:",
            bq_policy.subscribe_failed_count.to_string(),
        ))
        .push(row_lab(
            "unsubscribe failures:",
            bq_policy.unsubscribe_failed_count.to_string(),
        ));

    col = col
        .push(text("Order Book Policy").size(16))
        .push(row_lab(
            "active leases:",
            ob_policy.active_lease_count.to_string(),
        ))
        .push(row_lab(
            "active symbols:",
            ob_policy.active_symbol_count.to_string(),
        ))
        .push(row_lab(
            "backend subscribed:",
            ob_policy.backend_subscribed_count.to_string(),
        ))
        .push(row_lab(
            "pending delayed unsub:",
            ob_policy.pending_unsubscribe_count.to_string(),
        ))
        .push(row_lab(
            "subscribe failures:",
            ob_policy.subscribe_failed_count.to_string(),
        ))
        .push(row_lab(
            "unsubscribe failures:",
            ob_policy.unsubscribe_failed_count.to_string(),
        ));

    col = col
        .push(text("Ticker Policy").size(16))
        .push(row_lab(
            "active leases:",
            tk_policy.active_lease_count.to_string(),
        ))
        .push(row_lab(
            "active symbols:",
            tk_policy.active_symbol_count.to_string(),
        ))
        .push(row_lab(
            "backend subscribed:",
            tk_policy.backend_subscribed_count.to_string(),
        ))
        .push(row_lab(
            "pending delayed unsub:",
            tk_policy.pending_unsubscribe_count.to_string(),
        ))
        .push(row_lab(
            "subscribe failures:",
            tk_policy.subscribe_failed_count.to_string(),
        ))
        .push(row_lab(
            "unsubscribe failures:",
            tk_policy.unsubscribe_failed_count.to_string(),
        ));

    col = col
        .push(text("Kline Policy").size(16))
        .push(row_lab(
            "active leases:",
            kl_policy.active_lease_count.to_string(),
        ))
        .push(row_lab(
            "active symbols:",
            kl_policy.active_symbol_count.to_string(),
        ))
        .push(row_lab(
            "active symbol-periods:",
            kl_policy.active_symbol_period_count.to_string(),
        ))
        .push(row_lab(
            "backend subscribed:",
            kl_policy.backend_subscribed_count.to_string(),
        ))
        .push(row_lab(
            "pending delayed unsub:",
            kl_policy.pending_unsubscribe_count.to_string(),
        ))
        .push(row_lab(
            "subscribe failures:",
            kl_policy.subscribe_failed_count.to_string(),
        ))
        .push(row_lab(
            "unsubscribe failures:",
            kl_policy.unsubscribe_failed_count.to_string(),
        ));

    col = col
        .push(text("Timeline Policy").size(16))
        .push(row_lab(
            "active leases:",
            tl_policy.active_lease_count.to_string(),
        ))
        .push(row_lab(
            "active symbols:",
            tl_policy.active_symbol_count.to_string(),
        ))
        .push(row_lab(
            "backend subscribed:",
            tl_policy.backend_subscribed_count.to_string(),
        ))
        .push(row_lab(
            "pending delayed unsub:",
            tl_policy.pending_unsubscribe_count.to_string(),
        ))
        .push(row_lab(
            "subscribe failures:",
            tl_policy.subscribe_failed_count.to_string(),
        ))
        .push(row_lab(
            "unsubscribe failures:",
            tl_policy.unsubscribe_failed_count.to_string(),
        ));

    col = col.push(text("Watchlist").size(16));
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

    // Watchlist input controls
    let input_widget = iced::widget::text_input("Add symbol", watchlist_input)
        .on_input(on_watchlist_input_changed)
        .size(14);
    let add_label = if watchlist_add_pending {
        "Adding..."
    } else {
        "Add"
    };
    let mut add_btn = button(text(add_label).size(12)).style(iced::widget::button::primary);
    if !watchlist_add_pending {
        add_btn = add_btn.on_press(on_watchlist_add());
    }
    col = col.push(
        iced::widget::Row::new()
            .spacing(4)
            .push(input_widget)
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
            text("No symbols yet. Choose a market, enter a code, then click Add.")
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

pub fn render_right_panel<'a, M>(rpd: RightPanelData<'a, M>) -> Column<'a, M>
where
    M: Clone + Send + 'static,
{
    let mut col = Column::new().spacing(4).width(400);

    col = col
        .push(text("Selected Symbol").size(16))
        .push(row_lab("symbol:", rpd.selected_symbol.to_string()));

    let modes = [
        ChartViewMode::Both,
        ChartViewMode::Candles,
        ChartViewMode::Timeline,
    ];
    let mut mode_row = iced::widget::Row::new().spacing(4);
    for mode in &modes {
        let label = match mode {
            ChartViewMode::Both => "Both",
            ChartViewMode::Candles => "Candles",
            ChartViewMode::Timeline => "Timeline",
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
    col = col.push(text("Chart View:").size(14));
    col = col.push(mode_row);

    col = col.push(render_event_stream_panel(rpd.event_diag));
    col = col.push(render_live_quotes_panel(rpd.quote_store));

    match rpd.chart_view_mode {
        ChartViewMode::Both => {
            col = col.push(render_candles_panel(
                rpd.candles_store,
                rpd.active_candle_period,
                rpd.candle_overlay,
                rpd.on_period_select,
                rpd.on_overlay_select,
            ));
            col = col.push(render_timeline_panel(rpd.timeline_store));
        }
        ChartViewMode::Candles => {
            col = col.push(render_candles_panel(
                rpd.candles_store,
                rpd.active_candle_period,
                rpd.candle_overlay,
                rpd.on_period_select,
                rpd.on_overlay_select,
            ));
        }
        ChartViewMode::Timeline => {
            col = col.push(render_timeline_panel(rpd.timeline_store));
        }
    }

    col = col.push(render_ticker_panel(rpd.ticker_store));
    col = col.push(render_order_book_panel(rpd.order_book_store));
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

pub fn render_candles_panel<'a, M>(
    store: &'a GuiCandlesStore,
    current_period: KlinePeriod,
    current_overlay: CandleOverlay,
    on_period: fn(KlinePeriod) -> M,
    on_overlay: fn(CandleOverlay) -> M,
) -> Column<'a, M>
where
    M: Clone + Send + 'static,
{
    let mut col = Column::new().spacing(4);
    col = col.push(text("Candles").size(16));
    col = col.push(row_lab("status:", store.status.clone()));

    let periods = KlinePeriod::all();
    for chunk in periods.chunks(5) {
        let mut period_row = iced::widget::Row::new().spacing(2);
        for p in chunk {
            let is_selected = *p == current_period;
            let btn = button(text(p.label()).size(10))
                .on_press(on_period(*p))
                .style(if is_selected {
                    iced::widget::button::primary
                } else {
                    iced::widget::button::text
                });
            period_row = period_row.push(btn);
        }
        col = col.push(period_row);
    }
    col = col.push(row_lab("period:", store.period_label.clone()));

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

    col = col.push(candle::render_candlestick_chart_panel(
        &store.items,
        current_overlay,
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

pub fn render_timeline_panel<'a, M>(store: &'a GuiTimelineStore) -> Column<'a, M>
where
    M: Send + 'static,
{
    let mut col = Column::new().spacing(4);
    col = col.push(text("Timeline").size(16));
    col = col.push(row_lab("status:", store.status.clone()));

    col = col.push(timeline::render_timeline_chart_panel(&store.items));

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
// Chart view mode enum
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartViewMode {
    Candles,
    Timeline,
    Both,
}
