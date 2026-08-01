//! Pure helper functions for formatting symbols and extracting watchlist data.
//!
//! These helpers are used by IPC client utilities and CLI tools.
//! They do not access daemon, OpenD, or GUI frameworks.

use crate::Market;
use crate::Security;
use crate::WatchlistView;

/// Format a security for display (e.g. "US.AAPL").
pub fn format_symbol(symbol: &Security) -> String {
    let market_str = match &symbol.market {
        Market::Us => "US",
        Market::Hk => "HK",
        Market::Cn => "CN",
        Market::Unknown(s) => s.as_str(),
    };
    format!("{market_str}.{}", symbol.code.trim().to_uppercase())
}

/// Authoritative conversion from an application `Security` to the canonical
/// RS1m domain symbol (`"<MARKET>.<CODE>"`).
///
/// This is the single conversion path used by RS1m registration, chart
/// lookup, and subscription verification. It never infers the market from
/// ticker text; the market always comes from the `Security` identity.
pub fn canonical_symbol(
    security: &Security,
) -> Result<moo_domain::Symbol, moo_domain::DomainError> {
    moo_domain::Symbol::parse_qualified(format_symbol(security))
}

/// Canonical RS benchmarks that are required by RS1m but absent from the
/// subscribed security set. Deterministic (sorted, deduplicated).
///
/// This is the explicit-verification surface for benchmark subscription
/// ownership: callers must not silently rely on benchmark data appearing.
pub fn missing_benchmark_securities(
    required: &[moo_domain::Symbol],
    subscribed: &[Security],
) -> Vec<moo_domain::Symbol> {
    let subscribed_set: std::collections::BTreeSet<moo_domain::Symbol> = subscribed
        .iter()
        .filter_map(|security| canonical_symbol(security).ok())
        .collect();
    let mut missing: Vec<moo_domain::Symbol> = required
        .iter()
        .filter(|required_sym| !subscribed_set.contains(*required_sym))
        .cloned()
        .collect();
    missing.sort();
    missing.dedup();
    missing
}

/// Return the first symbol from the first non-empty watchlist group, or `None` if empty.
pub fn first_watchlist_symbol(watchlist_view: &WatchlistView) -> Option<Security> {
    for group in &watchlist_view.groups {
        if !group.symbols.is_empty() {
            return Some(group.symbols[0].symbol.clone());
        }
    }
    None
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
        return Err("Enter a symbol".into());
    }

    // Check for market prefix — prefix overrides default market
    if let Some(code) = trimmed.strip_prefix("US.") {
        let code = code.to_uppercase();
        if code.is_empty() {
            return Err("Invalid format: missing code after 'US.'".into());
        }
        return Ok(Security::new(Market::Us, code));
    }
    if let Some(code) = trimmed.strip_prefix("HK.") {
        let code = code.to_uppercase();
        if code.is_empty() {
            return Err("Invalid format: missing code after 'HK.'".into());
        }
        return Ok(Security::new(Market::Hk, code));
    }
    if let Some(code) = trimmed.strip_prefix("CN.") {
        let code = code.to_uppercase();
        if code.is_empty() {
            return Err("Invalid format: missing code after 'CN.'".into());
        }
        return Ok(Security::new(Market::Cn, code));
    }
    if let Some(code) = trimmed.strip_prefix("SH.") {
        let code = code.to_uppercase();
        if code.is_empty() {
            return Err("Invalid format: missing code after 'SH.'".into());
        }
        return Ok(Security::new(Market::Cn, code));
    }
    if let Some(code) = trimmed.strip_prefix("SZ.") {
        let code = code.to_uppercase();
        if code.is_empty() {
            return Err("Invalid format: missing code after 'SZ.'".into());
        }
        return Ok(Security::new(Market::Cn, code));
    }

    // No recognized prefix — use the provided default market
    let code = trimmed.to_uppercase();
    Ok(Security::new(default_market, code))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FeedDataStatus;
    use crate::SymbolDisplay;
    use crate::WatchlistGroupType;
    use crate::WatchlistGroupView;
    use crate::WatchlistLoadStatus;
    use crate::WatchlistSource;
    use crate::WatchlistSymbolView;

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

    #[test]
    fn first_watchlist_symbol_empty_returns_none() {
        let view = WatchlistView {
            source: WatchlistSource::CustomGroupsOnly,
            load_status: WatchlistLoadStatus::Complete,
            groups: vec![],
            total_symbols: 0,
            subscribed_count: 0,
            warnings: vec![],
        };
        assert_eq!(first_watchlist_symbol(&view), None);
    }

    #[test]
    fn first_watchlist_symbol_non_empty_returns_first() {
        let view = WatchlistView {
            source: WatchlistSource::CustomGroupsOnly,
            load_status: WatchlistLoadStatus::Complete,
            groups: vec![
                WatchlistGroupView {
                    name: "Empty1".into(),
                    group_type: WatchlistGroupType::Custom,
                    symbols: vec![],
                    symbol_count: 0,
                },
                WatchlistGroupView {
                    name: "Tech".into(),
                    group_type: WatchlistGroupType::Custom,
                    symbols: vec![WatchlistSymbolView {
                        symbol: Security::new(Market::Us, "AAPL"),
                        display: SymbolDisplay {
                            market: "US".into(),
                            code: "AAPL".into(),
                            name: None,
                            label: "US.AAPL".into(),
                        },
                        subscribed: false,
                        quote_status: FeedDataStatus::NotRequested,
                        freshness: None,
                    }],
                    symbol_count: 1,
                },
            ],
            total_symbols: 1,
            subscribed_count: 0,
            warnings: vec![],
        };
        assert_eq!(
            first_watchlist_symbol(&view),
            Some(Security::new(Market::Us, "AAPL"))
        );
    }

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
    fn normalize_rejects_empty_input() {
        let err = normalize_watchlist_symbol_input("  ", Market::Us).unwrap_err();
        assert!(!err.is_empty());
    }
}
