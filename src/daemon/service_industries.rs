use std::collections::HashSet;

use tokio::time::Instant;

use crate::{IndustryPlateView, MooError, Security};

use super::{
    industry_cache::{normalize_industries, ttl_for, IndustryCacheEntry},
    DaemonService,
};

impl DaemonService {
    pub async fn industries(
        &self,
        symbols: Vec<Security>,
    ) -> Result<Vec<IndustryPlateView>, MooError> {
        let mut requested = Vec::new();
        let mut seen = HashSet::new();
        for symbol in symbols {
            if symbol.is_supported_market_data() && seen.insert(symbol.clone()) {
                requested.push(symbol);
            }
        }
        if requested.is_empty() {
            return Ok(vec![]);
        }

        let now = Instant::now();
        let (mut cached, misses) = {
            let inner = self.inner.lock().await;
            let mut cached = Vec::new();
            let mut misses = Vec::new();
            for symbol in &requested {
                match inner.industry_cache.get(symbol) {
                    Some(entry) if entry.expires_at > now => cached.push(entry.view.clone()),
                    _ => misses.push(symbol.clone()),
                }
            }
            (cached, misses)
        };

        if !misses.is_empty() {
            let result = self.client.get_owner_plate(misses.clone()).await?;
            let fresh = normalize_industries(&misses, &result);
            let mut inner = self.inner.lock().await;
            for view in &fresh {
                inner.industry_cache.insert(
                    view.security.clone(),
                    IndustryCacheEntry {
                        view: view.clone(),
                        expires_at: now + ttl_for(view),
                    },
                );
            }
            cached.extend(fresh);
        }

        let requested_set: HashSet<_> = requested.into_iter().collect();
        cached.retain(|view| requested_set.contains(&view.security));
        cached.sort_by(|a, b| {
            crate::api::helpers::format_symbol(&a.security)
                .cmp(&crate::api::helpers::format_symbol(&b.security))
        });
        Ok(cached)
    }
}
