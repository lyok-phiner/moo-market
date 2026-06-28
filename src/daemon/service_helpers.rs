use crate::api::MarketSnapshotQuote;

pub(super) fn market_data_quote_display(
    quote: &crate::BasicQuote,
) -> Option<crate::MarketDataQuoteDisplay> {
    let last = display_f64(quote.cur_price);
    let change = display_f64(quote.cur_price - quote.last_close_price);
    let change_rate = if quote.last_close_price == 0.0 {
        None
    } else {
        display_f64((quote.cur_price - quote.last_close_price) / quote.last_close_price * 100.0)
    };

    if last.is_none() && change.is_none() && change_rate.is_none() {
        None
    } else {
        Some(crate::MarketDataQuoteDisplay {
            last,
            change,
            change_rate,
        })
    }
}

pub(super) fn market_snapshot_quote_display(
    quote: &MarketSnapshotQuote,
) -> Option<crate::MarketDataQuoteDisplay> {
    let last_price = quote
        .last_price
        .filter(|value| value.is_finite() && *value > 0.0)?;
    let (change, change_rate) = match quote
        .prev_close_price
        .filter(|value| value.is_finite() && *value > 0.0)
    {
        Some(prev_close) => {
            let change_value = last_price - prev_close;
            (
                display_f64(change_value),
                display_f64(change_value / prev_close * 100.0),
            )
        }
        None => (None, None),
    };

    Some(crate::MarketDataQuoteDisplay {
        last: display_f64(last_price),
        change,
        change_rate,
    })
}

pub(super) fn market_snapshot_is_usable(quote: &MarketSnapshotQuote) -> bool {
    quote
        .last_price
        .filter(|value| value.is_finite() && *value > 0.0)
        .is_some()
}

fn display_f64(value: f64) -> Option<String> {
    if value.is_finite() {
        Some(format!("{value:.6}"))
    } else {
        None
    }
}
