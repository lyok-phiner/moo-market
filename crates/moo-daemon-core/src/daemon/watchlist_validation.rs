use std::collections::HashSet;

use crate::daemon::static_metadata::StaticMetadataSnapshot;
use moo::{
    api::{Security, WatchlistGroup, WatchlistGroupType},
    MooError,
};

/// Pure validation over an already-acquired immutable metadata snapshot.
pub(super) fn validate_custom_group(
    snapshot: &StaticMetadataSnapshot,
    group_name: &str,
) -> Result<WatchlistGroup, MooError> {
    snapshot
        .groups
        .iter()
        .find(|g| g.name == group_name)
        .cloned()
        .ok_or_else(|| {
            MooError::UnexpectedResponse(format!("custom group not found: {group_name}"))
        })
        .and_then(|g| {
            if g.group_type == WatchlistGroupType::Custom {
                Ok(g)
            } else {
                Err(MooError::UnexpectedResponse(format!(
                    "watchlist group is not custom: {}",
                    g.name
                )))
            }
        })
}

#[allow(dead_code)]
pub(super) fn validate_custom_group_names(
    groups: &[WatchlistGroup],
    group_name: &str,
) -> Result<WatchlistGroup, MooError> {
    groups
        .iter()
        .find(|g| g.name == group_name)
        .cloned()
        .ok_or_else(|| {
            MooError::UnexpectedResponse(format!("custom group not found: {group_name}"))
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

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::daemon::static_metadata::{
        StaticMetadataScope, StaticMetadataSnapshot, StaticMetadataSource,
        STATIC_METADATA_SCHEMA_VERSION,
    };
    use moo::api::{WatchlistGroup, WatchlistGroupType};

    fn group(name: &str, group_type: WatchlistGroupType) -> WatchlistGroup {
        WatchlistGroup {
            name: name.to_string(),
            group_type,
            raw_name_hex: None,
        }
    }

    fn snapshot(groups: Vec<WatchlistGroup>) -> StaticMetadataSnapshot {
        StaticMetadataSnapshot {
            schema_version: STATIC_METADATA_SCHEMA_VERSION,
            scope: StaticMetadataScope::default_profile(),
            revision: 0,
            created_at: "0".to_string(),
            refreshed_at: "0".to_string(),
            source: StaticMetadataSource::OpenDBootstrap,
            groups,
            members_by_group: HashMap::new(),
        }
    }

    #[test]
    fn v1_valid_custom_group_passes() {
        let snap = snapshot(vec![
            group("Mine", WatchlistGroupType::Custom),
            group("Sys", WatchlistGroupType::System),
        ]);
        let out = validate_custom_group(&snap, "Mine").unwrap();
        assert_eq!(out.name, "Mine");
        assert_eq!(out.group_type, WatchlistGroupType::Custom);
    }

    #[test]
    fn v2a_missing_group_fails() {
        let snap = snapshot(vec![group("Mine", WatchlistGroupType::Custom)]);
        let err = validate_custom_group(&snap, "NoSuch").unwrap_err();
        assert!(err.to_string().contains("custom group not found"));
    }

    #[test]
    fn v2b_system_group_not_custom_fails() {
        let snap = snapshot(vec![group("Sys", WatchlistGroupType::System)]);
        let err = validate_custom_group(&snap, "Sys").unwrap_err();
        assert!(err.to_string().contains("not custom"));
    }

    #[test]
    fn v5_validation_has_no_client_dependency_still_compiles() {
        // Pure layer: no DaemonWatchlistClient, no direct OpenD call.
        let snap = snapshot(vec![group("A", WatchlistGroupType::Custom)]);
        assert!(validate_custom_group(&snap, "A").is_ok());
    }

    // S11 — P196A: a System group present in the full snapshot must not make
    // Custom-only validation succeed incorrectly for the System group, and a
    // Custom group validation must ignore System groups.
    #[test]
    fn s11_system_group_ignored_by_validation() {
        let snap = snapshot(vec![
            group("Mine", WatchlistGroupType::Custom),
            group("Sys", WatchlistGroupType::System),
            group("AlsoSys", WatchlistGroupType::System),
        ]);
        // The Custom group validates fine despite System groups being present.
        let out = validate_custom_group(&snap, "Mine").unwrap();
        assert_eq!(out.group_type, WatchlistGroupType::Custom);
        // A System group is rejected as not a Custom group.
        let err = validate_custom_group(&snap, "Sys").unwrap_err();
        assert!(err.to_string().contains("not custom"));
    }
}
