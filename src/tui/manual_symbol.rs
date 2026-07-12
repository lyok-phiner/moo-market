use crate::{Market, Security};

pub const MAX_MANUAL_SYMBOL_LEN: usize = 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManualSymbolError {
    Empty,
    InvalidFormat,
    UnsupportedMarket,
    InvalidCode,
    TooLong,
    NonAscii,
}

impl std::fmt::Display for ManualSymbolError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            Self::Empty => "symbol is empty",
            Self::InvalidFormat => "use AAPL or US.AAPL",
            Self::UnsupportedMarket => "only US symbols are supported",
            Self::InvalidCode => "symbol code contains invalid characters",
            Self::TooLong => "symbol is too long",
            Self::NonAscii => "symbol must use ASCII characters",
        };
        f.write_str(text)
    }
}

pub fn parse_manual_watchlist_symbol(input: &str) -> Result<Security, ManualSymbolError> {
    let normalized = input.trim().to_ascii_uppercase();
    if normalized.is_empty() {
        return Err(ManualSymbolError::Empty);
    }
    if !normalized.is_ascii() {
        return Err(ManualSymbolError::NonAscii);
    }
    if normalized.len() > MAX_MANUAL_SYMBOL_LEN {
        return Err(ManualSymbolError::TooLong);
    }
    let parts: Vec<_> = normalized.split('.').collect();
    let (market, code) = match parts.as_slice() {
        [code] => ("US", *code),
        [market, code] => (*market, *code),
        _ => return Err(ManualSymbolError::InvalidFormat),
    };
    if market.is_empty() || code.is_empty() {
        return Err(ManualSymbolError::InvalidFormat);
    }
    if market != "US" {
        return Err(ManualSymbolError::UnsupportedMarket);
    }
    if !code
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '-')
    {
        return Err(ManualSymbolError::InvalidCode);
    }
    Ok(Security::new(Market::Us, code))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parser_normalizes_supported_forms() {
        assert_eq!(
            parse_manual_watchlist_symbol(" AAPL ").unwrap().code,
            "AAPL"
        );
        assert_eq!(
            parse_manual_watchlist_symbol("us.aapl").unwrap().code,
            "AAPL"
        );
    }
    #[test]
    fn parser_rejects_invalid_forms() {
        for input in ["", "US.A.B", ".AAPL", "US.", "HK.700", "US.A@PL", "苹果"] {
            assert!(parse_manual_watchlist_symbol(input).is_err(), "{input}");
        }
        assert_eq!(
            parse_manual_watchlist_symbol(&"A".repeat(25)),
            Err(ManualSymbolError::TooLong)
        );
    }
}
