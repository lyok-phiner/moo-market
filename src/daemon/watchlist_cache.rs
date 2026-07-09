use std::time::Instant;

use crate::api::WatchlistGroup;

/// TTL cache for custom group list (GetUserSecurityGroup Custom=1 result).
pub struct CustomGroupCache {
    groups: Vec<WatchlistGroup>,
    loaded_at: Instant,
}

impl CustomGroupCache {
    pub fn new(groups: Vec<WatchlistGroup>) -> Self {
        Self {
            groups,
            loaded_at: Instant::now(),
        }
    }

    pub fn groups(&self) -> &[WatchlistGroup] {
        &self.groups
    }

    pub fn is_fresh(&self, ttl: std::time::Duration) -> bool {
        self.loaded_at.elapsed() < ttl
    }

    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }
}
