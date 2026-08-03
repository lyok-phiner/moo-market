use moo::{
    api::{
        classify_constituents, IndustryConstituentQuote, IndustryDetailResult,
        UsIndustryDirectionalRankings,
    },
    MooError, Security,
};

use super::DaemonService;

impl DaemonService {
    pub async fn us_industry_movers(&self) -> Result<UsIndustryDirectionalRankings, MooError> {
        self.us_industry_monitor.get(self.client.as_ref()).await
    }

    pub async fn get_industry_detail(
        &self,
        industry_code: &str,
        force_refresh: bool,
    ) -> Result<IndustryDetailResult, MooError> {
        let connection_generation = self.opend_status().await.generation;
        let started = std::time::Instant::now();
        let result = self.load_industry_detail(industry_code).await?;
        tracing::info!(
            industry_code,
            connection_generation,
            refresh_reason = if force_refresh { "forced" } else { "load" },
            refresh_duration_ms = started.elapsed().as_millis(),
            "industry detail request completed"
        );
        Ok(result)
    }

    async fn load_industry_detail(
        &self,
        industry_code: &str,
    ) -> Result<IndustryDetailResult, MooError> {
        let industry_name = self
            .resolve_industry_name(industry_code)
            .await
            .unwrap_or_else(|| industry_code.to_string());
        let change_pct = self.resolve_industry_change(industry_code).await;
        let plate = Security::new(moo::Market::Us, industry_code);
        let constituents = self.client.get_plate_security(plate).await?;
        let constituent_count = constituents.len();
        let snapshots = self.client.get_market_snapshot(constituents).await?;
        let mut up = 0usize;
        let mut down = 0usize;
        let mut flat = 0usize;
        let mut quotes: Vec<IndustryConstituentQuote> = Vec::new();
        for snapshot in &snapshots {
            let quote = match &snapshot.quote {
                Some(q) => q,
                None => continue,
            };
            let Some(last) = quote.usable_last_price() else {
                continue;
            };
            let Some(cr) = quote.change_percent() else {
                continue;
            };
            if cr > 0.0 {
                up += 1;
            } else if cr < 0.0 {
                down += 1;
            } else {
                flat += 1;
            }
            quotes.push(IndustryConstituentQuote {
                symbol: snapshot.security.code.clone(),
                name: quote.name.clone().unwrap_or_default(),
                last,
                change_rate: cr,
            });
        }
        let valid_count = up + down + flat;
        let (top_gainers, top_losers) = classify_constituents(&quotes);
        Ok(IndustryDetailResult {
            industry_code: industry_code.to_string(),
            industry_name,
            change_pct,
            up_count: up,
            down_count: down,
            flat_count: flat,
            valid_count,
            constituent_count,
            top_gainers,
            top_losers,
            constituents: quotes,
            fetched_at: std::time::SystemTime::now(),
            stale: false,
            refresh_error: None,
            cache_hit: false,
            connection_generation: self.opend_status().await.generation,
        })
    }

    async fn resolve_industry_name_and_change(
        &self,
    ) -> (
        std::collections::HashMap<String, String>,
        std::collections::HashMap<String, f64>,
    ) {
        let mut names = std::collections::HashMap::new();
        let mut changes = std::collections::HashMap::new();
        if let Ok(movers) = self.us_industry_movers().await {
            for entry in movers.gainers.iter().chain(movers.losers.iter()) {
                names.insert(entry.plate.code.clone(), entry.plate_name.clone());
                changes.insert(entry.plate.code.clone(), entry.change_rate);
            }
        }
        (names, changes)
    }

    async fn resolve_industry_name(&self, code: &str) -> Option<String> {
        let (names, _) = self.resolve_industry_name_and_change().await;
        names.get(code).cloned()
    }

    async fn resolve_industry_change(&self, code: &str) -> Option<f64> {
        let (_, changes) = self.resolve_industry_name_and_change().await;
        changes.get(code).copied()
    }
}

// ===================== 000S.27 IndustryMarketCapability ====================
// Thin daemon-core adapter: delegates to the existing industry/breadth
// readers. No market-data-view, watchlist, status, or subscription logic; no
// cache duplication; no OpenD request side effects.

impl crate::daemon::IndustryMarketCapability for crate::daemon::DaemonService {
    fn us_industry_movers(
        &self,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<moo_domain::UsIndustryDirectionalRankings, moo::MooError>,
                > + Send
                + '_,
        >,
    > {
        Box::pin(async move { self.us_industry_movers().await })
    }

    fn get_rise_fall_distribution(
        &self,
    ) -> std::pin::Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<moo_domain::MarketBreadthSnapshot, moo::MooError>,
                > + Send
                + '_,
        >,
    > {
        Box::pin(async move { self.get_rise_fall_distribution().await })
    }
}
