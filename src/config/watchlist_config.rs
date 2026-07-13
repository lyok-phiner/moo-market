use super::app_config::DaemonConfig;
use crate::MooError;

pub(super) fn validate_watchlist(config: &DaemonConfig) -> Result<(), MooError> {
    if let Some(group) = &config.watchlist_group {
        if group.trim().is_empty() {
            return Err(MooError::InvalidConfig(
                "daemon.watchlist_group is empty".into(),
            ));
        }
        crate::WatchlistGroupName::new(group.trim())
            .map_err(|_| MooError::InvalidConfig("daemon.watchlist_group is not valid".into()))?;
    }
    Ok(())
}
