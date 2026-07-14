use crate::{MooError, UsIndustryDirectionalRankings};

use super::DaemonService;

impl DaemonService {
    pub async fn us_industry_movers(&self) -> Result<UsIndustryDirectionalRankings, MooError> {
        self.us_industry_monitor.get(self.client.as_ref()).await
    }

    pub async fn resolve_industry_name_and_change(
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

    pub async fn resolve_industry_name(&self, code: &str) -> Option<String> {
        let (names, _) = self.resolve_industry_name_and_change().await;
        names.get(code).cloned()
    }

    pub async fn resolve_industry_change(&self, code: &str) -> Option<f64> {
        let (_, changes) = self.resolve_industry_name_and_change().await;
        changes.get(code).copied()
    }
}
