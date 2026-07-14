use crate::{MooError, UsIndustryTop20Result};

use super::DaemonService;

impl DaemonService {
    pub async fn us_industry_top20(&self) -> Result<UsIndustryTop20Result, MooError> {
        self.us_industry_monitor.get(self.client.as_ref()).await
    }
}
