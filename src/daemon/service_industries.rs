use std::collections::{HashMap, HashSet};

use crate::{IndustryPlateView, MooError, Security};

use super::{industry_cache::normalize_industries, DaemonService};
use crate::daemon::cache::CacheValue;

impl DaemonService {
    pub async fn industries(
        &self,
        symbols: Vec<Security>,
    ) -> Result<Vec<IndustryPlateView>, MooError> {
        let requested = normalize_symbols(symbols);
        if requested.is_empty() {
            return Ok(vec![]);
        }
        let initial = self.industry_cache.lookup_many(&requested).await;
        let _metrics = self.industry_cache.metrics().await;
        if initial.misses.is_empty() {
            return Ok(ordered_views(&requested, initial.fresh));
        }

        let _load_guard = self.industry_cache.load_guard().await;
        let lookup = self.industry_cache.lookup_many(&requested).await;
        if lookup.misses.is_empty() {
            self.industry_cache.record_suppressed_load();
            return Ok(ordered_views(&requested, lookup.fresh));
        }

        self.industry_cache.record_load();
        let loaded = match self.client.get_owner_plate(lookup.misses.clone()).await {
            Ok(result) => normalize_industries(&lookup.misses, &result),
            Err(error) => {
                self.industry_cache.record_load_error();
                if lookup.stale_found.is_empty() {
                    return Err(error);
                }
                self.industry_cache
                    .record_stale_served(lookup.stale_found.len());
                let mut combined = lookup.fresh;
                combined.extend(
                    lookup
                        .stale_found
                        .into_iter()
                        .map(|(key, value)| (key, CacheValue::Found(value))),
                );
                return Ok(ordered_views(&requested, combined));
            }
        };

        let values: Vec<_> = loaded
            .iter()
            .map(|view| {
                let value = if view.primary_plate_name.is_some() {
                    CacheValue::Found(view.clone())
                } else {
                    CacheValue::NotFound
                };
                (view.security.clone(), value)
            })
            .collect();
        self.industry_cache.insert_many(values).await;
        let final_lookup = self.industry_cache.lookup_many(&requested).await;
        Ok(ordered_views(&requested, final_lookup.fresh))
    }
}

fn normalize_symbols(symbols: Vec<Security>) -> Vec<Security> {
    let mut seen = HashSet::new();
    symbols
        .into_iter()
        .filter(|symbol| symbol.is_supported_market_data() && seen.insert(symbol.clone()))
        .collect()
}

fn ordered_views(
    requested: &[Security],
    values: HashMap<Security, CacheValue<IndustryPlateView>>,
) -> Vec<IndustryPlateView> {
    requested
        .iter()
        .filter_map(|symbol| match values.get(symbol) {
            Some(CacheValue::Found(view)) => Some(view.clone()),
            Some(CacheValue::NotFound) => Some(IndustryPlateView {
                security: symbol.clone(),
                primary_plate_code: None,
                primary_plate_name: None,
                all_industry_plates: vec![],
            }),
            None => None,
        })
        .collect()
}
