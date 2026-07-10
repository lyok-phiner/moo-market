use crate::{MooError, PeriodRankResult};

use super::DaemonService;

impl DaemonService {
    pub async fn us_five_minute_gainers(&self) -> Result<PeriodRankResult, MooError> {
        self.client.get_us_five_minute_gainers().await
    }
}
