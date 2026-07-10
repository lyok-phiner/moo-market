use crate::tui::model::{SelectedSymbolDetail, TuiSecondaryFeedDetail};

pub(super) fn render_detail_text(
    detail: Option<&SelectedSymbolDetail>,
    feeds: Option<&TuiSecondaryFeedDetail>,
) -> String {
    let Some(detail) = detail else {
        return "Quote:      No symbol selected\nOHLC:       -\nActivity:   -\nLive:       -\nSecondary:  -\nErrors:     -"
            .to_string();
    };

    let candles = if detail.candles.is_empty() {
        "-".to_string()
    } else {
        detail
            .candles
            .iter()
            .map(|candle| {
                format!(
                    "{} bars={} status={} latest={} error={}",
                    candle.period, candle.bars, candle.status, candle.latest_time, candle.error
                )
            })
            .collect::<Vec<_>>()
            .join(" | ")
    };

    let errors = if detail.errors.is_empty() {
        "-".to_string()
    } else {
        detail.errors.join(" | ")
    };

    let secondary = feeds
        .map(|feeds| {
            format!(
                "symbol={} ob={}x{} {} | ticker={} {} | timeline={} {}",
                feeds.symbol,
                feeds.order_book_bids,
                feeds.order_book_asks,
                feeds.order_book_status,
                feeds.ticker_items,
                feeds.ticker_status,
                feeds.timeline_items,
                feeds.timeline_status,
            )
        })
        .unwrap_or_else(|| "-".to_string());

    format!(
        "Quote:      {} ({}) | Last {} | Change {} | Change% {}\nOHLC:       Open {} | High {} | Low {} | Prev Close {}\nActivity:   Volume {} | Turnover {} | Turnover Rate {} | Amplitude {}\nLive:       State {} | Source {} | Updated {}\nSecondary:  {}\nCandles:    {}\nErrors:     {}",
        detail.symbol,
        detail.name,
        detail.last,
        detail.change,
        detail.change_rate,
        detail.open,
        detail.high,
        detail.low,
        detail.prev_close,
        detail.volume,
        detail.turnover,
        detail.turnover_rate,
        detail.amplitude,
        detail.snapshot,
        detail.snapshot_source,
        detail.updated_at,
        secondary,
        candles,
        errors,
    )
}
