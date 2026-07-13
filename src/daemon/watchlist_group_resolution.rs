use crate::{MooError, WatchlistGroup, WatchlistGroupName, WatchlistGroupType};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum WatchlistGroupResolutionSource {
    AutoUnique,
    Configured,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ValidatedWatchlistGroup {
    pub name: WatchlistGroupName,
    pub source: WatchlistGroupResolutionSource,
    pub custom_group_count: usize,
}

pub fn resolve_watchlist_target_group(
    groups: &[WatchlistGroup],
    configured: Option<&WatchlistGroupName>,
) -> Result<ValidatedWatchlistGroup, MooError> {
    let custom: Vec<_> = groups
        .iter()
        .filter(|g| g.group_type == WatchlistGroupType::Custom)
        .collect();
    match (custom.as_slice(), configured) {
        ([], _) => Err(MooError::InvalidConfig(
            "No custom Watchlist group exists in OpenD".into(),
        )),
        ([only], None) => validated(only, WatchlistGroupResolutionSource::AutoUnique, 1),
        ([only], Some(wanted)) if only.name == wanted.as_str() => {
            validated(only, WatchlistGroupResolutionSource::Configured, 1)
        }
        ([only], Some(wanted)) => Err(MooError::InvalidConfig(format!(
            "Configured Watchlist group '{}' does not match the only custom group '{}'",
            wanted.as_str(),
            only.name
        ))),
        (many, None) => Err(MooError::InvalidConfig(format!(
            "Multiple custom Watchlist groups found; configure one explicitly: {}",
            names(many)
        ))),
        (many, Some(wanted)) => {
            let matches: Vec<_> = many.iter().filter(|g| g.name == wanted.as_str()).collect();
            match matches.as_slice() {
                [one] => validated(one, WatchlistGroupResolutionSource::Configured, many.len()),
                [] => Err(MooError::InvalidConfig(format!(
                    "Configured custom Watchlist group '{}' was not found in OpenD",
                    wanted.as_str()
                ))),
                _ => Err(MooError::InvalidConfig(format!(
                    "Configured Watchlist group '{}' is ambiguous; rename duplicate groups",
                    wanted.as_str()
                ))),
            }
        }
    }
}
fn validated(
    group: &WatchlistGroup,
    source: WatchlistGroupResolutionSource,
    count: usize,
) -> Result<ValidatedWatchlistGroup, MooError> {
    Ok(ValidatedWatchlistGroup {
        name: WatchlistGroupName::new(group.name.clone())
            .map_err(|_| MooError::WatchlistInvalidGroupName)?,
        source,
        custom_group_count: count,
    })
}
fn names(groups: &[&WatchlistGroup]) -> String {
    groups
        .iter()
        .map(|g| g.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn g(name: &str, kind: WatchlistGroupType) -> WatchlistGroup {
        WatchlistGroup {
            name: name.into(),
            group_type: kind,
            raw_name_hex: None,
        }
    }
    #[test]
    fn zero_errors() {
        assert!(resolve_watchlist_target_group(&[], None)
            .unwrap_err()
            .to_string()
            .contains("No custom"));
    }
    #[test]
    fn one_auto_resolves() {
        assert_eq!(
            resolve_watchlist_target_group(&[g("Only", WatchlistGroupType::Custom)], None)
                .unwrap()
                .name
                .as_str(),
            "Only"
        );
    }
    #[test]
    fn systems_are_ignored() {
        assert_eq!(
            resolve_watchlist_target_group(
                &[
                    g("Sys", WatchlistGroupType::System),
                    g("Only", WatchlistGroupType::Custom)
                ],
                None
            )
            .unwrap()
            .name
            .as_str(),
            "Only"
        );
    }
    #[test]
    fn multiple_need_config() {
        assert!(resolve_watchlist_target_group(
            &[
                g("A", WatchlistGroupType::Custom),
                g("B", WatchlistGroupType::Custom)
            ],
            None
        )
        .is_err());
    }
    #[test]
    fn multiple_exact_resolves() {
        let b = WatchlistGroupName::new("B").unwrap();
        assert_eq!(
            resolve_watchlist_target_group(
                &[
                    g("A", WatchlistGroupType::Custom),
                    g("B", WatchlistGroupType::Custom)
                ],
                Some(&b)
            )
            .unwrap()
            .name,
            b
        );
    }
    #[test]
    fn duplicate_rejected() {
        let a = WatchlistGroupName::new("A").unwrap();
        assert!(resolve_watchlist_target_group(
            &[
                g("A", WatchlistGroupType::Custom),
                g("A", WatchlistGroupType::Custom)
            ],
            Some(&a)
        )
        .is_err());
    }
}
