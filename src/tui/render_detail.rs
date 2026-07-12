use ratatui::text::{Line, Span, Text};

use crate::tui::{
    model::{SelectedSymbolDetail, TuiSecondaryFeedDetail},
    theme::TuiTheme,
};

pub(super) fn render_detail_text(
    detail: Option<&SelectedSymbolDetail>,
    feeds: Option<&TuiSecondaryFeedDetail>,
    relative_strength: Option<f64>,
    benchmark_code: &str,
    theme: &TuiTheme,
) -> Text<'static> {
    let Some(detail) = detail else {
        return Text::from(format!(
            "Quote:      No symbol selected\nOHLC:       -\nActivity:   -\nLive:       -\nRS vs {benchmark_code}:  pending\nSecondary:  -\nErrors:     -"
        ));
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

    let body = format!(
        "Quote:      {} ({}) | Last {} | Change {} | Change% {}\nOHLC:       Open {} | High {} | Low {} | Prev Close {}\nActivity:   Volume {} | Turnover {} | Turnover Rate {} | Amplitude {}\nLive:       State {} | Source {} | Updated {}",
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
    );
    let rs_text = relative_strength
        .map(|value| format!("{value:+.2}pp"))
        .unwrap_or_else(|| "pending".to_string());
    let rs_style = theme.change_style(relative_strength);
    Text::from(vec![
        Line::from(body),
        Line::from(vec![
            Span::raw(format!("RS vs {benchmark_code}:  ")),
            Span::styled(rs_text, rs_style),
        ]),
        Line::from(format!("Secondary:  {secondary}")),
        Line::from(format!("Candles:    {candles}")),
        Line::from(format!("Errors:     {errors}")),
    ])
}
