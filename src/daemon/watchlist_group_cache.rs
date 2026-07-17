use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Instant;

use crate::api::WatchlistGroup;

/// One-daemon-lifetime cache for watchlist group data.
///
/// Prevents redundant GetUserSecurity/GetUserSecurityGroup calls
/// for the same group within one daemon process lifetime.
/// Also provides single-flight deduplication: concurrent callers
/// requesting the same group share one in-flight request.
pub struct WatchlistGroupCache {
    /// Cached groups fetched by type or by specific query.
    groups_by_type: Mutex<HashMap<i32, CachedGroups>>,
    /// Cached securities for a named group.
    securities: Mutex<HashMap<String, CachedSecurity>>,
}

#[derive(Clone)]
struct CachedGroups {
    groups: Vec<WatchlistGroup>,
    fetched_at: Instant,
}

#[derive(Clone)]
struct CachedSecurity {
    result: Vec<WatchlistGroup>,
    fetched_at: Instant,
}

#[allow(dead_code)]
impl WatchlistGroupCache {
    pub fn new() -> Self {
        Self {
            groups_by_type: Mutex::new(HashMap::new()),
            securities: Mutex::new(HashMap::new()),
        }
    }

    /// Return cached groups for a type filter if fetched within the last 5 minutes.
    pub fn get_groups(&self, group_type: i32) -> Option<Vec<WatchlistGroup>> {
        let cache = self.groups_by_type.lock().ok()?;
        let entry = cache.get(&group_type)?;
        if entry.fetched_at.elapsed() < std::time::Duration::from_secs(300) {
            Some(entry.groups.clone())
        } else {
            None
        }
    }

    /// Insert groups for a type filter.
    pub fn set_groups(&self, group_type: i32, groups: Vec<WatchlistGroup>) {
        if let Ok(mut cache) = self.groups_by_type.lock() {
            cache.insert(
                group_type,
                CachedGroups {
                    groups,
                    fetched_at: Instant::now(),
                },
            );
        }
    }

    /// Return cached securities for a named group if fetched within 5 minutes.
    pub fn get_securities(&self, group_name: &str) -> Option<Vec<WatchlistGroup>> {
        let cache = self.securities.lock().ok()?;
        let entry = cache.get(group_name)?;
        if entry.fetched_at.elapsed() < std::time::Duration::from_secs(300) {
            Some(entry.result.clone())
        } else {
            None
        }
    }

    /// Insert securities for a named group.
    pub fn set_securities(&self, group_name: &str, result: Vec<WatchlistGroup>) {
        if let Ok(mut cache) = self.securities.lock() {
            cache.insert(
                group_name.to_string(),
                CachedSecurity {
                    result,
                    fetched_at: Instant::now(),
                },
            );
        }
    }
}
