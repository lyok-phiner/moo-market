use crate::api::MarketSnapshotQuote;

pub(super) fn market_data_quote_display(
    quote: &crate::BasicQuote,
) -> Option<crate::MarketDataQuoteDisplay> {
    let last = display_f64(quote.cur_price);
    let change = display_f64(quote.change());
    let change_rate = quote.change_percent().and_then(display_f64);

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
    let last_price = quote.usable_last_price()?;
    let change = quote.change().and_then(display_f64);
    let change_rate = quote.change_percent().and_then(display_f64);

    Some(crate::MarketDataQuoteDisplay {
        last: display_f64(last_price),
        change,
        change_rate,
    })
}

pub(super) fn market_snapshot_is_usable(quote: &MarketSnapshotQuote) -> bool {
    quote.usable_last_price().is_some()
}

fn display_f64(value: f64) -> Option<String> {
    if value.is_finite() {
        Some(format!("{value:.6}"))
    } else {
        None
    }
}
