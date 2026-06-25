//! GUI-facing state model for the moo GUI shell.
//!
//! This module contains pure data types for representing daemon connection
//! state, watchlist summaries with selectable symbols, and feed status summaries.
//! It does NOT access OpenD, tokio, IPC codecs, or daemon internals.
//!
//! All types are `Clone` + `Debug` and serialization-friendly.

use crate::{
    BasicQuotePolicyStats, CandlesView, IpcEvent, KlinePeriod, KlinePolicyStats, Market,
    OrderBookPolicyStats, OrderBookView, Security, SymbolView, TickDirection, TickerPolicyStats,
    TickerView, TimelinePolicyStats, TimelineView, WatchlistView,
};

// ---------------------------------------------------------------------------
// Connection state
// ---------------------------------------------------------------------------

/// Bottom data table tab selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BottomDataTab {
    #[default]
    Candles,
    Timeline,
}

// ---------------------------------------------------------------------------
// Candle visible window
// ---------------------------------------------------------------------------

/// How many K-line rows to display in the candle chart.
/// This is a local display setting only — no IPC, no fetch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CandleVisibleWindow {
    Last60,
    #[default]
    Last120,
    Last240,
    All,
}

impl std::fmt::Display for CandleVisibleWindow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.label())
    }
}

impl CandleVisibleWindow {
    /// Return the row limit as `Option<usize>`. `None` means no limit (all rows).
    pub fn row_limit(&self) -> Option<usize> {
        match self {
            CandleVisibleWindow::Last60 => Some(60),
            CandleVisibleWindow::Last120 => Some(120),
            CandleVisibleWindow::Last240 => Some(240),
            CandleVisibleWindow::All => None,
        }
    }

    /// Return the user-facing Chinese label.
    pub fn label(&self) -> &'static str {
        match self {
            CandleVisibleWindow::Last60 => "60根",
            CandleVisibleWindow::Last120 => "120根",
            CandleVisibleWindow::Last240 => "240根",
            CandleVisibleWindow::All => "全部",
        }
    }
}

/// Compute the visible candle range `[start, end)` based on total items and a visible-window limit.
/// `start` is the index of the first visible row, `end` is `total_items` (exclusive).
pub fn visible_candle_range(total_items: usize, limit: Option<usize>) -> std::ops::Range<usize> {
    let visible_count = match limit {
        Some(l) => total_items.min(l),
        None => total_items,
    };
    let start = total_items.saturating_sub(visible_count);
    start..total_items
}

/// Compute the y-coordinate for a reference line price within chart price scale.
/// Returns `None` if the price is outside the scale or the scale is invalid.
pub fn reference_line_y(
    price: f64,
    min_price: f64,
    price_range: f64,
    plot_height: f32,
) -> Option<f32> {
    if !price.is_finite()
        || !min_price.is_finite()
        || !price_range.is_finite()
        || price_range <= 0.0
    {
        return None;
    }
    if price < min_price || price > min_price + price_range {
        return None;
    }
    if plot_height <= 0.0 {
        return None;
    }
    let ratio = (price - min_price) / price_range;
    let y = plot_height - (ratio as f32 * plot_height);
    Some(y)
}

/// Given a mouse x-coordinate relative to the candle chart plot area, compute the
/// global candle index under the cursor using the same visible-window logic as drawing.
/// Returns `None` if the cursor is out of bounds or the store is empty.
pub fn visible_candle_global_index_from_x(
    rel_x: f32,
    total_items: usize,
    visible_limit: Option<usize>,
    plot_width: f32,
) -> Option<usize> {
    let range = visible_candle_range(total_items, visible_limit);
    let start = range.start;
    let visible_count = total_items - start;
    if visible_count == 0 || plot_width <= 0.0 {
        return None;
    }
    if rel_x < 0.0 || rel_x > plot_width {
        return None;
    }
    // Use nearest_candle_index_from_x logic inline: visible index in [0, visible_count)
    if visible_count == 1 {
        return Some(start);
    }
    let spacing = plot_width / visible_count as f32;
    let vis_idx = ((rel_x / spacing) as usize).min(visible_count - 1);
    Some(start + vis_idx)
}

/// Available visible-window options for UI rendering.
pub const CANDLE_VISIBLE_WINDOW_OPTIONS: &[CandleVisibleWindow] = &[
    CandleVisibleWindow::Last60,
    CandleVisibleWindow::Last120,
    CandleVisibleWindow::Last240,
    CandleVisibleWindow::All,
];

// ---------------------------------------------------------------------------
// Chart reference lines
// ---------------------------------------------------------------------------

/// Reference price lines to draw on the candlestick chart.
/// All prices are local-only — derived from existing GUI stores, no IPC.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ChartReferenceLines {
    /// The latest traded price (parsed from quote, timeline, or candle close).
    pub last_price: Option<f64>,
    /// The previous trading day's close price (from quote snapshot).
    pub previous_close: Option<f64>,
}

/// Source of a reference line value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReferenceLineSource {
    Quote,
    Timeline,
    Candle,
}

/// A single reference line value with its source metadata.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReferenceLineValue {
    pub value: f64,
    pub source: ReferenceLineSource,
}

/// Reference line legend with source metadata for the UI legend text.
/// Separate from `ChartReferenceLines` (which only stores f64 values)
/// to minimize churn — the drawing code only needs the numeric value.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ChartReferenceLineLegend {
    pub last_price: Option<ReferenceLineValue>,
    pub previous_close: Option<ReferenceLineValue>,
}

/// Parse a string price to f64, returning None for non-finite values.
pub fn parse_price_to_f64(s: &str) -> Option<f64> {
    let v = s.parse::<f64>().ok()?;
    if v.is_finite() {
        Some(v)
    } else {
        None
    }
}

/// Derive reference lines from existing GUI state.
/// Delegates to `derive_reference_line_legend` and extracts numeric values,
/// ensuring drawing and legend always use the same source values.
pub fn derive_reference_lines(
    selected_label: &str,
    quote_store: &GuiQuoteStore,
    timeline_store: &GuiTimelineStore,
    candles_store: &GuiCandlesStore,
) -> ChartReferenceLines {
    let legend =
        derive_reference_line_legend(selected_label, quote_store, timeline_store, candles_store);
    ChartReferenceLines {
        last_price: legend.last_price.map(|v| v.value),
        previous_close: legend.previous_close.map(|v| v.value),
    }
}

/// Derive reference line legend (with source metadata) from existing GUI state.
/// Uses the same precedence as `derive_reference_lines`.
pub fn derive_reference_line_legend(
    selected_label: &str,
    quote_store: &GuiQuoteStore,
    timeline_store: &GuiTimelineStore,
    candles_store: &GuiCandlesStore,
) -> ChartReferenceLineLegend {
    // Last price: try quote first, then timeline, then candle (tracking source)
    let quote_val = quote_store
        .rows
        .get(selected_label)
        .and_then(|r| r.last_price.as_ref())
        .and_then(|s| parse_price_to_f64(s));
    let timeline_val = timeline_store
        .items
        .last()
        .and_then(|r| parse_price_to_f64(&r.price));
    let candle_val = candles_store
        .items
        .last()
        .and_then(|r| parse_price_to_f64(&r.close));

    let last_price = quote_val
        .map(|v| ReferenceLineValue {
            value: v,
            source: ReferenceLineSource::Quote,
        })
        .or_else(|| {
            timeline_val.map(|v| ReferenceLineValue {
                value: v,
                source: ReferenceLineSource::Timeline,
            })
        })
        .or_else(|| {
            candle_val.map(|v| ReferenceLineValue {
                value: v,
                source: ReferenceLineSource::Candle,
            })
        });

    // Previous close: from quote row only
    let previous_close = quote_store
        .rows
        .get(selected_label)
        .and_then(|r| r.prev_close_price.as_ref())
        .and_then(|s| parse_price_to_f64(s))
        .map(|v| ReferenceLineValue {
            value: v,
            source: ReferenceLineSource::Quote,
        });

    ChartReferenceLineLegend {
        last_price,
        previous_close,
    }
}

/// Format the reference line legend as a compact Chinese string.
/// Examples:
///   "参考线: 现价 189.75（报价）  昨收 188.20"
///   "参考线: 现价 189.75（分时）  昨收 --"
///   "参考线: 现价 189.75（K线）  昨收 --"
///   "参考线: 现价 --  昨收 --"
pub fn reference_line_legend_text(legend: &ChartReferenceLineLegend) -> String {
    let source_label = |source: ReferenceLineSource| -> &'static str {
        match source {
            ReferenceLineSource::Quote => "报价",
            ReferenceLineSource::Timeline => "分时",
            ReferenceLineSource::Candle => "K线",
        }
    };

    let last_part = match &legend.last_price {
        Some(v) => format!("现价 {:.2}（{}）", v.value, source_label(v.source)),
        None => "现价 --".to_string(),
    };
    let prev_part = match &legend.previous_close {
        Some(v) => format!("昨收 {:.2}（{}）", v.value, source_label(v.source)),
        None => "昨收 --".to_string(),
    };
    format!("参考线: {}  {}", last_part, prev_part)
}

// ---------------------------------------------------------------------------
// Chart hover state
// ---------------------------------------------------------------------------

/// Kind of chart being hovered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartHoverKind {
    Candle,
    Timeline,
}

/// The currently hovered chart data point.
/// Stored as GUI-local state. No IPC, no fetch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChartHoverSelection {
    pub kind: ChartHoverKind,
    pub index: usize,
}

/// The high-level connection status of the GUI shell.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum GuiConnectionState {
    #[default]
    Disconnected,
    Connecting,
    Connected(Box<GuiDashboardData>),
    Error(String),
}

// ---------------------------------------------------------------------------
// Dashboard data (top-level connected state)
// ---------------------------------------------------------------------------

/// All dashboard data displayed after a successful daemon interaction.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GuiKlinePolicySummary {
    pub active_lease_count: usize,
    pub active_symbol_count: usize,
    pub active_symbol_period_count: usize,
    pub backend_subscribed_count: usize,
    pub pending_unsubscribe_count: usize,
    pub subscribe_failed_count: usize,
    pub unsubscribe_failed_count: usize,
}

