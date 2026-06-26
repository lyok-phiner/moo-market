//! Reference line models, derivation, and legend formatting for the candlestick chart.
//!
//! All types and functions are pure GUI-layer helpers. They do not access OpenD, IPC,
//! daemon internals, or fetch data. Reference lines derive only from existing GUI stores.

use super::{GuiCandlesStore, GuiQuoteStore, GuiTimelineStore};

// ---------------------------------------------------------------------------
// Reference line types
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

// ---------------------------------------------------------------------------
// Price parsing
// ---------------------------------------------------------------------------

/// Parse a string price to f64, returning None for non-finite values.
pub fn parse_price_to_f64(s: &str) -> Option<f64> {
    let v = s.parse::<f64>().ok()?;
    if v.is_finite() {
        Some(v)
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Reference line derivation
// ---------------------------------------------------------------------------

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

// ---------------------------------------------------------------------------
// Legend text formatting
// ---------------------------------------------------------------------------

/// Format the reference line legend as a compact Chinese string.
/// Examples:
///   "Ref: Last 189.75 (Quote)  Prev Close 188.20 (Quote)"
///   "Ref: Last 190.00 (Timeline)  Prev Close --"
///   "Ref: Last 189.50 (Candle)  Prev Close --"
///   "Ref: Last --  Prev Close --"
pub fn reference_line_legend_text(legend: &ChartReferenceLineLegend) -> String {
    let source_label = |source: ReferenceLineSource| -> &'static str {
        match source {
            ReferenceLineSource::Quote => "Quote",
            ReferenceLineSource::Timeline => "Timeline",
            ReferenceLineSource::Candle => "Candle",
        }
    };

    let last_part = match &legend.last_price {
        Some(v) => format!("Last {:.2} ({})", v.value, source_label(v.source)),
        None => "Last --".to_string(),
    };
    let prev_part = match &legend.previous_close {
        Some(v) => format!("Prev Close {:.2} ({})", v.value, source_label(v.source)),
        None => "Prev Close --".to_string(),
    };
    format!("Ref: {}  {}", last_part, prev_part)
}

// ---------------------------------------------------------------------------
// Price-to-y mapping for reference line drawing
// ---------------------------------------------------------------------------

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
