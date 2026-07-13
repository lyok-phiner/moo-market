use std::{collections::HashMap, time::Duration};

use tokio::time::Instant;

use crate::{GetOwnerPlateResult, IndustryPlateView, OwnerPlateType, PlateRefView, Security};

pub const INDUSTRY_FOUND_TTL: Duration = Duration::from_secs(7 * 24 * 60 * 60);
pub const INDUSTRY_NOT_FOUND_TTL: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Debug, Clone)]
pub struct IndustryCacheEntry {
    pub view: IndustryPlateView,
    pub expires_at: Instant,
}

pub fn normalize_industries(
    requested: &[Security],
    result: &GetOwnerPlateResult,
) -> Vec<IndustryPlateView> {
    let mut by_security: HashMap<Security, Vec<PlateRefView>> = requested
        .iter()
        .cloned()
        .map(|security| (security, Vec::new()))
        .collect();
    for entry in &result.entries {
        if entry.plate_type != OwnerPlateType::Industry {
            continue;
        }
        let Some(plates) = by_security.get_mut(&entry.security) else {
            continue;
        };
        plates.push(PlateRefView {
            plate_code: entry.plate_code.clone(),
            plate_name: entry.plate_name.clone(),
        });
    }
    let mut views: Vec<_> = by_security
        .into_iter()
        .map(|(security, mut plates)| {
            plates.sort_by(|a, b| a.plate_code.cmp(&b.plate_code));
            plates.dedup_by(|a, b| a.plate_code == b.plate_code);
            IndustryPlateView {
                security,
                primary_plate_code: plates.first().map(|plate| plate.plate_code.clone()),
                primary_plate_name: plates.first().map(|plate| plate.plate_name.clone()),
                all_industry_plates: plates,
            }
        })
        .collect();
    views.sort_by(|a, b| {
        crate::api::helpers::format_symbol(&a.security)
            .cmp(&crate::api::helpers::format_symbol(&b.security))
    });
    views
}

pub fn ttl_for(view: &IndustryPlateView) -> Duration {
    if view.primary_plate_name.is_some() {
        INDUSTRY_FOUND_TTL
    } else {
        INDUSTRY_NOT_FOUND_TTL
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Market, OwnerPlateEntry};

    fn security(code: &str) -> Security {
        Security::new(Market::Us, code)
    }

    #[test]
    fn concept_excluded_duplicates_deduped_and_primary_sorted() {
        let symbol = security("NVDA");
        let entry = |code: &str, name: &str, plate_type| OwnerPlateEntry {
            security: symbol.clone(),
            stock_name: "NVIDIA".into(),
            plate_code: code.into(),
            plate_name: name.into(),
            plate_type,
        };
        let result = GetOwnerPlateResult {
            entries: vec![
                entry("B", "Technology", OwnerPlateType::Industry),
                entry("A", "Semiconductors", OwnerPlateType::Industry),
                entry("A", "Duplicate", OwnerPlateType::Industry),
                entry("C", "Artificial Intelligence", OwnerPlateType::Concept),
            ],
        };
        let views = normalize_industries(&[symbol], &result);
        assert_eq!(views[0].primary_plate_code.as_deref(), Some("A"));
        assert_eq!(
            views[0].primary_plate_name.as_deref(),
            Some("Semiconductors")
        );
        assert_eq!(views[0].all_industry_plates.len(), 2);
    }

    #[test]
    fn missing_symbol_returns_absent_and_ttls_are_exact() {
        let symbol = security("AAPL");
        let views = normalize_industries(&[symbol], &GetOwnerPlateResult { entries: vec![] });
        assert!(views[0].primary_plate_name.is_none());
        assert_eq!(ttl_for(&views[0]), Duration::from_secs(24 * 60 * 60));
        let mut found = views[0].clone();
        found.primary_plate_name = Some("Consumer Electronics".into());
        assert_eq!(ttl_for(&found), Duration::from_secs(7 * 24 * 60 * 60));
    }
}
