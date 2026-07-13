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
    if config.enable_watchlist_write && config.watchlist_group.is_none() {
        return Err(MooError::InvalidConfig(
            "Watchlist writes are enabled but no watchlist group is configured. Set [daemon].watchlist_group in TOML or MOO_WATCHLIST_GROUP.".into(),
        ));
    }
    Ok(())
}
