use std::collections::HashSet;

use crate::daemon::DaemonWatchlistClient;
use moo::{
    api::{Security, WatchlistGroup, WatchlistGroupType, WatchlistGroupTypeFilter},
    MooError,
};

/// Validate that a named group exists and is a Custom group.
pub(super) async fn validate_custom_group(
    client: &dyn DaemonWatchlistClient,
    group_name: &str,
) -> Result<WatchlistGroup, MooError> {
    let groups = client
        .get_user_security_groups_by_type(WatchlistGroupTypeFilter::Custom)
        .await?;
    groups
        .iter()
        .find(|g| g.name == group_name)
        .cloned()
        .ok_or_else(|| {
            MooError::UnexpectedResponse(format!("custom group not found: {group_name}"))
        })
        .and_then(|g| {
            if g.group_type != WatchlistGroupType::Custom {
                Err(MooError::UnexpectedResponse(format!(
                    "watchlist group is not custom: {}",
                    g.name
                )))
            } else {
                Ok(g)
            }
        })
}

pub(super) fn dedup_securities(securities: Vec<Security>) -> Vec<Security> {
    let mut seen = HashSet::new();
    securities
        .into_iter()
        .filter(|s| seen.insert(s.clone()))
        .collect()
}

pub(super) fn security_key(security: &Security) -> String {
    format!("{:?}:{}", security.market, security.code)
}
