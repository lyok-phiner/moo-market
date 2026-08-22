use moo::{
    FeedDataStatus, GetSnapshotSource, KlinePeriod, Market, MarketDataQuoteSource,
    MarketDataViewEntry, MarketDataViewError, MarketDataViewErrorScope,
};

pub(super) fn source_label(entry: &MarketDataViewEntry) -> String {
    match entry.quote_source {
        Some(MarketDataQuoteSource::MarketSnapshot) => "Snapshot".to_string(),
        Some(MarketDataQuoteSource::BasicQuote) => "BasicQot".to_string(),
        None => match entry.snapshot_source {
            Some(GetSnapshotSource::Cache) => "Cache".to_string(),
            Some(GetSnapshotSource::OpenD) => "OpenD".to_string(),
            None => "-".to_string(),
        },
    }
}

pub(super) fn format_symbol(market: &Market, code: &str) -> String {
    let market = match market {
        Market::Us => "US",
        Market::Hk => "HK",
        Market::Cn => "CN",
        Market::Unknown(value) => value,
    };
    let raw = format!("{market}.{code}");
    crate::tui::display_code::display_market_qualified_code(&raw).into_owned()
}

pub(super) fn format_price(price: f64) -> String {
    crate::tui::formatter::format_decimal_2(price)
}

pub(super) fn format_display_price(value: &str) -> String {
    value
        .parse::<f64>()
        .ok()
        .map(format_price)
        .unwrap_or_else(|| "-".to_string())
}

pub(crate) fn format_percent(value: &str) -> String {
    value
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        // P208: positive change values render with an explicit `+` so they are
        // symmetric with negative `-`; zero keeps the project's neutral "0.00%"
        // (no sign), and negatives keep their `-` from the float format.
        .map(|v| format!("{}{v:.2}%", if v > 0.0 { "+" } else { "" }))
        .unwrap_or_else(|| "-".to_string())
}

pub(super) fn format_timestamp(timestamp: f64) -> String {
    if !timestamp.is_finite() {
        return "-".to_string();
    }
    if timestamp.fract() == 0.0 {
        format!("{timestamp:.0}")
    } else {
        format!("{timestamp:.3}")
    }
}

pub(super) fn candle_cell(entry: &MarketDataViewEntry, period: KlinePeriod) -> String {
    match entry.candles.iter().find(|c| c.period == period) {
        Some(view) => match view.status {
            FeedDataStatus::Failed => "err".to_string(),
            _ => view.items.len().to_string(),
        },
        None => "-".to_string(),
    }
}

pub(super) fn errors_for_period(errors: &[MarketDataViewError], period: KlinePeriod) -> String {
    let matching = errors
        .iter()
        .filter_map(|error| match error.scope {
            MarketDataViewErrorScope::Candle(error_period) if error_period == period => {
                Some(error.message.as_str())
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    if matching.is_empty() {
        "-".to_string()
    } else {
        matching.join(" | ")
    }
}

pub(super) fn error_summary(entry: &MarketDataViewEntry) -> String {
    if entry.errors.is_empty() {
        return "-".to_string();
    }

    let has_quote = has_usable_quote(entry);
    let has_candles = has_usable_candles(entry);
    let has_snapshot_error = entry
        .errors
        .iter()
        .any(|error| matches!(error.scope, MarketDataViewErrorScope::Snapshot));
    let has_not_requested_candle = entry.errors.iter().any(|error| {
        matches!(error.scope, MarketDataViewErrorScope::Candle(_))
            && error.message.contains("NotRequested")
    }) || entry
        .candles
        .iter()
        .any(|view| matches!(view.status, FeedDataStatus::NotRequested));

    if !has_quote && !has_candles && has_snapshot_error && has_not_requested_candle {
        return "No market data".to_string();
    }
    if !has_quote && has_snapshot_error {
        return "No quote".to_string();
    }
    if has_not_requested_candle {
        return "Candles not requested".to_string();
    }
    if has_quote || has_candles {
        return "Partial".to_string();
    }

    "Error".to_string()
}

pub(super) fn has_usable_quote(entry: &MarketDataViewEntry) -> bool {
    entry
        .quote_display
        .as_ref()
        .and_then(|quote| quote.last.as_ref())
        .is_some()
        || entry.snapshot.is_some()
}

pub(super) fn has_usable_candles(entry: &MarketDataViewEntry) -> bool {
    entry.candles.iter().any(|view| !view.items.is_empty())
}

pub(super) fn error_lines(entry: &MarketDataViewEntry) -> Vec<String> {
    let mut lines = entry
        .errors
        .iter()
        .map(|error| match error.scope {
            MarketDataViewErrorScope::Snapshot => format!("snapshot: {}", error.message),
            MarketDataViewErrorScope::Candle(period) => format!("{period}: {}", error.message),
        })
        .collect::<Vec<_>>();
    if let Some(time) = &entry.quote_time {
        lines.push(format!("quote_time={time}"));
    }
    if let Some(time) = &entry.fallback_time {
        lines.push(format!("fallback_time={time}"));
    }
    if let Some(reason) = &entry.fallback_reason {
        lines.push(format!("fallback: {reason}"));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    // P208 — positive change values carry an explicit `+`, negatives keep `-`,
    // and zero stays the project-neutral "0.00%" (no sign).
    #[test]
    fn format_percent_explicit_positive_sign() {
        assert_eq!(format_percent("1.25"), "+1.25%");
        assert_eq!(format_percent("0.01"), "+0.01%");
        assert_eq!(format_percent("12.34"), "+12.34%");
        assert_eq!(format_percent("-1.25"), "-1.25%");
        assert_eq!(format_percent("-0.01"), "-0.01%");
        // Neutral zero: no sign prefix.
        assert_eq!(format_percent("0"), "0.00%");
        assert_eq!(format_percent("0.00"), "0.00%");
        // Non-finite/parse failures fall back exactly as before.
        assert_eq!(format_percent("n/a"), "-");
    }
}
