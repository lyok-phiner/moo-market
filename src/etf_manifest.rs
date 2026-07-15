use crate::{Market, Security};

pub const APPROVED_ETF_CODES: [&str; 26] = [
    "IGV", "SOXX", "CIBR", "SKYY", "FDN", "XBI", "IHI", "KBE", "KRE", "KIE", "XHB", "XRT", "IYT",
    "ITA", "XOP", "OIH", "GDX", "XME", "TAN", "ICLN", "PAVE", "MOO", "VNQ", "SRVR", "JETS", "GENZ",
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
        assert_eq!(manifest.len(), 26);
        assert!(manifest
            .iter()
            .all(|security| security.market == Market::Us));
        let unique: std::collections::HashSet<_> = manifest.iter().cloned().collect();
        assert_eq!(unique.len(), 26);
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
        assert!(codes.contains("GENZ"));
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
        assert_eq!(missing.len(), 25);
        assert!(!missing.iter().any(|security| security.code == "IGV"));
        assert!(current.iter().any(|security| security.code == "UNRELATED"));
        let mut final_members = current;
        final_members.extend(missing);
        assert!(missing_approved_etfs(&final_members).is_empty());
    }
}