impl From<&KlinePolicyStats> for GuiKlinePolicySummary {
    fn from(stats: &KlinePolicyStats) -> Self {
        Self {
            active_lease_count: stats.active_lease_count,
            active_symbol_count: stats.active_symbol_count,
            active_symbol_period_count: stats.active_symbol_period_count,
            backend_subscribed_count: stats.backend_subscribed_count,
            pending_unsubscribe_count: stats.pending_unsubscribe_count,
            subscribe_failed_count: stats.subscribe_failed_count,
            unsubscribe_failed_count: stats.unsubscribe_failed_count,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GuiTimelinePolicySummary {
    pub active_lease_count: usize,
    pub active_symbol_count: usize,
    pub backend_subscribed_count: usize,
    pub pending_unsubscribe_count: usize,
    pub subscribe_failed_count: usize,
    pub unsubscribe_failed_count: usize,
}

impl From<&TimelinePolicyStats> for GuiTimelinePolicySummary {
    fn from(stats: &TimelinePolicyStats) -> Self {
        Self {
            active_lease_count: stats.active_lease_count,
            active_symbol_count: stats.active_symbol_count,
            backend_subscribed_count: stats.backend_subscribed_count,
            pending_unsubscribe_count: stats.pending_unsubscribe_count,
            subscribe_failed_count: stats.subscribe_failed_count,
            unsubscribe_failed_count: stats.unsubscribe_failed_count,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GuiEventDiagnostics {
    pub subscribed: bool,
    pub event_count: u64,
    pub last_event_type: Option<String>,
    pub last_event_time_secs: u64,
    /// Unix timestamp (seconds) of the last market data update.
    pub last_market_update_secs: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuiDashboardData {
    pub socket_path: String,
    pub status: GuiStatusSummary,
    pub basic_quote_policy: GuiBasicQuotePolicySummary,
    pub order_book_policy: GuiOrderBookPolicySummary,
    pub ticker_policy: GuiTickerPolicySummary,
    pub kline_policy: GuiKlinePolicySummary,
    pub timeline_policy: GuiTimelinePolicySummary,
    pub watchlist: GuiWatchlistSummary,
    /// Display label of the selected symbol (e.g. "US.AAPL").
    pub selected_symbol: String,
    /// Structured security for the selected symbol, used for IPC.
    pub selected_security: Security,
    pub feeds: GuiFeedSummary,
    pub event_diag: GuiEventDiagnostics,
    pub quote_store: GuiQuoteStore,
    pub order_book_store: GuiOrderBookStore,
    pub ticker_store: GuiTickerStore,
    pub candles_store: GuiCandlesStore,
    pub timeline_store: GuiTimelineStore,
}

// ---------------------------------------------------------------------------
// Status summary
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuiStatusSummary {
    pub subscriber_count: usize,
    pub subscription_count: usize,
    pub pending_unsubscribe_count: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GuiBasicQuotePolicySummary {
    pub active_lease_count: usize,
    pub active_symbol_count: usize,
    pub backend_subscribed_count: usize,
    pub pending_unsubscribe_count: usize,
    pub subscribe_failed_count: usize,
    pub unsubscribe_failed_count: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GuiOrderBookPolicySummary {
    pub active_lease_count: usize,
    pub active_symbol_count: usize,
    pub backend_subscribed_count: usize,
    pub pending_unsubscribe_count: usize,
    pub subscribe_failed_count: usize,
    pub unsubscribe_failed_count: usize,
}

impl From<&OrderBookPolicyStats> for GuiOrderBookPolicySummary {
    fn from(stats: &OrderBookPolicyStats) -> Self {
        Self {
            active_lease_count: stats.active_lease_count,
            active_symbol_count: stats.active_symbol_count,
            backend_subscribed_count: stats.backend_subscribed_count,
            pending_unsubscribe_count: stats.pending_unsubscribe_count,
            subscribe_failed_count: stats.subscribe_failed_count,
            unsubscribe_failed_count: stats.unsubscribe_failed_count,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GuiTickerPolicySummary {
    pub active_lease_count: usize,
    pub active_symbol_count: usize,
    pub backend_subscribed_count: usize,
    pub pending_unsubscribe_count: usize,
    pub subscribe_failed_count: usize,
    pub unsubscribe_failed_count: usize,
}

impl From<&TickerPolicyStats> for GuiTickerPolicySummary {
    fn from(stats: &TickerPolicyStats) -> Self {
        Self {
            active_lease_count: stats.active_lease_count,
            active_symbol_count: stats.active_symbol_count,
            backend_subscribed_count: stats.backend_subscribed_count,
            pending_unsubscribe_count: stats.pending_unsubscribe_count,
            subscribe_failed_count: stats.subscribe_failed_count,
            unsubscribe_failed_count: stats.unsubscribe_failed_count,
        }
    }
}

impl From<&BasicQuotePolicyStats> for GuiBasicQuotePolicySummary {
    fn from(stats: &BasicQuotePolicyStats) -> Self {
        Self {
            active_lease_count: stats.active_lease_count,
            active_symbol_count: stats.active_symbol_count,
            backend_subscribed_count: stats.backend_subscribed_count(),
            pending_unsubscribe_count: stats.pending_unsubscribe_count,
            subscribe_failed_count: stats.subscribe_failed_count,
            unsubscribe_failed_count: stats.unsubscribe_failed_count,
        }
    }
}

// ---------------------------------------------------------------------------
// Selectable symbol
// ---------------------------------------------------------------------------

/// A single symbol in the watchlist that can be clicked to select.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuiSelectableSymbol {
    pub security: Security,
    pub label: String,
    pub selected: bool,
}

// ---------------------------------------------------------------------------
// Watchlist summary
// ---------------------------------------------------------------------------

/// Bounded preview of symbols per group.
const SYMBOLS_PREVIEW_MAX: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuiWatchlistSummary {
    pub source: String,
    pub group_count: usize,
    pub total_symbols: usize,
    pub groups: Vec<GuiWatchlistGroupSummary>,
    /// Set to Some(message) when watchlist is empty or has no groups with symbols.
    pub empty_message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuiWatchlistGroupSummary {
    pub name: String,
    pub symbol_count: usize,
    /// Bounded list of selectable symbols for display and interaction.
    pub symbols_preview: Vec<GuiSelectableSymbol>,
    /// True if the full list was truncated for display.
    pub truncated: bool,
}

impl GuiWatchlistSummary {
    /// Build from a daemon WatchlistView.
    /// `selected` is the currently selected Security (if any) to mark the selected symbol.
    pub fn from_watchlist_view(view: &WatchlistView, selected: Option<&Security>) -> Self {
        let source = format!("{:?}", view.source);
        let group_count = view.groups.len();
        let total_symbols = view.total_symbols;

        let has_symbols = view.groups.iter().any(|g| !g.symbols.is_empty());

        let empty_message = if !has_symbols {
            if group_count == 0 {
                Some("No custom groups found.".into())
            } else {
                Some("All groups are empty.".into())
            }
        } else {
            None
        };

        let groups = view
            .groups
            .iter()
            .map(|g| {
                let symbol_count = g.symbols.len();
                let symbols_preview: Vec<GuiSelectableSymbol> = g
                    .symbols
                    .iter()
                    .take(SYMBOLS_PREVIEW_MAX)
                    .map(|sv| {
                        let selected = selected.map(|s| s == &sv.symbol).unwrap_or(false);
                        GuiSelectableSymbol {
                            security: sv.symbol.clone(),
                            label: format_symbol(&sv.symbol),
                            selected,
                        }
                    })
                    .collect();
                let truncated = symbol_count > SYMBOLS_PREVIEW_MAX;
                GuiWatchlistGroupSummary {
                    name: g.name.clone(),
                    symbol_count,
                    symbols_preview,
                    truncated,
                }
            })
            .collect();

        Self {
            source,
            group_count,
            total_symbols,
            groups,
            empty_message,
        }
    }

    /// Remove a symbol from the session-local watchlist summary.
    /// Returns `true` if the symbol was found and removed.
    pub fn remove_symbol(&mut self, symbol: &Security) -> bool {
        let mut found = false;
        for group in &mut self.groups {
            let before = group.symbols_preview.len();
            group.symbols_preview.retain(|s| {
                if s.security == *symbol {
                    found = true;
                    false
                } else {
                    true
                }
            });
            let removed = before - group.symbols_preview.len();
            group.symbol_count = group.symbol_count.saturating_sub(removed);
        }
        self.total_symbols = self.total_symbols.saturating_sub(if found { 1 } else { 0 });
        found
    }
}

// ---------------------------------------------------------------------------
// Feed summary
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuoteRowView {
    pub symbol: Security,
    pub label: String,
    pub last_price: Option<String>,
    pub change: Option<String>,
    pub change_rate: Option<String>,
    pub volume: Option<i64>,
    pub turnover: Option<String>,
    pub update_time: Option<String>,
    pub status: String,
    /// Previous close price from the quote snapshot, if available.
    pub prev_close_price: Option<String>,
}

/// Live quote store keyed by security label.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GuiQuoteStore {
    pub rows: std::collections::HashMap<String, QuoteRowView>,
}

impl GuiQuoteStore {
    pub fn upsert_from_symbol_view(&mut self, view: &SymbolView, label: &str) {
        let row = QuoteRowView {
            symbol: view.symbol.clone(),
            label: label.to_string(),
            last_price: view.quote.as_ref().and_then(|q| q.last_price.clone()),
            change: view.quote.as_ref().and_then(|q| q.change.clone()),
            change_rate: view.quote.as_ref().and_then(|q| q.change_rate.clone()),
            volume: view.quote.as_ref().and_then(|q| q.volume),
            turnover: view.quote.as_ref().and_then(|q| q.turnover.clone()),
            update_time: view.quote.as_ref().and_then(|q| q.update_time.clone()),
            prev_close_price: view.quote.as_ref().and_then(|q| q.prev_close_price.clone()),
            status: format!("{:?}", view.feed_status.basic_quote),
        };
        self.rows.insert(label.to_string(), row);
    }
}

// ---------------------------------------------------------------------------
// Order book store
// ---------------------------------------------------------------------------

/// A single row in an order book side (bid or ask).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuiOrderBookSideRowView {
    pub price: String,
    pub volume: i64,
    pub order_count: Option<i64>,
}

/// GUI-side order book store for the selected symbol.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GuiOrderBookStore {
    pub bids: Vec<GuiOrderBookSideRowView>,
    pub asks: Vec<GuiOrderBookSideRowView>,
    pub status: String,
    pub update_time: Option<String>,
}

impl GuiOrderBookStore {
    /// Update the store from a daemon-projected OrderBookView.
    pub fn update_from_order_book_view(&mut self, view: &OrderBookView) {
        self.bids = view
            .bids
            .iter()
            .map(|lv| GuiOrderBookSideRowView {
                price: lv.price.clone(),
                volume: lv.volume,
                order_count: lv.order_count,
            })
            .collect();
        self.asks = view
            .asks
            .iter()
            .map(|lv| GuiOrderBookSideRowView {
                price: lv.price.clone(),
                volume: lv.volume,
                order_count: lv.order_count,
            })
            .collect();
        self.status = format!("{:?}", view.status);
        self.update_time = view.update_time.clone();
    }
}

// ---------------------------------------------------------------------------
// Ticker store
// ---------------------------------------------------------------------------

/// A single ticker row for display.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuiTickerRowView {
    pub time: String,
    pub price: String,
    pub volume: i64,
    pub direction_label: String,
}

/// GUI-side ticker store for the selected symbol.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GuiTickerStore {
    pub items: Vec<GuiTickerRowView>,
    pub status: String,
}

impl GuiTickerStore {
    /// Update the store from a daemon-projected TickerView.
    pub fn update_from_ticker_view(&mut self, view: &TickerView) {
        self.items = view
            .items
            .iter()
            .map(|iv| {
                let dir_label = match iv.direction {
                    Some(TickDirection::Buy) => "Buy",
                    Some(TickDirection::Sell) => "Sell",
                    Some(TickDirection::Neutral) => "Neutral",
                    Some(TickDirection::Unknown) | None => "--",
                };
                GuiTickerRowView {
                    time: iv.time.clone(),
                    price: iv.price.clone(),
                    volume: iv.volume,
                    direction_label: dir_label.to_string(),
                }
            })
            .collect();
        self.status = format!("{:?}", view.status);
    }
}

// ---------------------------------------------------------------------------
// Candles store
// ---------------------------------------------------------------------------

/// A single candle row for display (table, not chart).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuiCandleRowView {
    pub time: String,
    pub open: String,
    pub high: String,
    pub low: String,
    pub close: String,
    pub volume: i64,
    pub turnover_label: String, // empty string if None
}

/// GUI-side candles store for the selected symbol and active period.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GuiCandlesStore {
    pub items: Vec<GuiCandleRowView>,
    pub status: String,
    pub period_label: String,
}

impl GuiCandlesStore {
    /// Update the store from a daemon-projected CandlesView.
    pub fn update_from_candles_view(&mut self, view: &CandlesView) {
        self.items = view
            .items
            .iter()
            .map(|cv| GuiCandleRowView {
                time: cv.time.clone(),
                open: cv.open.clone(),
                high: cv.high.clone(),
                low: cv.low.clone(),
                close: cv.close.clone(),
                volume: cv.volume,
                turnover_label: cv.turnover.clone().unwrap_or_default(),
            })
            .collect();
        self.status = format!("{:?}", view.status);
        self.period_label = format!("{:?}", view.period);
    }
}

// ---------------------------------------------------------------------------
// Timeline store
// ---------------------------------------------------------------------------

/// A single timeline row for display (table, not chart).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuiTimelineRowView {
    pub time: String,
    pub price: String,
    pub volume_label: String,    // "--" if None
    pub avg_price_label: String, // "--" if None
}

/// GUI-side timeline store for the selected symbol.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GuiTimelineStore {
    pub items: Vec<GuiTimelineRowView>,
    pub status: String,
}

impl GuiTimelineStore {
    /// Update the store from a daemon-projected TimelineView.
    pub fn update_from_timeline_view(&mut self, view: &TimelineView) {
        self.items = view
            .items
            .iter()
            .map(|tv| GuiTimelineRowView {
                time: tv.time.clone(),
                price: tv.price.clone(),
                volume_label: tv
                    .volume
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "--".to_string()),
                avg_price_label: tv.avg_price.clone().unwrap_or_else(|| "--".to_string()),
            })
            .collect();
        self.status = format!("{:?}", view.status);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuiFeedSummary {
    pub quote_status: String,
    pub quote_present: bool,
    pub order_book_status: String,
    pub order_book_bids: usize,
    pub order_book_asks: usize,
    pub ticker_status: String,
    pub ticker_items: usize,
    pub candles_status: String,
    pub candles_period: String,
    pub candles_items: usize,
    pub timeline_status: String,
    pub timeline_items: usize,
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Apply an IPC event to GUI dashboard data, updating stores and diagnostics.
/// This is the canonical event dispatch path used by the app's update function.
pub fn apply_event_to_dashboard(
    event: &IpcEvent,
    data: &mut GuiDashboardData,
    active_kline_period: KlinePeriod,
) {
    data.event_diag.event_count += 1;
    data.event_diag.last_event_type = Some(format!("{event:?}").chars().take(80).collect());
    if let Ok(d) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        data.event_diag.last_event_time_secs = d.as_secs();
        // Update market update timestamp for data-carrying events
        match event {
            IpcEvent::SymbolViewUpdated(_)
            | IpcEvent::OrderBookViewUpdated(_)
            | IpcEvent::TickerViewUpdated(_)
            | IpcEvent::CandlesViewUpdated(_)
            | IpcEvent::TimelineViewUpdated(_) => {
                data.event_diag.last_market_update_secs = d.as_secs();
            }
            _ => {}
        }
    }
    match event {
        IpcEvent::SymbolViewUpdated(view) => {
            let label = format_symbol(&view.symbol);
            data.quote_store.upsert_from_symbol_view(view, &label);
        }
        IpcEvent::OrderBookViewUpdated(view) => {
            if view.symbol == data.selected_security {
                data.order_book_store.update_from_order_book_view(view);
            }
        }
        IpcEvent::TickerViewUpdated(view) => {
            if view.symbol == data.selected_security {
                data.ticker_store.update_from_ticker_view(view);
            }
        }
        IpcEvent::CandlesViewUpdated(view) => {
            if view.symbol == data.selected_security && view.period == active_kline_period {
                data.candles_store.update_from_candles_view(view);
            }
        }
        IpcEvent::TimelineViewUpdated(view) => {
            if view.symbol == data.selected_security {
                data.timeline_store.update_from_timeline_view(view);
            }
        }
        IpcEvent::StatusChanged(_) | IpcEvent::Heartbeat { .. } => {
            // Diagnostics only, no store update needed
        }
    }
}

/// Format a security for display (e.g. "US.AAPL").
pub fn format_symbol(symbol: &Security) -> String {
    let market_str = match &symbol.market {
        Market::Us => "US",
        Market::Hk => "HK",
        Market::Cn => "CN",
        Market::Unknown(s) => s.as_str(),
    };
    format!("{market_str}.{}", symbol.code)
}

/// Normalize a user-provided watchlist symbol input into a `Security`.
///
/// Supported formats:
/// - `AAPL` → US.AAPL (default market is US)
/// - `US.AAPL` → US.AAPL
/// - `HK.00700` → HK.00700
///
/// Returns a user-facing error string for invalid input.
pub fn normalize_watchlist_symbol_input(
    input: &str,
    default_market: Market,
) -> Result<Security, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("请输入代码".into());
    }

    // Check for market prefix — prefix overrides default market
    if let Some(code) = trimmed.strip_prefix("US.") {
        let code = code.to_uppercase();
        if code.is_empty() {
            return Err("代码格式无效: 'US.' 后缺少代码".into());
        }
        return Ok(Security::new(Market::Us, code));
    }
    if let Some(code) = trimmed.strip_prefix("HK.") {
        let code = code.to_uppercase();
        if code.is_empty() {
            return Err("代码格式无效: 'HK.' 后缺少代码".into());
        }
        return Ok(Security::new(Market::Hk, code));
    }
    if let Some(code) = trimmed.strip_prefix("CN.") {
        let code = code.to_uppercase();
        if code.is_empty() {
            return Err("代码格式无效: 'CN.' 后缺少代码".into());
        }
        return Ok(Security::new(Market::Cn, code));
    }
    if let Some(code) = trimmed.strip_prefix("SH.") {
        let code = code.to_uppercase();
        if code.is_empty() {
            return Err("代码格式无效: 'SH.' 后缺少代码".into());
        }
        return Ok(Security::new(Market::Cn, code));
    }
    if let Some(code) = trimmed.strip_prefix("SZ.") {
        let code = code.to_uppercase();
        if code.is_empty() {
            return Err("代码格式无效: 'SZ.' 后缺少代码".into());
        }
        return Ok(Security::new(Market::Cn, code));
    }

    // No recognized prefix — use the provided default market
    let code = trimmed.to_uppercase();
    Ok(Security::new(default_market, code))
}

// ---------------------------------------------------------------------------
// Watchlist input helpers (pure, testable)
// ---------------------------------------------------------------------------

/// Determine whether a watchlist input can be submitted.
/// Returns false for whitespace-only or empty input, or when add is pending.
pub fn can_submit_watchlist_input(input: &str, add_pending: bool) -> bool {
    if add_pending {
        return false;
    }
    !input.trim().is_empty()
}

/// Clear the watchlist input state: sets input to empty and clears any error.
/// This is a local-only operation — no IPC is triggered.
pub fn watchlist_clear_input_state(input: &mut String, error: &mut Option<String>) {
    input.clear();
    *error = None;
}

/// Return the Chinese error message for empty watchlist input.
pub fn watchlist_input_empty_error() -> &'static str {
    "请输入代码"
}

/// Return the Chinese placeholder text for the watchlist input field.
pub fn watchlist_input_placeholder() -> &'static str {
    "输入代码"
}

