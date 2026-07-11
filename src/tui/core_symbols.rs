use crate::Security;

/// Scoped quote view for a single core symbol.
#[derive(Debug, Clone, PartialEq)]
pub struct CoreSymbolQuoteView {
    pub code: String,
    pub last_price: Option<String>,
    pub change_percent: Option<String>,
    pub live: bool,
}

impl CoreSymbolQuoteView {
    pub fn pending(symbol: &Security) -> Self {
        Self {
            code: symbol_code(symbol),
            last_price: None,
            change_percent: None,
            live: false,
        }
    }

    /// Status label suitable for rendering next to the symbol.
    pub fn status_label(&self) -> &str {
        if self.live {
            if self.last_price.is_some() {
                ""
            } else {
                "--"
            }
        } else {
            "pending"
        }
    }
}

pub fn symbol_code(security: &Security) -> String {
    security.code.clone()
}
