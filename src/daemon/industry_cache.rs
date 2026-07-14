use std::{collections::HashMap, time::Duration};

use crate::{GetOwnerPlateResult, IndustryPlateView, OwnerPlateType, PlateRefView, Security};

use crate::daemon::cache::{CachePolicy, SystemClock, TtlCache};

pub const INDUSTRY_FOUND_TTL: Duration = Duration::from_secs(7 * 24 * 60 * 60);
pub const INDUSTRY_NOT_FOUND_TTL: Duration = Duration::from_secs(24 * 60 * 60);
pub const INDUSTRY_STALE_IF_ERROR: Duration = Duration::from_secs(30 * 24 * 60 * 60);
pub const INDUSTRY_CACHE_MAX_ENTRIES: usize = 20_000;

pub type IndustryCache = TtlCache<Security, IndustryPlateView, SystemClock>;

pub fn new_industry_cache() -> IndustryCache {
    TtlCache::new(
        "industry",
        CachePolicy {
            found_ttl: INDUSTRY_FOUND_TTL,
            not_found_ttl: INDUSTRY_NOT_FOUND_TTL,
            stale_if_error: Some(INDUSTRY_STALE_IF_ERROR),
            max_entries: INDUSTRY_CACHE_MAX_ENTRIES,
        },
        SystemClock,
    )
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Market, OwnerPlateEntry};

    #[test]
    fn policy_constants_are_exact() {
        assert_eq!(INDUSTRY_FOUND_TTL, Duration::from_secs(7 * 24 * 60 * 60));
        assert_eq!(INDUSTRY_NOT_FOUND_TTL, Duration::from_secs(24 * 60 * 60));
        assert_eq!(INDUSTRY_CACHE_MAX_ENTRIES, 20_000);
    }

    #[test]
    fn concept_excluded_duplicates_deduped_and_primary_sorted() {
        let symbol = Security::new(Market::Us, "NVDA");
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
                entry("C", "AI", OwnerPlateType::Concept),
            ],
        };
        let views = normalize_industries(&[symbol], &result);
        assert_eq!(views[0].primary_plate_code.as_deref(), Some("A"));
        assert_eq!(views[0].all_industry_plates.len(), 2);
    }
}