/// Return the Chinese label for the Add button.
/// Takes `add_pending` to show the pending state label.
pub fn watchlist_add_button_label(add_pending: bool) -> &'static str {
    if add_pending {
        "添加中..."
    } else {
        "添加"
    }
}

/// Return the Chinese label for the Clear input button.
pub fn watchlist_clear_button_label() -> &'static str {
    "清空"
}

/// Return the Chinese onboarding text shown when the watchlist is empty.
pub fn empty_watchlist_onboarding_text() -> &'static str {
    "暂无自选，输入代码后点击添加或按回车"
}

// ---------------------------------------------------------------------------
// Watchlist keyboard navigation helpers (pure, testable)
// ---------------------------------------------------------------------------

/// Collect all selectable symbols from a watchlist summary into a flat ordered list.
pub fn flatten_watchlist_symbols(wl: &GuiWatchlistSummary) -> Vec<GuiSelectableSymbol> {
    wl.groups
        .iter()
        .flat_map(|g| g.symbols_preview.iter().cloned())
        .collect()
}

/// Return the next watchlist symbol after the currently selected one.
/// Clamps at the end of the list (no wrap).
pub fn watchlist_next_symbol<'a>(
    current: Option<&'a Security>,
    rows: &'a [GuiSelectableSymbol],
) -> Option<&'a Security> {
    let idx = current.and_then(|cur| rows.iter().position(|r| r.security == *cur));
    match idx {
        Some(i) if i + 1 < rows.len() => Some(&rows[i + 1].security),
        Some(_) => {
            // Last element or sole element — clamp at current
            current
        }
        // No current selection: pick first
        None => rows.first().map(|r| &r.security),
    }
}

/// Return the previous watchlist symbol before the currently selected one.
/// Clamps at the start of the list (no wrap).
pub fn watchlist_previous_symbol<'a>(
    current: Option<&'a Security>,
    rows: &'a [GuiSelectableSymbol],
) -> Option<&'a Security> {
    let idx = current.and_then(|cur| rows.iter().position(|r| r.security == *cur));
    match idx {
        Some(0) | None => rows.first().map(|r| &r.security),
        Some(i) => Some(&rows[i - 1].security),
    }
}

/// Determine whether the selected symbol can be removed via keyboard (Delete key).
/// Blocked when:
/// - input is non-empty (avoid accidental deletion while editing)
/// - no symbol is selected
/// - the selected symbol has a pending remove
/// - the selected symbol is not in the current watchlist rows
pub fn can_remove_selected(
    input: &str,
    selected: Option<&Security>,
    pending: &std::collections::HashSet<Security>,
    rows: &[GuiSelectableSymbol],
) -> bool {
    if !input.is_empty() {
        return false;
    }
    let Some(sel) = selected else {
        return false;
    };
    if pending.contains(sel) {
        return false;
    }
    rows.iter().any(|r| r.security == *sel)
}

// ---------------------------------------------------------------------------
// Chart hover detail formatting helpers (pure, testable)
// ---------------------------------------------------------------------------

/// Format a compact Chinese-labeled hover detail string for a candle row.
/// Example: "K线: 10:30  开 189.75  高 189.90  低 189.60  收 189.84  量 132.45万"
pub fn format_candle_hover_detail(row: &GuiCandleRowView) -> String {
    format!(
        "K线: {}  开 {}  高 {}  低 {}  收 {}  量 {}",
        row.time, row.open, row.high, row.low, row.close, row.volume
    )
}

/// Format a compact Chinese-labeled hover detail string for a timeline row.
/// Example: "分时: 10:30  价格 189.75  均价 189.60  成交量 132.45万"
pub fn format_timeline_hover_detail(row: &GuiTimelineRowView) -> String {
    format!(
        "分时: {}  价格 {}  均价 {}  成交量 {}",
        row.time, row.price, row.avg_price_label, row.volume_label
    )
}

/// Get a reference to a candle row by index, if within bounds.
pub fn get_candle_row(store: &GuiCandlesStore, index: usize) -> Option<&GuiCandleRowView> {
    store.items.get(index)
}

/// Get a reference to a timeline row by index, if within bounds.
pub fn get_timeline_row(store: &GuiTimelineStore, index: usize) -> Option<&GuiTimelineRowView> {
    store.items.get(index)
}

/// Build the bottom-data hover context text line.
/// Returns a string like "当前悬停: K线: ..." or "当前悬停: 分时: ..."
/// Returns "当前悬停: --" when:
/// - there is no hover
/// - hover index is out of bounds
/// - hover kind does not match the active tab
pub fn bottom_hover_context_text(
    active_tab: BottomDataTab,
    chart_hover: Option<&ChartHoverSelection>,
    candles_store: &GuiCandlesStore,
    timeline_store: &GuiTimelineStore,
) -> String {
    let prefix = "当前悬停: ";
    let Some(hover) = chart_hover else {
        return format!("{prefix}--");
    };
    match (active_tab, hover.kind) {
        (BottomDataTab::Candles, ChartHoverKind::Candle) => {
            match candles_store.items.get(hover.index) {
                Some(row) => format!("{prefix}{}", format_candle_hover_detail(row)),
                None => format!("{prefix}--"),
            }
        }
        (BottomDataTab::Timeline, ChartHoverKind::Timeline) => {
            match timeline_store.items.get(hover.index) {
                Some(row) => format!("{prefix}{}", format_timeline_hover_detail(row)),
                None => format!("{prefix}--"),
            }
        }
        _ => format!("{prefix}--"),
    }
}

