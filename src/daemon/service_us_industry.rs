use crate::{MooError, UsIndustryTop40Result};

use super::DaemonService;

impl DaemonService {
    pub async fn us_industry_top40(&self) -> Result<UsIndustryTop40Result, MooError> {
        self.us_industry_monitor.get(self.client.as_ref()).await
    }
}
