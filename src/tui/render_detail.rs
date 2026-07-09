use crate::tui::model::SelectedSymbolDetail;

pub(super) fn render_detail_text(detail: Option<&SelectedSymbolDetail>) -> String {
    let Some(detail) = detail else {
        return "No symbol selected.\n\nSelected: -\nQuote: snapshot: -\nCandles: -\nErrors: -"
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

    format!(
        "Selected: symbol={} name={} snapshot={} source={}\nQuote: last={} change={} change%={} open={} high={} low={} prev_close={} volume={} turnover={} turnover_rate={} amplitude={} updated={}\nCandles: {}\nErrors: {}",
        detail.symbol,
        detail.name,
        detail.snapshot,
        detail.snapshot_source,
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
        detail.updated_at,
        candles,
        errors,
    )
}
