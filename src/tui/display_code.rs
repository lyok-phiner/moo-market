use std::borrow::Cow;

/// Strip the `US.` market prefix at presentation time.
///
/// - `US.NVDA` → `NVDA`
/// - `US.SEMI` → `SEMI`
/// - `HK.00700` → `HK.00700` (unchanged)
/// - `NVDA` → `NVDA` (unchanged)
///
/// Returns `Cow::Borrowed` when no transformation is needed.
pub fn display_market_qualified_code(code: &str) -> Cow<'_, str> {
    if let Some(rest) = code.strip_prefix("US.") {
        if rest.is_empty() {
            Cow::Borrowed(code)
        } else {
            Cow::Borrowed(rest)
        }
    } else {
        Cow::Borrowed(code)
    }
}

/// Render a canonical `Security` for the TUI with the `US.` prefix omitted.
///
/// Uses the existing canonical `format_symbol` and strips the market prefix
/// for US stocks. Non-US markets retain their full qualified form.
pub fn display_security(symbol: &crate::Security) -> String {
    let raw = crate::api::helpers::format_symbol(symbol);
    display_market_qualified_code(&raw).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Market, Security};

    #[test]
    fn us_prefix_is_stripped() {
        assert_eq!(display_market_qualified_code("US.NVDA"), "NVDA");
        assert_eq!(display_market_qualified_code("US.AAPL"), "AAPL");
        assert_eq!(display_market_qualified_code("US.SEMI"), "SEMI");
    }

    #[test]
    fn non_us_remains_qualified() {
        assert_eq!(display_market_qualified_code("HK.00700"), "HK.00700");
        assert_eq!(display_market_qualified_code("SH.600519"), "SH.600519");
        assert_eq!(display_market_qualified_code("SZ.000001"), "SZ.000001");
        assert_eq!(display_market_qualified_code("JP.7203"), "JP.7203");
        assert_eq!(display_market_qualified_code("CN.000001"), "CN.000001");
    }

    #[test]
    fn already_unqualified_unchanged() {
        assert_eq!(display_market_qualified_code("NVDA"), "NVDA");
        assert_eq!(display_market_qualified_code("SEMI"), "SEMI");
        assert_eq!(display_market_qualified_code(""), "");
    }

    #[test]
    fn later_occurrence_not_stripped() {
        assert_eq!(display_market_qualified_code("ABCUS.NVDA"), "ABCUS.NVDA");
        assert_eq!(display_market_qualified_code("USAAPL"), "USAAPL");
    }

    #[test]
    fn empty_after_prefix_safe() {
        assert_eq!(display_market_qualified_code("US."), "US.");
    }

    #[test]
    fn display_security_omits_us_prefix() {
        assert_eq!(display_security(&Security::new(Market::Us, "NVDA")), "NVDA");
    }

    #[test]
    fn display_security_preserves_hk_prefix() {
        assert_eq!(
            display_security(&Security::new(Market::Hk, "00700")),
            "HK.00700"
        );
    }

    #[test]
    fn display_security_preserves_cn_prefix() {
        assert_eq!(
            display_security(&Security::new(Market::Cn, "000001")),
            "CN.000001"
        );
    }
}
