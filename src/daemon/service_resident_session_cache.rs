//! S4 resident Product cache dual-run mirror helpers.

use super::service_core::Inner;

pub(super) fn mirror_quote(inner: &mut Inner, quote: &crate::BasicQuote) {
    let date = crate::daemon::runtime_policy::today_date_string();
    let revision = quote.update_timestamp.unwrap_or_default() as u64;
    let Ok(envelope) = inner
        .market_data
        .product_registry
        .adapt_quote(quote, 1, revision)
    else {
        return;
    };
    let _ = inner
        .market_data
        .resident_session_cache
        .write_current(&date, envelope);
}

pub(super) fn mirror_timeline(inner: &mut Inner, dataset: &moo_domain::TimelineDataset) {
    let date = dataset.key.requested_trading_date.clone();
    let Ok(envelope) = inner
        .market_data
        .product_registry
        .adapt_timeline(dataset, 1)
    else {
        return;
    };
    let _ = inner
        .market_data
        .resident_session_cache
        .write_current(&date, envelope);
}

pub(super) fn mirror_k1m(inner: &mut Inner, result: &crate::GetCandlesResult) {
    if result.period != crate::KlinePeriod::Min1 {
        return;
    }
    let Some(first) = result.candles.first() else {
        return;
    };
    let Some(date) = first.time.get(..10) else {
        return;
    };
    let revision = result.candles.len() as u64;
    let Ok(envelope) = inner
        .market_data
        .product_registry
        .adapt_kline(result, date, 1, revision)
    else {
        return;
    };
    let _ = inner
        .market_data
        .resident_session_cache
        .write_current(date, envelope);
}
