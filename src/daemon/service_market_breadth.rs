use crate::{MarketBreadthSnapshot, MooError};

use super::DaemonService;

impl DaemonService {
    /// Fetch US market breadth (rise/fall distribution) from OpenD.
    pub async fn get_rise_fall_distribution(&self) -> Result<MarketBreadthSnapshot, MooError> {
        self.client.get_rise_fall_distribution().await
    }
}
