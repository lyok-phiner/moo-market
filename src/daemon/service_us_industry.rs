use crate::{MooError, UsIndustryDirectionalRankings};

use super::DaemonService;

impl DaemonService {
    pub async fn us_industry_movers(&self) -> Result<UsIndustryDirectionalRankings, MooError> {
        self.us_industry_monitor.get(self.client.as_ref()).await
    }
}
