use crate::{Market, Security};

/// Maps an approved sector ETF ticker to the corresponding MooMoo industry name.
/// This is a static well-known mapping based on each ETF's tracking index/sector.
/// Lookups are by exact ticker match (not fuzzy name inference).
pub const ETF_INDUSTRY_NAMES: &[(&str, &str)] = &[
    ("IGV", "Software & IT Services"),
    ("SOXX", "Semiconductors"),
    ("CIBR", "Cyber Security"),
    ("SKYY", "Cloud Computing & IT Infrastructure"),
    ("FDN", "Internet & E-commerce"),
    ("XBI", "Biotechnology"),
    ("IHI", "Medical Equipment & Devices"),
    ("KBE", "Banks"),
    ("KRE", "Regional Banks"),
    ("KIE", "Insurance"),
    ("XHB", "Homebuilding & Construction"),
    ("XRT", "Retail & Wholesale"),
    ("IYT", "Transportation & Logistics"),
    ("ITA", "Aerospace & Defense"),
    ("XOP", "Oil & Gas Exploration & Production"),
    ("OIH", "Oil & Gas Equipment & Services"),
    ("GDX", "Gold & Precious Metals Mining"),
    ("XME", "Metals & Mining"),
    ("TAN", "Solar & Renewable Energy"),
    ("ICLN", "Clean Energy & Environment"),
    ("PAVE", "Infrastructure & Engineering"),
    ("MOO", "Agriculture & Food"),
    ("VNQ", "Real Estate & REITs"),
    ("SRVR", "Data Centers & Digital Infrastructure"),
    ("JETS", "Airlines"),
];

/// Resolve the expected industry name for an approved sector ETF ticker, if known.
pub fn etf_industry_name(ticker: &str) -> Option<&'static str> {
    ETF_INDUSTRY_NAMES
        .iter()
        .find(|(code, _)| *code == ticker)
        .map(|(_, name)| *name)
}

/// Existing application ETF membership view over the domain-owned ETF25 list.
/// `moo_domain::ETF25` is the single source of truth; QQQ is index 0 and the
/// existing sector ETF membership universe occupies indices 1..=25.
pub const APPROVED_ETF_CODES: [&str; 25] = [
    moo_domain::ETF25[1],
    moo_domain::ETF25[2],
    moo_domain::ETF25[3],
    moo_domain::ETF25[4],
    moo_domain::ETF25[5],
    moo_domain::ETF25[6],
    moo_domain::ETF25[7],
    moo_domain::ETF25[8],
    moo_domain::ETF25[9],
    moo_domain::ETF25[10],
    moo_domain::ETF25[11],
    moo_domain::ETF25[12],
    moo_domain::ETF25[13],
    moo_domain::ETF25[14],
    moo_domain::ETF25[15],
    moo_domain::ETF25[16],
    moo_domain::ETF25[17],
    moo_domain::ETF25[18],
    moo_domain::ETF25[19],
    moo_domain::ETF25[20],
    moo_domain::ETF25[21],
    moo_domain::ETF25[22],
    moo_domain::ETF25[23],
    moo_domain::ETF25[24],
    moo_domain::ETF25[25],
];

pub fn approved_etf_manifest() -> Vec<Security> {
    APPROVED_ETF_CODES
        .iter()
        .map(|code| Security::new(Market::Us, *code))
        .collect()
}

pub fn missing_approved_etfs(current: &[Security]) -> Vec<Security> {
    let present: std::collections::HashSet<_> = current.iter().cloned().collect();
    approved_etf_manifest()
        .into_iter()
        .filter(|security| !present.contains(security))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corrected_manifest_is_exact_unique_us_set() {
        let manifest = approved_etf_manifest();
        assert_eq!(manifest.len(), 25);
        assert!(manifest
            .iter()
            .all(|security| security.market == Market::Us));
        let unique: std::collections::HashSet<_> = manifest.iter().cloned().collect();
        assert_eq!(unique.len(), 25);
        let codes: std::collections::HashSet<_> = manifest
            .iter()
            .map(|security| security.code.as_str())
            .collect();
        assert_eq!(
            codes,
            APPROVED_ETF_CODES
                .into_iter()
                .collect::<std::collections::HashSet<_>>()
        );
        assert!(!codes.contains("GENZ"));
        assert!(!codes.contains("BJK"));
        for excluded in ["SPY", "QQQ", "IWM", "IWB"] {
            assert!(!codes.contains(excluded));
        }
    }

    #[test]
    fn additive_reconciliation_skips_present_and_retains_unrelated() {
        let current = vec![
            Security::new(Market::Us, "IGV"),
            Security::new(Market::Us, "UNRELATED"),
        ];
        let missing = missing_approved_etfs(&current);
        assert_eq!(missing.len(), 24);
        assert!(!missing.iter().any(|security| security.code == "IGV"));
        assert!(current.iter().any(|security| security.code == "UNRELATED"));
        let mut final_members = current;
        final_members.extend(missing);
        assert!(missing_approved_etfs(&final_members).is_empty());
    }
}
