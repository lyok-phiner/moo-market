use std::collections::HashMap;

use crate::Security;

/// One ETF ranking row.
#[derive(Debug, Clone, PartialEq)]
pub struct EtfMarketRow {
    pub security: Security,
    pub symbol: String,
    pub last_price: String,
    pub change_rate: String,
    /// Parsed numeric change rate for sorting; `f64::NAN` if unavailable.
    pub change_rate_f64: f64,
    pub name: String,
}

/// Current ETF ranking state.
#[derive(Debug, Clone)]
pub struct EtfMarketState {
    /// All known ETF securities (authoritative membership).
    pub members: Vec<Security>,
    /// Cached quote data keyed by canonical Security.
    pub quotes: HashMap<Security, EtfQuoteView>,
    /// Whether a refresh/membership fetch is in progress.
    pub loading: bool,
    /// Bounded error string, if any.
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct EtfQuoteView {
    pub last_price: Option<String>,
    pub change_rate: Option<String>,
    pub change_rate_f64: Option<f64>,
    pub name: Option<String>,
}

impl Default for EtfMarketState {
    fn default() -> Self {
        Self {
            members: Vec::new(),
            quotes: HashMap::new(),
            loading: true,
            error: None,
        }
    }
}

impl EtfMarketState {
    /// Compute the sorted gainers list.
    pub fn gainers(&self) -> Vec<EtfMarketRow> {
        let mut rows: Vec<EtfMarketRow> = self
            .members
            .iter()
            .filter_map(|security| {
                let qv = self.quotes.get(security)?;
                let cr_f64 = qv.change_rate_f64.filter(|v| v.is_finite())?;
                if cr_f64 <= 0.0 {
                    return None;
                }
                Some(EtfMarketRow {
                    security: security.clone(),
                    symbol: crate::tui::display_code::display_security(security),
                    last_price: qv.last_price.clone().unwrap_or_else(|| "--".to_string()),
                    change_rate: qv.change_rate.clone().unwrap_or_else(|| "--".to_string()),
                    change_rate_f64: cr_f64,
                    name: qv.name.clone().unwrap_or_else(|| security.code.clone()),
                })
            })
            .collect();
        rows.sort_by(|a, b| {
            b.change_rate_f64
                .partial_cmp(&a.change_rate_f64)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.security.code.cmp(&b.security.code))
        });
        rows
    }

    /// Compute the sorted losers list.
    pub fn losers(&self) -> Vec<EtfMarketRow> {
        let mut rows: Vec<EtfMarketRow> = self
            .members
            .iter()
            .filter_map(|security| {
                let qv = self.quotes.get(security)?;
                let cr_f64 = qv.change_rate_f64.filter(|v| v.is_finite())?;
                if cr_f64 >= 0.0 {
                    return None;
                }
                Some(EtfMarketRow {
                    security: security.clone(),
                    symbol: crate::tui::display_code::display_security(security),
                    last_price: qv.last_price.clone().unwrap_or_else(|| "--".to_string()),
                    change_rate: qv.change_rate.clone().unwrap_or_else(|| "--".to_string()),
                    change_rate_f64: cr_f64,
                    name: qv.name.clone().unwrap_or_else(|| security.code.clone()),
                })
            })
            .collect();
        rows.sort_by(|a, b| {
            a.change_rate_f64
                .partial_cmp(&b.change_rate_f64)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.security.code.cmp(&b.security.code))
        });
        rows
    }

    /// Return the set of ETF member Security values for RS exclusion.
    pub fn member_set(&self) -> std::collections::HashSet<Security> {
        self.members.iter().cloned().collect()
    }
}