/// Select the first symbol from the first non-empty watchlist group.
/// Falls back to `US.AAPL` if the watchlist is empty.
pub fn select_symbol(watchlist_view: &WatchlistView) -> Security {
    for group in &watchlist_view.groups {
        if !group.symbols.is_empty() {
            return group.symbols[0].symbol.clone();
        }
    }
    Security::new(Market::Us, "AAPL")
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        FeedDataStatus, SymbolDisplay, WatchlistGroupType, WatchlistGroupView, WatchlistLoadStatus,
        WatchlistSource, WatchlistSymbolView,
    };

    fn us_aapl() -> Security {
        Security::new(Market::Us, "AAPL")
    }

    fn us_nvda() -> Security {
        Security::new(Market::Us, "NVDA")
    }

    fn make_watchlist_view(groups: Vec<WatchlistGroupView>) -> WatchlistView {
        let count: usize = groups.iter().map(|g| g.symbols.len()).sum();
        WatchlistView {
            source: WatchlistSource::CustomGroupsOnly,
            load_status: WatchlistLoadStatus::Complete,
            groups,
            total_symbols: count,
            subscribed_count: 0,
            warnings: vec![],
        }
    }

    fn symbol_view(sym: Security) -> WatchlistSymbolView {
        let label = match &sym.market {
            Market::Us => format!("US.{}", sym.code),
            Market::Hk => format!("HK.{}", sym.code),
            Market::Cn => format!("CN.{}", sym.code),
            Market::Unknown(s) => format!("{}.{}", s, sym.code),
        };
        WatchlistSymbolView {
            display: SymbolDisplay {
                market: format!("{:?}", sym.market),
                code: sym.code.clone(),
                name: None,
                label,
            },
            subscribed: false,
            quote_status: FeedDataStatus::NotRequested,
            freshness: None,
            symbol: sym,
        }
    }

    // --- Symbol selection tests ---

    #[test]
    fn select_symbol_returns_first_from_first_non_empty_group() {
        let view = make_watchlist_view(vec![
            WatchlistGroupView {
                name: "EmptyGroup".into(),
                group_type: WatchlistGroupType::Custom,
                symbols: vec![],
                symbol_count: 0,
            },
            WatchlistGroupView {
                name: "TechGroup".into(),
                group_type: WatchlistGroupType::Custom,
                symbols: vec![symbol_view(us_aapl()), symbol_view(us_nvda())],
                symbol_count: 2,
            },
        ]);
        assert_eq!(select_symbol(&view), us_aapl());
    }

    #[test]
    fn select_symbol_skips_empty_groups() {
        let view = make_watchlist_view(vec![
            WatchlistGroupView {
                name: "Empty".into(),
                group_type: WatchlistGroupType::Custom,
                symbols: vec![],
                symbol_count: 0,
            },
            WatchlistGroupView {
                name: "Stocks".into(),
                group_type: WatchlistGroupType::Custom,
                symbols: vec![symbol_view(us_nvda())],
                symbol_count: 1,
            },
        ]);
        assert_eq!(select_symbol(&view), us_nvda());
    }

    #[test]
    fn select_symbol_falls_back_when_watchlist_empty() {
        let view = make_watchlist_view(vec![]);
        assert_eq!(select_symbol(&view), us_aapl());
    }

    #[test]
    fn select_symbol_falls_back_when_all_groups_empty() {
        let view = make_watchlist_view(vec![
            WatchlistGroupView {
                name: "Empty1".into(),
                group_type: WatchlistGroupType::Custom,
                symbols: vec![],
                symbol_count: 0,
            },
            WatchlistGroupView {
                name: "Empty2".into(),
                group_type: WatchlistGroupType::Custom,
                symbols: vec![],
                symbol_count: 0,
            },
        ]);
        assert_eq!(select_symbol(&view), us_aapl());
    }

    // --- Connection state tests ---

    #[test]
    fn gui_connection_state_default_is_disconnected() {
        let state = GuiConnectionState::default();
        assert_eq!(state, GuiConnectionState::Disconnected);
    }

    #[test]
    fn gui_connection_state_can_represent_error() {
        let state = GuiConnectionState::Error("daemon not found".into());
        assert_eq!(state, GuiConnectionState::Error("daemon not found".into()));
    }

    #[test]
    fn gui_connection_state_can_represent_connected() {
        let data = GuiDashboardData {
            socket_path: "/tmp/test.sock".into(),
            status: GuiStatusSummary {
                subscriber_count: 1,
                subscription_count: 5,
                pending_unsubscribe_count: 0,
            },
            basic_quote_policy: GuiBasicQuotePolicySummary {
                active_lease_count: 2,
                active_symbol_count: 1,
                backend_subscribed_count: 1,
                pending_unsubscribe_count: 0,
                subscribe_failed_count: 0,
                unsubscribe_failed_count: 0,
            },
            order_book_policy: GuiOrderBookPolicySummary {
                active_lease_count: 3,
                active_symbol_count: 1,
                backend_subscribed_count: 1,
                pending_unsubscribe_count: 0,
                subscribe_failed_count: 0,
                unsubscribe_failed_count: 0,
            },
            ticker_policy: GuiTickerPolicySummary {
                active_lease_count: 4,
                active_symbol_count: 2,
                backend_subscribed_count: 2,
                pending_unsubscribe_count: 0,
                subscribe_failed_count: 0,
                unsubscribe_failed_count: 0,
            },
            kline_policy: GuiKlinePolicySummary {
                active_lease_count: 5,
                active_symbol_count: 2,
                active_symbol_period_count: 3,
                backend_subscribed_count: 3,
                pending_unsubscribe_count: 0,
                subscribe_failed_count: 0,
                unsubscribe_failed_count: 0,
            },
            timeline_policy: GuiTimelinePolicySummary {
                active_lease_count: 6,
                active_symbol_count: 2,
                backend_subscribed_count: 3,
                pending_unsubscribe_count: 0,
                subscribe_failed_count: 0,
                unsubscribe_failed_count: 0,
            },
            event_diag: GuiEventDiagnostics::default(),
            quote_store: GuiQuoteStore::default(),
            watchlist: GuiWatchlistSummary {
                source: "CustomGroupsOnly".into(),
                group_count: 2,
                total_symbols: 3,
                groups: vec![],
                empty_message: None,
            },
            selected_symbol: "US.AAPL".into(),
            selected_security: Security::new(Market::Us, "AAPL"),
            feeds: GuiFeedSummary {
                quote_status: "Live".into(),
                quote_present: true,
                order_book_status: "SubscribedNoData".into(),
                order_book_bids: 0,
                order_book_asks: 0,
                ticker_status: "NotRequested".into(),
                ticker_items: 0,
                candles_status: "NotRequested".into(),
                candles_period: "Min1".into(),
                candles_items: 0,
                timeline_status: "NotRequested".into(),
                timeline_items: 0,
            },
            order_book_store: GuiOrderBookStore::default(),
            ticker_store: GuiTickerStore::default(),
            candles_store: GuiCandlesStore::default(),
            timeline_store: GuiTimelineStore::default(),
        };
        let state = GuiConnectionState::Connected(Box::new(data));
        assert!(
            matches!(&state, GuiConnectionState::Connected(d) if d.socket_path == "/tmp/test.sock")
        );
    }

    // --- format_symbol tests ---

    #[test]
    fn format_symbol_formats_market_correctly() {
        assert_eq!(format_symbol(&Security::new(Market::Us, "AAPL")), "US.AAPL");
        assert_eq!(
            format_symbol(&Security::new(Market::Hk, "00700")),
            "HK.00700"
        );
        assert_eq!(
            format_symbol(&Security::new(Market::Cn, "000001")),
            "CN.000001"
        );
    }

    // --- Symbol normalization tests ---

    #[test]
    fn normalize_trims_whitespace() {
        let sym = normalize_watchlist_symbol_input("  AAPL  ", Market::Us).unwrap();
        assert_eq!(sym.code, "AAPL");
        assert_eq!(sym.market, Market::Us);
    }

    #[test]
    fn normalize_accepts_us_prefixed() {
        let sym = normalize_watchlist_symbol_input("US.AAPL", Market::Us).unwrap();
        assert_eq!(sym.code, "AAPL");
        assert_eq!(sym.market, Market::Us);
    }

    #[test]
    fn normalize_accepts_bare_symbol_defaults_to_us() {
        let sym = normalize_watchlist_symbol_input("AAPL", Market::Us).unwrap();
        assert_eq!(sym.code, "AAPL");
        assert_eq!(sym.market, Market::Us);
    }

    #[test]
    fn normalize_accepts_hk_prefixed() {
        let sym = normalize_watchlist_symbol_input("HK.00700", Market::Us).unwrap();
        assert_eq!(sym.code, "00700");
        assert_eq!(sym.market, Market::Hk);
    }

    #[test]
    fn normalize_accepts_sh_prefixed() {
        let sym = normalize_watchlist_symbol_input("SH.600000", Market::Us).unwrap();
        assert_eq!(sym.code, "600000");
        assert_eq!(sym.market, Market::Cn);
    }

    #[test]
    fn normalize_accepts_sz_prefixed() {
        let sym = normalize_watchlist_symbol_input("SZ.000001", Market::Us).unwrap();
        assert_eq!(sym.code, "000001");
        assert_eq!(sym.market, Market::Cn);
    }

    #[test]
    fn normalize_rejects_empty_input() {
        let err = normalize_watchlist_symbol_input("  ", Market::Us).unwrap_err();
        assert!(!err.is_empty());
    }

    #[test]
    fn normalize_rejects_missing_code_after_prefix() {
        let err = normalize_watchlist_symbol_input("US.", Market::Us).unwrap_err();
        assert!(!err.is_empty());
        let err = normalize_watchlist_symbol_input("HK.", Market::Us).unwrap_err();
        assert!(!err.is_empty());
    }

    #[test]
    fn normalize_does_not_parse_option_contracts() {
        // No option-specific parsing — just treat as symbol with prefix
        let sym = normalize_watchlist_symbol_input("US.AAPL250117C00150000", Market::Us).unwrap();
        assert_eq!(sym.market, Market::Us);
        assert!(sym.is_supported_market_data());
    }

    #[test]
    fn normalize_bare_symbol_uses_default_market() {
        let sym = normalize_watchlist_symbol_input("00700", Market::Hk).unwrap();
        assert_eq!(sym.code, "00700");
        assert_eq!(sym.market, Market::Hk);
    }

    #[test]
    fn normalize_prefixed_symbol_overrides_default_market() {
        let sym = normalize_watchlist_symbol_input("US.AAPL", Market::Hk).unwrap();
        assert_eq!(sym.code, "AAPL");
        assert_eq!(sym.market, Market::Us);
    }

    // --- GuiSelectableSymbol tests ---

    #[test]
    fn selectable_symbol_marks_selected() {
        let sym = GuiSelectableSymbol {
            security: us_aapl(),
            label: "US.AAPL".into(),
            selected: true,
        };
        assert!(sym.selected);
        assert_eq!(sym.security, us_aapl());
        assert_eq!(sym.label, "US.AAPL");
    }

    #[test]
    fn selectable_symbol_can_be_not_selected() {
        let sym = GuiSelectableSymbol {
            security: us_nvda(),
            label: "US.NVDA".into(),
            selected: false,
        };
        assert!(!sym.selected);
    }

    // --- Watchlist summary tests ---

    #[test]
    fn watchlist_summary_empty_when_no_groups() {
        let view = make_watchlist_view(vec![]);
        let summary = GuiWatchlistSummary::from_watchlist_view(&view, None);
        assert_eq!(summary.group_count, 0);
        assert_eq!(summary.total_symbols, 0);
        assert_eq!(summary.groups.len(), 0);
        assert_eq!(
            summary.empty_message,
            Some("No custom groups found.".into())
        );
    }

    #[test]
    fn watchlist_summary_empty_groups_shows_all_empty_message() {
        let view = make_watchlist_view(vec![WatchlistGroupView {
            name: "Empty1".into(),
            group_type: WatchlistGroupType::Custom,
            symbols: vec![],
            symbol_count: 0,
        }]);
        let summary = GuiWatchlistSummary::from_watchlist_view(&view, None);
        assert_eq!(summary.group_count, 1);
        assert_eq!(summary.total_symbols, 0);
        assert_eq!(summary.groups.len(), 1);
        assert_eq!(summary.empty_message, Some("All groups are empty.".into()));
    }

    #[test]
    fn watchlist_summary_shows_non_empty_groups() {
        let view = make_watchlist_view(vec![WatchlistGroupView {
            name: "Tech".into(),
            group_type: WatchlistGroupType::Custom,
            symbols: vec![symbol_view(us_aapl()), symbol_view(us_nvda())],
            symbol_count: 2,
        }]);
        let summary = GuiWatchlistSummary::from_watchlist_view(&view, None);
        assert_eq!(summary.group_count, 1);
        assert_eq!(summary.total_symbols, 2);
        assert_eq!(summary.empty_message, None);
        assert_eq!(summary.groups.len(), 1);
        assert_eq!(summary.groups[0].name, "Tech");
        assert_eq!(summary.groups[0].symbol_count, 2);
        assert_eq!(summary.groups[0].symbols_preview.len(), 2);
        assert_eq!(summary.groups[0].symbols_preview[0].label, "US.AAPL");
        assert!(!summary.groups[0].truncated);
    }

    #[test]
    fn watchlist_summary_truncates_long_groups() {
        let symbols: Vec<WatchlistSymbolView> = (0..10)
            .map(|i| symbol_view(Security::new(Market::Us, format!("SYM{i}"))))
            .collect();
        let view = make_watchlist_view(vec![WatchlistGroupView {
            name: "Many".into(),
            group_type: WatchlistGroupType::Custom,
            symbols,
            symbol_count: 10,
        }]);
        let summary = GuiWatchlistSummary::from_watchlist_view(&view, None);
        assert_eq!(summary.groups[0].symbol_count, 10);
        assert_eq!(summary.groups[0].symbols_preview.len(), SYMBOLS_PREVIEW_MAX);
        assert!(summary.groups[0].truncated);
    }

    #[test]
    fn watchlist_summary_shows_empty_message_with_mixed_groups() {
        let view = make_watchlist_view(vec![
            WatchlistGroupView {
                name: "Empty".into(),
                group_type: WatchlistGroupType::Custom,
                symbols: vec![],
                symbol_count: 0,
            },
            WatchlistGroupView {
                name: "HasSymbols".into(),
                group_type: WatchlistGroupType::Custom,
                symbols: vec![symbol_view(us_aapl())],
                symbol_count: 1,
            },
        ]);
        let summary = GuiWatchlistSummary::from_watchlist_view(&view, None);
        assert_eq!(summary.empty_message, None);
    }

    #[test]
    fn watchlist_summary_marks_selected_symbol() {
        let view = make_watchlist_view(vec![WatchlistGroupView {
            name: "Tech".into(),
            group_type: WatchlistGroupType::Custom,
            symbols: vec![symbol_view(us_aapl()), symbol_view(us_nvda())],
            symbol_count: 2,
        }]);
        // Pass aapl as selected
        let summary = GuiWatchlistSummary::from_watchlist_view(&view, Some(&us_aapl()));
        assert_eq!(summary.groups[0].symbols_preview[0].security, us_aapl());
        assert!(summary.groups[0].symbols_preview[0].selected);
        assert!(!summary.groups[0].symbols_preview[1].selected);
    }

    #[test]
    fn watchlist_summary_marks_selected_when_no_match() {
        let view = make_watchlist_view(vec![WatchlistGroupView {
            name: "Tech".into(),
            group_type: WatchlistGroupType::Custom,
            symbols: vec![symbol_view(us_nvda())],
            symbol_count: 1,
        }]);
        // Pass aapl as selected but only nvda is present
        let summary = GuiWatchlistSummary::from_watchlist_view(&view, Some(&us_aapl()));
        assert!(!summary.groups[0].symbols_preview[0].selected);
    }

    // --- Policy summary tests ---

    #[test]
    fn policy_summary_default_values_are_explicit() {
        let summary = GuiBasicQuotePolicySummary::default();
        assert_eq!(summary.active_lease_count, 0);
        assert_eq!(summary.active_symbol_count, 0);
        assert_eq!(summary.backend_subscribed_count, 0);
        assert_eq!(summary.pending_unsubscribe_count, 0);
        assert_eq!(summary.subscribe_failed_count, 0);
        assert_eq!(summary.unsubscribe_failed_count, 0);
    }

    #[test]
    fn policy_summary_converts_from_daemon_stats() {
        let stats = BasicQuotePolicyStats::new(7, 3, 2, 1, 4, 5);
        let summary = GuiBasicQuotePolicySummary::from(&stats);
        assert_eq!(summary.active_lease_count, 7);
        assert_eq!(summary.active_symbol_count, 3);
        assert_eq!(summary.backend_subscribed_count, 2);
        assert_eq!(summary.pending_unsubscribe_count, 1);
        assert_eq!(summary.subscribe_failed_count, 4);
        assert_eq!(summary.unsubscribe_failed_count, 5);
    }

    #[test]
    fn order_book_policy_default_values_are_explicit() {
        let summary = GuiOrderBookPolicySummary::default();
        assert_eq!(summary.active_lease_count, 0);
        assert_eq!(summary.active_symbol_count, 0);
        assert_eq!(summary.backend_subscribed_count, 0);
        assert_eq!(summary.pending_unsubscribe_count, 0);
        assert_eq!(summary.subscribe_failed_count, 0);
        assert_eq!(summary.unsubscribe_failed_count, 0);
    }

    #[test]
    fn order_book_policy_converts_from_daemon_stats() {
        let stats = OrderBookPolicyStats::new(10, 5, 8, 2, 1, 3);
        let summary = GuiOrderBookPolicySummary::from(&stats);
        assert_eq!(summary.active_lease_count, 10);
        assert_eq!(summary.active_symbol_count, 5);
        assert_eq!(summary.backend_subscribed_count, 8);
        assert_eq!(summary.pending_unsubscribe_count, 2);
        assert_eq!(summary.subscribe_failed_count, 1);
        assert_eq!(summary.unsubscribe_failed_count, 3);
    }

    #[test]
    fn ticker_policy_default_values_are_explicit() {
        let summary = GuiTickerPolicySummary::default();
        assert_eq!(summary.active_lease_count, 0);
        assert_eq!(summary.active_symbol_count, 0);
        assert_eq!(summary.backend_subscribed_count, 0);
        assert_eq!(summary.pending_unsubscribe_count, 0);
        assert_eq!(summary.subscribe_failed_count, 0);
        assert_eq!(summary.unsubscribe_failed_count, 0);
    }

    #[test]
    fn ticker_policy_converts_from_daemon_stats() {
        let stats = TickerPolicyStats::new(10, 5, 8, 2, 1, 3);
        let summary = GuiTickerPolicySummary::from(&stats);
        assert_eq!(summary.active_lease_count, 10);
        assert_eq!(summary.active_symbol_count, 5);
        assert_eq!(summary.backend_subscribed_count, 8);
        assert_eq!(summary.pending_unsubscribe_count, 2);
        assert_eq!(summary.subscribe_failed_count, 1);
        assert_eq!(summary.unsubscribe_failed_count, 3);
    }

    #[test]
    fn kline_policy_default_values_are_explicit() {
        let summary = GuiKlinePolicySummary::default();
        assert_eq!(summary.active_lease_count, 0);
        assert_eq!(summary.active_symbol_count, 0);
        assert_eq!(summary.active_symbol_period_count, 0);
        assert_eq!(summary.backend_subscribed_count, 0);
        assert_eq!(summary.pending_unsubscribe_count, 0);
        assert_eq!(summary.subscribe_failed_count, 0);
        assert_eq!(summary.unsubscribe_failed_count, 0);
    }

    #[test]
    fn kline_policy_converts_from_daemon_stats() {
        let stats = KlinePolicyStats::new(10, 5, 8, 3, 2, 1, 4);
        let summary = GuiKlinePolicySummary::from(&stats);
        assert_eq!(summary.active_lease_count, 10);
        assert_eq!(summary.active_symbol_count, 5);
        assert_eq!(summary.active_symbol_period_count, 8);
        assert_eq!(summary.backend_subscribed_count, 3);
        assert_eq!(summary.pending_unsubscribe_count, 2);
        assert_eq!(summary.subscribe_failed_count, 1);
        assert_eq!(summary.unsubscribe_failed_count, 4);
    }

    #[test]
    fn timeline_policy_default_values_are_explicit() {
        let summary = GuiTimelinePolicySummary::default();
        assert_eq!(summary.active_lease_count, 0);
        assert_eq!(summary.active_symbol_count, 0);
        assert_eq!(summary.backend_subscribed_count, 0);
        assert_eq!(summary.pending_unsubscribe_count, 0);
        assert_eq!(summary.subscribe_failed_count, 0);
        assert_eq!(summary.unsubscribe_failed_count, 0);
    }

    #[test]
    fn timeline_policy_converts_from_daemon_stats() {
        let stats = TimelinePolicyStats::new(10, 5, 8, 2, 1, 3);
        let summary = GuiTimelinePolicySummary::from(&stats);
        assert_eq!(summary.active_lease_count, 10);
        assert_eq!(summary.active_symbol_count, 5);
        assert_eq!(summary.backend_subscribed_count, 8);
        assert_eq!(summary.pending_unsubscribe_count, 2);
        assert_eq!(summary.subscribe_failed_count, 1);
        assert_eq!(summary.unsubscribe_failed_count, 3);
    }

    // --- Feed summary tests ---

    #[test]
    fn feed_summary_default_values_are_explicit() {
        let feeds = GuiFeedSummary {
            quote_status: "NotRequested".into(),
            quote_present: false,
            order_book_status: "NotRequested".into(),
            order_book_bids: 0,
            order_book_asks: 0,
            ticker_status: "NotRequested".into(),
            ticker_items: 0,
            candles_status: "NotRequested".into(),
            candles_period: "?".into(),
            candles_items: 0,
            timeline_status: "NotRequested".into(),
            timeline_items: 0,
        };
        assert_eq!(feeds.quote_status, "NotRequested");
        assert!(!feeds.quote_present);
        assert_eq!(feeds.order_book_bids, 0);
        assert_eq!(feeds.ticker_items, 0);
    }

    #[test]
    fn quote_store_upsert_inserts_new_row() {
        let mut store = GuiQuoteStore::default();
        let view = SymbolView {
            symbol: Security::new(Market::Us, "AAPL"),
            display: crate::SymbolDisplay {
                market: "US".into(),
                code: "AAPL".into(),
                name: Some("Apple".into()),
                label: "US.AAPL".into(),
            },
            quote: None,
            feed_status: crate::SymbolFeedStatus {
                basic_quote: crate::FeedDataStatus::NotRequested,
                order_book: crate::FeedDataStatus::NotRequested,
                ticker: crate::FeedDataStatus::NotRequested,
                timeline: crate::FeedDataStatus::NotRequested,
                kline: vec![],
            },
            freshness: None,
            warnings: vec![],
        };
        store.upsert_from_symbol_view(&view, "US.AAPL");
        assert_eq!(store.rows.len(), 1);
        assert_eq!(store.rows["US.AAPL"].label, "US.AAPL");
        assert!(store.rows["US.AAPL"].last_price.is_none());
    }

    #[test]
    fn quote_store_upsert_updates_existing_row() {
        let mut store = GuiQuoteStore::default();
        let view1 = SymbolView {
            symbol: Security::new(Market::Us, "AAPL"),
            display: crate::SymbolDisplay {
                market: "US".into(),
                code: "AAPL".into(),
                name: Some("Apple".into()),
                label: "US.AAPL".into(),
            },
            quote: Some(crate::QuoteView {
                last_price: Some("100.25".into()),
                open_price: None,
                high_price: None,
                low_price: None,
                prev_close_price: None,
                volume: Some(5000),
                turnover: Some("501250.00".into()),
                change: Some("1.25".into()),
                change_rate: Some("1.26".into()),
                update_time: Some("10:00:00".into()),
            }),
            feed_status: crate::SymbolFeedStatus {
                basic_quote: crate::FeedDataStatus::Live,
                order_book: crate::FeedDataStatus::NotRequested,
                ticker: crate::FeedDataStatus::NotRequested,
                timeline: crate::FeedDataStatus::NotRequested,
                kline: vec![],
            },
            freshness: None,
            warnings: vec![],
        };
        store.upsert_from_symbol_view(&view1, "US.AAPL");
        assert_eq!(store.rows["US.AAPL"].last_price.as_deref(), Some("100.25"));
        assert_eq!(store.rows["US.AAPL"].volume, Some(5000));

        let view2 = SymbolView {
            symbol: Security::new(Market::Us, "AAPL"),
            display: view1.display.clone(),
            quote: Some(crate::QuoteView {
                last_price: Some("101.50".into()),
                ..view1.quote.unwrap()
            }),
            feed_status: view1.feed_status.clone(),
            freshness: None,
            warnings: vec![],
        };
        store.upsert_from_symbol_view(&view2, "US.AAPL");
        assert_eq!(store.rows.len(), 1);
        assert_eq!(store.rows["US.AAPL"].last_price.as_deref(), Some("101.50"));
    }

    #[test]
    fn qoute_store_empty_by_default() {
        let store = GuiQuoteStore::default();
        assert!(store.rows.is_empty());
    }

    #[test]
    fn event_diagnostics_default_is_unsubscribed() {
        let diag = GuiEventDiagnostics::default();
        assert!(!diag.subscribed);
        assert_eq!(diag.event_count, 0);
        assert!(diag.last_event_type.is_none());
    }

    // --- Event dispatch tests ---

    fn make_dashboard() -> GuiDashboardData {
        GuiDashboardData {
            socket_path: "/tmp/test.sock".into(),
            status: GuiStatusSummary {
                subscriber_count: 0,
                subscription_count: 0,
                pending_unsubscribe_count: 0,
            },
            basic_quote_policy: GuiBasicQuotePolicySummary::default(),
            order_book_policy: GuiOrderBookPolicySummary::default(),
            ticker_policy: GuiTickerPolicySummary::default(),
            kline_policy: GuiKlinePolicySummary::default(),
            timeline_policy: GuiTimelinePolicySummary::default(),
            event_diag: GuiEventDiagnostics::default(),
            quote_store: GuiQuoteStore::default(),
            watchlist: GuiWatchlistSummary {
                source: "CustomGroupsOnly".into(),
                group_count: 0,
                total_symbols: 0,
                groups: vec![],
                empty_message: None,
            },
            selected_symbol: "US.AAPL".into(),
            selected_security: Security::new(Market::Us, "AAPL"),
            feeds: GuiFeedSummary {
                quote_status: "NotRequested".into(),
                quote_present: false,
                order_book_status: "NotRequested".into(),
                order_book_bids: 0,
                order_book_asks: 0,
                ticker_status: "NotRequested".into(),
                ticker_items: 0,
                candles_status: "NotRequested".into(),
                candles_period: "Min1".into(),
                candles_items: 0,
                timeline_status: "NotRequested".into(),
                timeline_items: 0,
            },
            order_book_store: GuiOrderBookStore::default(),
            ticker_store: GuiTickerStore::default(),
            candles_store: GuiCandlesStore::default(),
            timeline_store: GuiTimelineStore::default(),
        }
    }

    #[test]
    fn apply_event_heartbeat_updates_diagnostics() {
        let mut data = make_dashboard();
        assert_eq!(data.event_diag.event_count, 0);

        apply_event_to_dashboard(
            &crate::IpcEvent::Heartbeat { unix_ms: 42 },
            &mut data,
            KlinePeriod::Min1,
        );

        assert_eq!(data.event_diag.event_count, 1);
        assert!(data.event_diag.last_event_type.is_some());
        assert!(data.event_diag.last_event_time_secs > 0);
    }

    #[test]
    fn apply_event_symbol_view_updated_updates_quote_store() {
        let mut data = make_dashboard();

        let view = crate::SymbolView {
            symbol: Security::new(Market::Us, "AAPL"),
            display: crate::SymbolDisplay {
                market: "US".into(),
                code: "AAPL".into(),
                name: Some("Apple".into()),
                label: "US.AAPL".into(),
            },
            quote: Some(crate::QuoteView {
                last_price: Some("152.00".into()),
                open_price: None,
                high_price: None,
                low_price: None,
                prev_close_price: None,
                volume: Some(5000),
                turnover: Some("760000.00".into()),
                change: Some("1.50".into()),
                change_rate: Some("1.00".into()),
                update_time: Some("11:00".into()),
            }),
            feed_status: crate::SymbolFeedStatus {
                basic_quote: crate::FeedDataStatus::Live,
                order_book: crate::FeedDataStatus::NotRequested,
                ticker: crate::FeedDataStatus::NotRequested,
                timeline: crate::FeedDataStatus::NotRequested,
                kline: vec![],
            },
            freshness: None,
            warnings: vec![],
        };

        apply_event_to_dashboard(
            &crate::IpcEvent::SymbolViewUpdated(view),
            &mut data,
            KlinePeriod::Min1,
        );

        assert!(data.quote_store.rows.contains_key("US.AAPL"));
        assert_eq!(
            data.quote_store.rows["US.AAPL"].last_price.as_deref(),
            Some("152.00")
        );
        assert_eq!(data.event_diag.event_count, 1);
    }

    #[test]
    fn apply_event_order_book_updated_selected_symbol_updates_store() {
        let mut data = make_dashboard();

        let view = crate::OrderBookView {
            symbol: Security::new(Market::Us, "AAPL"),
            bids: vec![],
            asks: vec![],
            update_time: Some("11:00".into()),
            freshness: None,
            status: crate::FeedDataStatus::Live,
        };

        apply_event_to_dashboard(
            &crate::IpcEvent::OrderBookViewUpdated(view),
            &mut data,
            KlinePeriod::Min1,
        );

        assert_eq!(data.order_book_store.status, "Live");
        assert_eq!(data.event_diag.event_count, 1);
    }

    #[test]
    fn apply_event_order_book_updated_non_selected_does_not_update_store() {
        let mut data = make_dashboard();
        data.order_book_store.status = "Live".into();

        let view = crate::OrderBookView {
            symbol: Security::new(Market::Us, "NVDA"),
            bids: vec![],
            asks: vec![],
            update_time: None,
            freshness: None,
            status: crate::FeedDataStatus::NotRequested,
        };

        apply_event_to_dashboard(
            &crate::IpcEvent::OrderBookViewUpdated(view),
            &mut data,
            KlinePeriod::Min1,
        );

        // Store should still have Live from before (unchanged)
        assert_eq!(data.order_book_store.status, "Live");
        // Diagnostics still updated
        assert_eq!(data.event_diag.event_count, 1);
    }

    #[test]
    fn apply_event_candles_matching_period_updates_store() {
        let mut data = make_dashboard();

        let view = crate::CandlesView {
            symbol: Security::new(Market::Us, "AAPL"),
            period: KlinePeriod::Min1,
            items: vec![],
            freshness: None,
            status: crate::FeedDataStatus::Live,
        };

        apply_event_to_dashboard(
            &crate::IpcEvent::CandlesViewUpdated(view),
            &mut data,
            KlinePeriod::Min1,
        );

        assert_eq!(data.candles_store.status, "Live");
    }

    #[test]
    fn apply_event_candles_non_matching_period_does_not_update_store() {
        let mut data = make_dashboard();
        data.candles_store.status = "Live".into();

        let view = crate::CandlesView {
            symbol: Security::new(Market::Us, "AAPL"),
            period: KlinePeriod::Day,
            items: vec![],
            freshness: None,
            status: crate::FeedDataStatus::NotRequested,
        };

        apply_event_to_dashboard(
            &crate::IpcEvent::CandlesViewUpdated(view),
            &mut data,
            KlinePeriod::Min1,
        );

        // Store should still be Live (unchanged, period didn't match)
        assert_eq!(data.candles_store.status, "Live");
        // Diagnostics still updated
        assert_eq!(data.event_diag.event_count, 1);
    }

    #[test]
    fn apply_event_timeline_updated_selected_symbol_updates_store() {
        let mut data = make_dashboard();

        let view = crate::TimelineView {
            symbol: Security::new(Market::Us, "AAPL"),
            items: vec![],
            freshness: None,
            status: crate::FeedDataStatus::Live,
        };

        apply_event_to_dashboard(
            &crate::IpcEvent::TimelineViewUpdated(view),
            &mut data,
            KlinePeriod::Min1,
        );

        assert_eq!(data.timeline_store.status, "Live");
        assert_eq!(data.event_diag.event_count, 1);
    }

    #[test]
    fn apply_event_ticker_updated_selected_symbol_updates_store() {
        let mut data = make_dashboard();

        let view = crate::TickerView {
            symbol: Security::new(Market::Us, "AAPL"),
            items: vec![],
            freshness: None,
            status: crate::FeedDataStatus::Live,
        };

        apply_event_to_dashboard(
            &crate::IpcEvent::TickerViewUpdated(view),
            &mut data,
            KlinePeriod::Min1,
        );

        assert_eq!(data.ticker_store.status, "Live");
        assert_eq!(data.event_diag.event_count, 1);
    }

    // --- Watchlist input helper tests ---

    #[test]
    fn can_submit_whitespace_only_returns_false() {
        assert!(!can_submit_watchlist_input("", false));
        assert!(!can_submit_watchlist_input("  ", false));
        assert!(!can_submit_watchlist_input("\t\n", false));
    }

    #[test]
    fn can_submit_non_empty_returns_true() {
        assert!(can_submit_watchlist_input("AAPL", false));
        assert!(can_submit_watchlist_input(" US.AAPL ", false));
        assert!(can_submit_watchlist_input("HK.00700", false));
    }

    #[test]
    fn can_submit_blocked_by_pending() {
        assert!(!can_submit_watchlist_input("AAPL", true));
        assert!(!can_submit_watchlist_input("NVDA", true));
        // Whitespace also blocked, but pending takes precedence
        assert!(!can_submit_watchlist_input("", true));
    }

    #[test]
    fn clear_input_state_clears_both() {
        let mut input = "AAPL".to_string();
        let mut error = Some("旧错误".to_string());
        watchlist_clear_input_state(&mut input, &mut error);
        assert_eq!(input, "");
        assert_eq!(error, None);
    }

    #[test]
    fn clear_input_state_clears_input_only() {
        let mut input = "TEST".to_string();
        let mut error: Option<String> = None;
        watchlist_clear_input_state(&mut input, &mut error);
        assert_eq!(input, "");
        assert_eq!(error, None);
    }

    #[test]
    fn clear_input_state_clears_error_only() {
        let mut input = String::new();
        let mut error = Some("错误".to_string());
        watchlist_clear_input_state(&mut input, &mut error);
        assert_eq!(input, "");
        assert_eq!(error, None);
    }

    #[test]
    fn empty_error_chinese_text() {
        assert_eq!(watchlist_input_empty_error(), "请输入代码");
    }

    #[test]
    fn input_placeholder_chinese_text() {
        assert_eq!(watchlist_input_placeholder(), "输入代码");
    }

    #[test]
    fn add_button_label_default_chinese() {
        assert_eq!(watchlist_add_button_label(false), "添加");
    }

    #[test]
    fn add_button_label_pending_chinese() {
        assert_eq!(watchlist_add_button_label(true), "添加中...");
    }

    #[test]
    fn clear_button_label_chinese() {
        assert_eq!(watchlist_clear_button_label(), "清空");
    }

    #[test]
    fn empty_watchlist_onboarding_chinese() {
        assert_eq!(
            empty_watchlist_onboarding_text(),
            "暂无自选，输入代码后点击添加或按回车"
        );
    }

    // --- Keyboard navigation helper tests ---

    fn make_selectable(label: &str, selected: bool) -> GuiSelectableSymbol {
        let (market, code) = if let Some(code) = label.strip_prefix("US.") {
            (Market::Us, code.to_string())
        } else if let Some(code) = label.strip_prefix("HK.") {
            (Market::Hk, code.to_string())
        } else {
            (Market::Us, label.to_string())
        };
        GuiSelectableSymbol {
            security: Security::new(market, code),
            label: label.to_string(),
            selected,
        }
    }

    #[test]
    fn flatten_symbols_empty() {
        let wl = GuiWatchlistSummary {
            source: "test".into(),
            group_count: 0,
            total_symbols: 0,
            groups: vec![],
            empty_message: None,
        };
        assert!(flatten_watchlist_symbols(&wl).is_empty());
    }

    #[test]
    fn flatten_symbols_collects_all_groups() {
        let wl = GuiWatchlistSummary {
            source: "test".into(),
            group_count: 2,
            total_symbols: 3,
            groups: vec![
                GuiWatchlistGroupSummary {
                    name: "G1".into(),
                    symbol_count: 2,
                    symbols_preview: vec![
                        make_selectable("US.AAPL", false),
                        make_selectable("US.NVDA", false),
                    ],
                    truncated: false,
                },
                GuiWatchlistGroupSummary {
                    name: "G2".into(),
                    symbol_count: 1,
                    symbols_preview: vec![make_selectable("US.MSFT", false)],
                    truncated: false,
                },
            ],
            empty_message: None,
        };
        let flat = flatten_watchlist_symbols(&wl);
        assert_eq!(flat.len(), 3);
        assert_eq!(flat[0].label, "US.AAPL");
        assert_eq!(flat[1].label, "US.NVDA");
        assert_eq!(flat[2].label, "US.MSFT");
    }

    #[test]
    fn next_on_empty_list_returns_none() {
        let rows: Vec<GuiSelectableSymbol> = vec![];
        let current = Some(Security::new(Market::Us, "AAPL"));
        assert_eq!(watchlist_next_symbol(current.as_ref(), &rows), None);
        // No current, empty list
        assert_eq!(watchlist_next_symbol(None, &rows), None);
    }

    #[test]
    fn previous_on_empty_list_returns_none() {
        let rows: Vec<GuiSelectableSymbol> = vec![];
        let current = Some(Security::new(Market::Us, "AAPL"));
        assert_eq!(watchlist_previous_symbol(current.as_ref(), &rows), None);
    }

    #[test]
    fn next_from_middle_returns_next() {
        let nvda = Security::new(Market::Us, "NVDA");
        let msft = Security::new(Market::Us, "MSFT");
        let rows = vec![
            make_selectable("US.AAPL", false),
            make_selectable("US.NVDA", true),
            make_selectable("US.MSFT", false),
        ];
        assert_eq!(watchlist_next_symbol(Some(&nvda), &rows), Some(&msft));
    }

    #[test]
    fn previous_from_middle_returns_previous() {
        let nvda = Security::new(Market::Us, "NVDA");
        let aapl = Security::new(Market::Us, "AAPL");
        let rows = vec![
            make_selectable("US.AAPL", false),
            make_selectable("US.NVDA", true),
            make_selectable("US.MSFT", false),
        ];
        assert_eq!(watchlist_previous_symbol(Some(&nvda), &rows), Some(&aapl));
    }

    #[test]
    fn next_at_end_clamps_to_end() {
        let nvda = Security::new(Market::Us, "NVDA");
        let rows = vec![
            make_selectable("US.AAPL", false),
            make_selectable("US.NVDA", true),
        ];
        assert_eq!(
            watchlist_next_symbol(Some(&nvda), &rows),
            Some(&nvda) // clamped at end
        );
    }

    #[test]
    fn previous_at_start_returns_first() {
        let aapl = Security::new(Market::Us, "AAPL");
        let rows = vec![
            make_selectable("US.AAPL", true),
            make_selectable("US.NVDA", false),
        ];
        assert_eq!(
            watchlist_previous_symbol(Some(&aapl), &rows),
            Some(&aapl) // clamped at start
        );
    }

    #[test]
    fn next_with_no_selection_picks_first() {
        let aapl = Security::new(Market::Us, "AAPL");
        let rows = vec![
            make_selectable("US.AAPL", false),
            make_selectable("US.NVDA", false),
        ];
        assert_eq!(watchlist_next_symbol(None, &rows), Some(&aapl));
    }

    #[test]
    fn previous_with_no_selection_picks_first() {
        let aapl = Security::new(Market::Us, "AAPL");
        let rows = vec![
            make_selectable("US.AAPL", false),
            make_selectable("US.NVDA", false),
        ];
        assert_eq!(watchlist_previous_symbol(None, &rows), Some(&aapl));
    }

    #[test]
    fn can_remove_blocked_when_input_non_empty() {
        let selected = Some(Security::new(Market::Us, "AAPL"));
        let pending = std::collections::HashSet::new();
        let rows = vec![make_selectable("US.AAPL", true)];
        assert!(!can_remove_selected(
            "AAPL",
            selected.as_ref(),
            &pending,
            &rows
        ));
    }

    #[test]
    fn can_remove_blocked_when_no_selection() {
        let pending = std::collections::HashSet::new();
        let rows = vec![make_selectable("US.AAPL", true)];
        assert!(!can_remove_selected("", None, &pending, &rows));
    }

    #[test]
    fn can_remove_blocked_when_pending() {
        let aapl = Security::new(Market::Us, "AAPL");
        let mut pending = std::collections::HashSet::new();
        pending.insert(aapl.clone());
        let rows = vec![make_selectable("US.AAPL", true)];
        assert!(!can_remove_selected("", Some(&aapl), &pending, &rows));
    }

    #[test]
    fn can_remove_blocked_when_not_in_rows() {
        let aapl = Security::new(Market::Us, "AAPL");
        let pending = std::collections::HashSet::new();
        let rows: Vec<GuiSelectableSymbol> = vec![];
        assert!(!can_remove_selected("", Some(&aapl), &pending, &rows));
    }

    #[test]
    fn can_remove_allowed_for_selected_in_list() {
        let aapl = Security::new(Market::Us, "AAPL");
        let pending = std::collections::HashSet::new();
        let rows = vec![make_selectable("US.AAPL", true)];
        assert!(can_remove_selected("", Some(&aapl), &pending, &rows));
    }

    #[test]
    fn can_remove_blocked_by_whitespace_input() {
        // Whitespace-only input must block remove (treated as non-empty for safety).
        let aapl = Security::new(Market::Us, "AAPL");
        let pending = std::collections::HashSet::new();
        let rows = vec![make_selectable("US.AAPL", true)];
        assert!(
            !can_remove_selected("  ", Some(&aapl), &pending, &rows),
            "whitespace-only input must block remove"
        );
        assert!(
            !can_remove_selected("\t", Some(&aapl), &pending, &rows),
            "tab input must block remove"
        );
    }

    // --- Chart hover formatting tests ---

    fn make_candle_row(
        time: &str,
        open: &str,
        high: &str,
        low: &str,
        close: &str,
        volume: i64,
    ) -> GuiCandleRowView {
        GuiCandleRowView {
            time: time.into(),
            open: open.into(),
            high: high.into(),
            low: low.into(),
            close: close.into(),
            volume,
            turnover_label: String::new(),
        }
    }

    fn make_timeline_row(
        time: &str,
        price: &str,
        volume: &str,
        avg_price: &str,
    ) -> GuiTimelineRowView {
        GuiTimelineRowView {
            time: time.into(),
            price: price.into(),
            volume_label: volume.into(),
            avg_price_label: avg_price.into(),
        }
    }

    #[test]
    fn format_candle_detail_uses_chinese_labels() {
        let row = make_candle_row("10:30", "189.75", "189.90", "189.60", "189.84", 1324500);
        let detail = format_candle_hover_detail(&row);
        assert!(detail.contains("K线:"), "should start with K线 label");
        assert!(detail.contains("10:30"));
        assert!(detail.contains("开"));
        assert!(detail.contains("高"));
        assert!(detail.contains("低"));
        assert!(detail.contains("收"));
        assert!(detail.contains("量"));
        assert!(detail.contains("189.75"));
        assert!(detail.contains("189.90"));
        assert!(detail.contains("189.60"));
        assert!(detail.contains("189.84"));
        assert!(detail.contains("1324500"));
    }

    #[test]
    fn format_timeline_detail_uses_chinese_labels() {
        let row = make_timeline_row("10:30", "189.75", "132.45万", "189.60");
        let detail = format_timeline_hover_detail(&row);
        assert!(detail.contains("分时:"), "should start with 分时 label");
        assert!(detail.contains("10:30"));
        assert!(detail.contains("价格"));
        assert!(detail.contains("均价"));
        assert!(detail.contains("成交量"));
        assert!(detail.contains("189.75"));
        assert!(detail.contains("132.45万"));
        assert!(detail.contains("189.60"));
    }

    #[test]
    fn get_candle_row_invalid_index_returns_none() {
        let store = GuiCandlesStore::default();
        assert_eq!(get_candle_row(&store, 0), None);
        assert_eq!(get_candle_row(&store, 5), None);
    }

    #[test]
    fn get_timeline_row_invalid_index_returns_none() {
        let store = GuiTimelineStore::default();
        assert_eq!(get_timeline_row(&store, 0), None);
        assert_eq!(get_timeline_row(&store, 5), None);
    }

    #[test]
    fn get_candle_row_valid_index_returns_row() {
        let mut store = GuiCandlesStore::default();
        store
            .items
            .push(make_candle_row("10:00", "100", "101", "99", "100.5", 1000));
        assert_eq!(
            get_candle_row(&store, 0).map(|r| &r.time[..]),
            Some("10:00")
        );
    }

    #[test]
    fn get_timeline_row_valid_index_returns_row() {
        let mut store = GuiTimelineStore::default();
        store
            .items
            .push(make_timeline_row("10:00", "100", "1000", "99.5"));
        assert_eq!(
            get_timeline_row(&store, 0).map(|r| &r.time[..]),
            Some("10:00")
        );
    }

    // --- Bottom hover context text tests ---

    fn make_hover_candle(index: usize) -> ChartHoverSelection {
        ChartHoverSelection {
            kind: ChartHoverKind::Candle,
            index,
        }
    }

    fn make_hover_timeline(index: usize) -> ChartHoverSelection {
        ChartHoverSelection {
            kind: ChartHoverKind::Timeline,
            index,
        }
    }

    #[test]
    fn bottom_context_no_hover_shows_neutral() {
        let text = bottom_hover_context_text(
            BottomDataTab::Candles,
            None,
            &GuiCandlesStore::default(),
            &GuiTimelineStore::default(),
        );
        assert_eq!(text, "当前悬停: --");
    }

    #[test]
    fn bottom_context_candle_hover_candles_tab_shows_detail() {
        let mut store = GuiCandlesStore::default();
        store.items.push(make_candle_row(
            "10:30", "189.75", "189.90", "189.60", "189.84", 1324500,
        ));
        let hover = make_hover_candle(0);
        let text = bottom_hover_context_text(
            BottomDataTab::Candles,
            Some(&hover),
            &store,
            &GuiTimelineStore::default(),
        );
        assert!(text.contains("当前悬停:"));
        assert!(text.contains("K线:"));
        assert!(text.contains("10:30"));
    }

    #[test]
    fn bottom_context_timeline_hover_timeline_tab_shows_detail() {
        let mut store = GuiTimelineStore::default();
        store
            .items
            .push(make_timeline_row("10:30", "189.75", "132.45万", "189.60"));
        let hover = make_hover_timeline(0);
        let text = bottom_hover_context_text(
            BottomDataTab::Timeline,
            Some(&hover),
            &GuiCandlesStore::default(),
            &store,
        );
        assert!(text.contains("当前悬停:"));
        assert!(text.contains("分时:"));
        assert!(text.contains("10:30"));
    }

    #[test]
    fn bottom_context_mismatched_tab_shows_neutral() {
        let mut cstore = GuiCandlesStore::default();
        cstore.items.push(make_candle_row(
            "10:30", "189.75", "189.90", "189.60", "189.84", 1324500,
        ));
        let hover = make_hover_candle(0);
        // Candle hover + Timeline tab = neutral
        let text = bottom_hover_context_text(
            BottomDataTab::Timeline,
            Some(&hover),
            &cstore,
            &GuiTimelineStore::default(),
        );
        assert_eq!(text, "当前悬停: --");

        // Timeline hover + Candles tab = neutral
        let mut tstore = GuiTimelineStore::default();
        tstore
            .items
            .push(make_timeline_row("10:30", "189.75", "132.45万", "189.60"));
        let hover2 = make_hover_timeline(0);
        let text2 = bottom_hover_context_text(
            BottomDataTab::Candles,
            Some(&hover2),
            &GuiCandlesStore::default(),
            &tstore,
        );
        assert_eq!(text2, "当前悬停: --");
    }

    #[test]
    fn bottom_context_invalid_index_shows_neutral() {
        let store = GuiCandlesStore::default();
        let hover = make_hover_candle(999);
        let text = bottom_hover_context_text(
            BottomDataTab::Candles,
            Some(&hover),
            &store,
            &GuiTimelineStore::default(),
        );
        assert_eq!(text, "当前悬停: --");

        let tstore = GuiTimelineStore::default();
        let hover2 = make_hover_timeline(999);
        let text2 = bottom_hover_context_text(
            BottomDataTab::Timeline,
            Some(&hover2),
            &GuiCandlesStore::default(),
            &tstore,
        );
        assert_eq!(text2, "当前悬停: --");
    }

    // --- Formatting consistency tests ---

    #[test]
    fn bottom_candle_context_includes_center_detail_prefixed() {
        let mut store = GuiCandlesStore::default();
        store.items.push(make_candle_row(
            "10:30", "189.75", "189.90", "189.60", "189.84", 1324500,
        ));
        let hover = make_hover_candle(0);
        let center_detail = format_candle_hover_detail(&store.items[0]);
        let bottom_text = bottom_hover_context_text(
            BottomDataTab::Candles,
            Some(&hover),
            &store,
            &GuiTimelineStore::default(),
        );
        // Bottom text should be "当前悬停: " + center detail
        assert_eq!(bottom_text, format!("当前悬停: {}", center_detail));
    }

    #[test]
    fn bottom_timeline_context_includes_center_detail_prefixed() {
        let mut store = GuiTimelineStore::default();
        store
            .items
            .push(make_timeline_row("10:30", "189.75", "132.45万", "189.60"));
        let hover = make_hover_timeline(0);
        let center_detail = format_timeline_hover_detail(&store.items[0]);
        let bottom_text = bottom_hover_context_text(
            BottomDataTab::Timeline,
            Some(&hover),
            &GuiCandlesStore::default(),
            &store,
        );
        assert_eq!(bottom_text, format!("当前悬停: {}", center_detail));
    }

    // --- Candle visible window tests ---

    #[test]
    fn visible_window_default_is_120() {
        assert_eq!(CandleVisibleWindow::default(), CandleVisibleWindow::Last120);
    }

    #[test]
    fn visible_window_labels_are_chinese() {
        assert_eq!(CandleVisibleWindow::Last60.label(), "60根");
        assert_eq!(CandleVisibleWindow::Last120.label(), "120根");
        assert_eq!(CandleVisibleWindow::Last240.label(), "240根");
        assert_eq!(CandleVisibleWindow::All.label(), "全部");
    }

    #[test]
    fn visible_window_row_limits() {
        assert_eq!(CandleVisibleWindow::Last60.row_limit(), Some(60));
        assert_eq!(CandleVisibleWindow::Last120.row_limit(), Some(120));
        assert_eq!(CandleVisibleWindow::Last240.row_limit(), Some(240));
        assert_eq!(CandleVisibleWindow::All.row_limit(), None);
    }

    #[test]
    fn visible_range_fewer_rows_than_limit_starts_at_0() {
        let range = visible_candle_range(10, Some(120));
        assert_eq!(range, 0..10);
    }

    #[test]
    fn visible_range_more_rows_than_limit_uses_latest() {
        let range = visible_candle_range(200, Some(120));
        assert_eq!(range, 80..200);
    }

    #[test]
    fn visible_range_all_includes_all_rows() {
        let range = visible_candle_range(500, None);
        assert_eq!(range, 0..500);
    }

    #[test]
    fn visible_range_empty_store_is_empty() {
        let range = visible_candle_range(0, Some(120));
        assert_eq!(range, 0..0);
    }

    #[test]
    fn visible_range_exactly_equal_starts_at_0() {
        assert_eq!(visible_candle_range(60, Some(60)), 0..60);
        assert_eq!(visible_candle_range(120, Some(120)), 0..120);
        assert_eq!(visible_candle_range(240, Some(240)), 0..240);
    }

    #[test]
    fn visible_range_limit_zero_not_valid_api() {
        // Some(0) is not a valid public API value (no CandleVisibleWindow
        // produces Some(0)). The function handles it gracefully by producing
        // an empty range (visible_count=0, start=total).
        let range = visible_candle_range(100, Some(0));
        assert_eq!(range, 100..100, "Some(0) produces empty range");
    }

    // --- Global hover index tests ---

    #[test]
    fn global_index_500_rows_last60_first_bucket() {
        // 500 rows, limit 60 -> start=440, visible=60
        // x=0 in 600px plot with 60 candles -> spacing=10, bucket 0 -> vis_idx=0
        let idx = visible_candle_global_index_from_x(0.0, 500, Some(60), 600.0);
        assert_eq!(idx, Some(440));
    }

    #[test]
    fn global_index_500_rows_last120_first_bucket() {
        // 500 rows, limit 120 -> start=380, visible=120
        let idx = visible_candle_global_index_from_x(0.0, 500, Some(120), 600.0);
        assert_eq!(idx, Some(380));
    }

    #[test]
    fn global_index_500_rows_last240_first_bucket() {
        let idx = visible_candle_global_index_from_x(0.0, 500, Some(240), 600.0);
        assert_eq!(idx, Some(260));
    }

    #[test]
    fn global_index_500_rows_all_first_bucket() {
        let idx = visible_candle_global_index_from_x(0.0, 500, None, 600.0);
        assert_eq!(idx, Some(0));
    }

    #[test]
    fn global_index_100_rows_last240_first_bucket() {
        // 100 rows, limit 240 -> start=0, visible=100
        let idx = visible_candle_global_index_from_x(0.0, 100, Some(240), 600.0);
        assert_eq!(idx, Some(0));
    }

    #[test]
    fn global_index_empty_rows_returns_none() {
        let idx = visible_candle_global_index_from_x(50.0, 0, Some(120), 600.0);
        assert_eq!(idx, None);
    }

    #[test]
    fn global_index_rightmost_bucket_returns_last_global() {
        // 500 rows, limit 120 -> start=380, visible=120, last vis_idx=119
        // x=600 (right edge) should map to last visible
        let idx = visible_candle_global_index_from_x(600.0, 500, Some(120), 600.0);
        assert_eq!(idx, Some(380 + 119));
    }

    #[test]
    fn global_index_out_of_bounds_left_returns_none() {
        let idx = visible_candle_global_index_from_x(-1.0, 500, Some(120), 600.0);
        assert_eq!(idx, None);
    }

    #[test]
    fn global_index_out_of_bounds_right_returns_none() {
        let idx = visible_candle_global_index_from_x(601.0, 500, Some(120), 600.0);
        assert_eq!(idx, None);
    }

    #[test]
    fn global_index_zero_width_returns_none() {
        let idx = visible_candle_global_index_from_x(50.0, 500, Some(120), 0.0);
        assert_eq!(idx, None);
    }

    // --- Chart reference lines tests ---

    fn make_quote_row(last: Option<&str>, prev_close: Option<&str>) -> QuoteRowView {
        QuoteRowView {
            symbol: Security::new(Market::Us, "AAPL"),
            label: "US.AAPL".into(),
            last_price: last.map(|s| s.to_string()),
            change: None,
            change_rate: None,
            volume: None,
            turnover: None,
            update_time: None,
            status: "Live".into(),
            prev_close_price: prev_close.map(|s| s.to_string()),
        }
    }

    #[test]
    fn ref_lines_default_are_none() {
        let lines = ChartReferenceLines::default();
        assert_eq!(lines.last_price, None);
        assert_eq!(lines.previous_close, None);
    }

    #[test]
    fn ref_lines_quote_last_price_wins() {
        let mut qs = GuiQuoteStore::default();
        qs.rows
            .insert("US.AAPL".into(), make_quote_row(Some("150.25"), None));
        let lines = derive_reference_lines(
            "US.AAPL",
            &qs,
            &GuiTimelineStore::default(),
            &GuiCandlesStore::default(),
        );
        assert!((lines.last_price.unwrap() - 150.25).abs() < 0.001);
        assert_eq!(lines.previous_close, None);
    }

    #[test]
    fn ref_lines_timeline_fallback() {
        let mut ts = GuiTimelineStore::default();
        ts.items
            .push(make_timeline_row("10:30", "151.00", "1000", "150.50"));
        let lines = derive_reference_lines(
            "US.AAPL",
            &GuiQuoteStore::default(),
            &ts,
            &GuiCandlesStore::default(),
        );
        assert!((lines.last_price.unwrap() - 151.00).abs() < 0.001);
    }

    #[test]
    fn ref_lines_candle_fallback() {
        let mut cs = GuiCandlesStore::default();
        cs.items.push(make_candle_row(
            "10:30", "149.00", "152.00", "148.50", "150.75", 1000,
        ));
        let lines = derive_reference_lines(
            "US.AAPL",
            &GuiQuoteStore::default(),
            &GuiTimelineStore::default(),
            &cs,
        );
        assert!((lines.last_price.unwrap() - 150.75).abs() < 0.001);
    }

    #[test]
    fn ref_lines_quote_prev_close_available() {
        let mut qs = GuiQuoteStore::default();
        qs.rows.insert(
            "US.AAPL".into(),
            make_quote_row(Some("150.25"), Some("148.00")),
        );
        let lines = derive_reference_lines(
            "US.AAPL",
            &qs,
            &GuiTimelineStore::default(),
            &GuiCandlesStore::default(),
        );
        assert!((lines.last_price.unwrap() - 150.25).abs() < 0.001);
        assert!((lines.previous_close.unwrap() - 148.00).abs() < 0.001);
    }

    #[test]
    fn ref_lines_missing_data_returns_none() {
        let lines = derive_reference_lines(
            "US.AAPL",
            &GuiQuoteStore::default(),
            &GuiTimelineStore::default(),
            &GuiCandlesStore::default(),
        );
        assert_eq!(lines.last_price, None);
        assert_eq!(lines.previous_close, None);
    }

    #[test]
    fn ref_lines_invalid_quote_falls_back_to_timeline() {
        // Quote has non-numeric last_price — should fall through to timeline
        let mut qs = GuiQuoteStore::default();
        qs.rows
            .insert("US.AAPL".into(), make_quote_row(Some("not_a_number"), None));
        let mut ts = GuiTimelineStore::default();
        ts.items
            .push(make_timeline_row("10:30", "152.00", "1000", "151.00"));
        let lines = derive_reference_lines("US.AAPL", &qs, &ts, &GuiCandlesStore::default());
        assert!(
            (lines.last_price.unwrap() - 152.00).abs() < 0.001,
            "invalid quote should fall back to timeline price"
        );
    }

    #[test]
    fn ref_lines_invalid_timeline_falls_back_to_candle() {
        let mut ts = GuiTimelineStore::default();
        ts.items
            .push(make_timeline_row("10:30", "not_a_number", "1000", "151.00"));
        let mut cs = GuiCandlesStore::default();
        cs.items.push(make_candle_row(
            "10:30", "149.00", "152.00", "148.50", "151.50", 1000,
        ));
        let lines = derive_reference_lines("US.AAPL", &GuiQuoteStore::default(), &ts, &cs);
        assert!(
            (lines.last_price.unwrap() - 151.50).abs() < 0.001,
            "invalid timeline should fall back to candle close"
        );
    }

    #[test]
    fn ref_lines_invalid_prev_close_returns_none() {
        let mut qs = GuiQuoteStore::default();
        qs.rows.insert(
            "US.AAPL".into(),
            make_quote_row(Some("150.00"), Some("not_a_number")),
        );
        let lines = derive_reference_lines(
            "US.AAPL",
            &qs,
            &GuiTimelineStore::default(),
            &GuiCandlesStore::default(),
        );
        assert!((lines.last_price.unwrap() - 150.00).abs() < 0.001);
        assert_eq!(
            lines.previous_close, None,
            "invalid prev_close should be None"
        );
    }

    // --- Reference line y-mapping tests ---

    #[test]
    fn ref_line_y_inside_scale_returns_some() {
        let y = reference_line_y(100.0, 90.0, 20.0, 200.0);
        assert!(y.is_some());
        // price=100 in [90..110] range, ratio=0.5, y=200-(0.5*200)=100
        assert!((y.unwrap() - 100.0).abs() < 0.001);
    }

    #[test]
    fn ref_line_y_below_min_returns_none() {
        assert_eq!(reference_line_y(85.0, 90.0, 20.0, 200.0), None);
    }

    #[test]
    fn ref_line_y_above_max_returns_none() {
        assert_eq!(reference_line_y(115.0, 90.0, 20.0, 200.0), None);
    }

    #[test]
    fn ref_line_y_exact_min_returns_bottom() {
        let y = reference_line_y(90.0, 90.0, 20.0, 200.0);
        assert!(y.unwrap() > 199.0); // bottom of chart
    }

    #[test]
    fn ref_line_y_exact_max_returns_top() {
        let y = reference_line_y(110.0, 90.0, 20.0, 200.0);
        assert!(y.unwrap() < 1.0); // top of chart
    }

    #[test]
    fn ref_line_y_equal_min_max_returns_none() {
        assert_eq!(reference_line_y(100.0, 100.0, 0.0, 200.0), None);
    }

    #[test]
    fn ref_line_y_nan_price_returns_none() {
        assert_eq!(reference_line_y(f64::NAN, 90.0, 20.0, 200.0), None);
    }

    #[test]
    fn ref_line_y_infinite_price_returns_none() {
        assert_eq!(reference_line_y(f64::INFINITY, 90.0, 20.0, 200.0), None);
    }

    #[test]
    fn ref_line_y_zero_height_returns_none() {
        assert_eq!(reference_line_y(100.0, 90.0, 20.0, 0.0), None);
        assert_eq!(reference_line_y(100.0, 90.0, 20.0, -1.0), None);
    }

    // --- Reference line legend tests ---

    fn make_legend_quote(
        last_price: Option<&str>,
        prev_close: Option<&str>,
    ) -> (GuiQuoteStore, GuiTimelineStore, GuiCandlesStore) {
        let mut qs = GuiQuoteStore::default();
        if last_price.is_some() || prev_close.is_some() {
            qs.rows
                .insert("US.AAPL".into(), make_quote_row(last_price, prev_close));
        }
        (qs, GuiTimelineStore::default(), GuiCandlesStore::default())
    }

    fn make_legend_timeline(price: &str) -> (GuiQuoteStore, GuiTimelineStore, GuiCandlesStore) {
        let mut ts = GuiTimelineStore::default();
        ts.items
            .push(make_timeline_row("10:30", price, "1000", "150.00"));
        (GuiQuoteStore::default(), ts, GuiCandlesStore::default())
    }

    fn make_legend_candle(close: &str) -> (GuiQuoteStore, GuiTimelineStore, GuiCandlesStore) {
        let mut cs = GuiCandlesStore::default();
        cs.items.push(make_candle_row(
            "10:30", "149.00", "152.00", "148.50", close, 1000,
        ));
        (GuiQuoteStore::default(), GuiTimelineStore::default(), cs)
    }

    #[test]
    fn legend_quote_source_shows_baojia() {
        let (qs, ts, cs) = make_legend_quote(Some("189.75"), Some("188.20"));
        let legend = derive_reference_line_legend("US.AAPL", &qs, &ts, &cs);
        let text = reference_line_legend_text(&legend);
        assert!(text.contains("现价 189.75"));
        assert!(text.contains("报价"));
        assert!(text.contains("昨收 188.20"));
    }

    #[test]
    fn legend_timeline_source_shows_fenshi() {
        let (qs, ts, cs) = make_legend_timeline("190.00");
        let legend = derive_reference_line_legend("US.AAPL", &qs, &ts, &cs);
        let text = reference_line_legend_text(&legend);
        assert!(text.contains("现价 190.00"));
        assert!(text.contains("分时"));
        assert!(text.contains("昨收 --"));
    }

    #[test]
    fn legend_candle_source_shows_k_line() {
        let (qs, ts, cs) = make_legend_candle("189.50");
        let legend = derive_reference_line_legend("US.AAPL", &qs, &ts, &cs);
        let text = reference_line_legend_text(&legend);
        assert!(text.contains("现价 189.50"));
        assert!(text.contains("K线"));
        assert!(text.contains("昨收 --"));
    }

    #[test]
    fn legend_missing_last_price_shows_dash() {
        let legend = derive_reference_line_legend(
            "US.AAPL",
            &GuiQuoteStore::default(),
            &GuiTimelineStore::default(),
            &GuiCandlesStore::default(),
        );
        let text = reference_line_legend_text(&legend);
        assert!(text.contains("现价 --"));
        assert!(text.contains("昨收 --"));
    }

    #[test]
    fn legend_missing_prev_close_shows_dash() {
        let (qs, ts, cs) = make_legend_quote(Some("189.75"), None);
        let legend = derive_reference_line_legend("US.AAPL", &qs, &ts, &cs);
        let text = reference_line_legend_text(&legend);
        assert!(text.contains("现价 189.75"));
        assert!(text.contains("昨收 --"));
    }

    #[test]
    fn legend_uses_chinese_labels_exactly() {
        let (qs, ts, cs) = make_legend_quote(Some("100.00"), Some("99.00"));
        let legend = derive_reference_line_legend("US.AAPL", &qs, &ts, &cs);
        let text = reference_line_legend_text(&legend);
        assert!(text.starts_with("参考线:"));
        assert!(text.contains("现价"));
        assert!(text.contains("昨收"));
        assert!(text.contains("报价"));
    }

    #[test]
    fn legend_invalid_quote_fallthrough_source_correct() {
        // Non-numeric quote price falls through to timeline
        let mut qs = GuiQuoteStore::default();
        qs.rows
            .insert("US.AAPL".into(), make_quote_row(Some("not_a_number"), None));
        let mut ts = GuiTimelineStore::default();
        ts.items
            .push(make_timeline_row("10:30", "191.00", "1000", "150.00"));
        let legend = derive_reference_line_legend("US.AAPL", &qs, &ts, &GuiCandlesStore::default());
        let text = reference_line_legend_text(&legend);
        assert!(text.contains("现价 191.00"));
        assert!(text.contains("分时"), "fallback should show 分时 source");
    }

    #[test]
    fn legend_invalid_prev_close_shows_dash() {
        let mut qs = GuiQuoteStore::default();
        qs.rows.insert(
            "US.AAPL".into(),
            make_quote_row(Some("100.00"), Some("not_a_number")),
        );
        let legend = derive_reference_line_legend(
            "US.AAPL",
            &qs,
            &GuiTimelineStore::default(),
            &GuiCandlesStore::default(),
        );
        let text = reference_line_legend_text(&legend);
        assert!(text.contains("现价 100.00"));
        assert!(
            text.contains("昨收 --"),
            "invalid prev_close should show --"
        );
    }

    // --- Legend/drawing consistency tests ---

    #[test]
    fn draw_legend_quote_consistency() {
        let (qs, ts, cs) = make_legend_quote(Some("189.75"), Some("188.20"));
        let draw = derive_reference_lines("US.AAPL", &qs, &ts, &cs);
        let legend = derive_reference_line_legend("US.AAPL", &qs, &ts, &cs);
        assert!((draw.last_price.unwrap() - legend.last_price.unwrap().value).abs() < 0.001);
        assert!(draw.last_price.unwrap() - 189.75 < 0.001);
        assert_eq!(
            legend.last_price.unwrap().source,
            ReferenceLineSource::Quote
        );
        assert!(
            (draw.previous_close.unwrap() - legend.previous_close.unwrap().value).abs() < 0.001
        );
        assert_eq!(
            legend.previous_close.unwrap().source,
            ReferenceLineSource::Quote
        );
    }

    #[test]
    fn draw_legend_timeline_consistency() {
        let (qs, ts, cs) = make_legend_timeline("190.00");
        let draw = derive_reference_lines("US.AAPL", &qs, &ts, &cs);
        let legend = derive_reference_line_legend("US.AAPL", &qs, &ts, &cs);
        assert!((draw.last_price.unwrap() - legend.last_price.unwrap().value).abs() < 0.001);
        assert_eq!(
            legend.last_price.unwrap().source,
            ReferenceLineSource::Timeline
        );
        assert_eq!(draw.previous_close, None);
        assert_eq!(legend.previous_close, None);
    }

    #[test]
    fn draw_legend_candle_consistency() {
        let (qs, ts, cs) = make_legend_candle("189.50");
        let draw = derive_reference_lines("US.AAPL", &qs, &ts, &cs);
        let legend = derive_reference_line_legend("US.AAPL", &qs, &ts, &cs);
        assert!((draw.last_price.unwrap() - legend.last_price.unwrap().value).abs() < 0.001);
        assert_eq!(
            legend.last_price.unwrap().source,
            ReferenceLineSource::Candle
        );
        assert_eq!(draw.previous_close, None);
        assert_eq!(legend.previous_close, None);
    }

    #[test]
    fn draw_legend_all_missing_consistency() {
        let draw = derive_reference_lines(
            "US.AAPL",
            &GuiQuoteStore::default(),
            &GuiTimelineStore::default(),
            &GuiCandlesStore::default(),
        );
        let legend = derive_reference_line_legend(
            "US.AAPL",
            &GuiQuoteStore::default(),
            &GuiTimelineStore::default(),
            &GuiCandlesStore::default(),
        );
        assert_eq!(draw.last_price, None);
        assert_eq!(legend.last_price, None);
        assert_eq!(draw.previous_close, None);
        assert_eq!(legend.previous_close, None);
    }

    #[test]
    fn draw_legend_invalid_quote_fallback_consistency() {
        let mut qs = GuiQuoteStore::default();
        qs.rows
            .insert("US.AAPL".into(), make_quote_row(Some("not_a_number"), None));
        let mut ts = GuiTimelineStore::default();
        ts.items
            .push(make_timeline_row("10:30", "191.00", "1000", "150.00"));
        let draw = derive_reference_lines("US.AAPL", &qs, &ts, &GuiCandlesStore::default());
        let legend = derive_reference_line_legend("US.AAPL", &qs, &ts, &GuiCandlesStore::default());
        assert!((draw.last_price.unwrap() - legend.last_price.unwrap().value).abs() < 0.001);
        assert_eq!(
            legend.last_price.unwrap().source,
            ReferenceLineSource::Timeline
        );
    }

    #[test]
    fn draw_legend_invalid_prev_close_consistency() {
        let mut qs = GuiQuoteStore::default();
        qs.rows.insert(
            "US.AAPL".into(),
            make_quote_row(Some("100.00"), Some("not_a_number")),
        );
        let draw = derive_reference_lines(
            "US.AAPL",
            &qs,
            &GuiTimelineStore::default(),
            &GuiCandlesStore::default(),
        );
        let legend = derive_reference_line_legend(
            "US.AAPL",
            &qs,
            &GuiTimelineStore::default(),
            &GuiCandlesStore::default(),
        );
        assert!((draw.last_price.unwrap() - 100.00).abs() < 0.001);
        assert_eq!(draw.previous_close, None);
        assert_eq!(legend.previous_close, None);
    }

    // --- NaN/infinite parse safety tests ---

    #[test]
    fn parse_price_nan_returns_none() {
        assert_eq!(parse_price_to_f64("NaN"), None);
        assert_eq!(parse_price_to_f64("nan"), None);
    }

    #[test]
    fn parse_price_infinity_returns_none() {
        assert_eq!(parse_price_to_f64("inf"), None);
        assert_eq!(parse_price_to_f64("Infinity"), None);
    }

    #[test]
    fn parse_price_normal_value_returns_some() {
        let v = parse_price_to_f64("189.75").unwrap();
        assert!((v - 189.75).abs() < 0.001);
    }

    #[test]
    fn parse_price_nan_falls_through_legend() {
        let mut qs = GuiQuoteStore::default();
        qs.rows
            .insert("US.AAPL".into(), make_quote_row(Some("NaN"), None));
        let legend = derive_reference_line_legend(
            "US.AAPL",
            &qs,
            &GuiTimelineStore::default(),
            &GuiCandlesStore::default(),
        );
        assert_eq!(
            legend.last_price, None,
            "NaN quote should produce None, no fallback"
        );
    }

    // --- Exact legend text format tests ---

    #[test]
    fn legend_text_exact_all_missing() {
        let legend = derive_reference_line_legend(
            "US.AAPL",
            &GuiQuoteStore::default(),
            &GuiTimelineStore::default(),
            &GuiCandlesStore::default(),
        );
        assert_eq!(
            reference_line_legend_text(&legend),
            "参考线: 现价 --  昨收 --"
        );
    }

    #[test]
    fn legend_text_exact_quote_both() {
        let (qs, ts, cs) = make_legend_quote(Some("189.75"), Some("188.20"));
        let legend = derive_reference_line_legend("US.AAPL", &qs, &ts, &cs);
        assert_eq!(
            reference_line_legend_text(&legend),
            "参考线: 现价 189.75（报价）  昨收 188.20（报价）"
        );
    }

    #[test]
    fn legend_text_exact_timeline_only() {
        let (qs, ts, cs) = make_legend_timeline("190.00");
        let legend = derive_reference_line_legend("US.AAPL", &qs, &ts, &cs);
        assert_eq!(
            reference_line_legend_text(&legend),
            "参考线: 现价 190.00（分时）  昨收 --"
        );
    }

    #[test]
    fn legend_text_exact_candle_only() {
        let (qs, ts, cs) = make_legend_candle("189.50");
        let legend = derive_reference_line_legend("US.AAPL", &qs, &ts, &cs);
        assert_eq!(
            reference_line_legend_text(&legend),
            "参考线: 现价 189.50（K线）  昨收 --"
        );
    }
}
