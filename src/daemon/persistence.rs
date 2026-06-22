use std::path::Path;

use crate::{daemon::PersistedSubscription, MooError};

pub fn write_subscriptions(
    path: impl AsRef<Path>,
    subscriptions: &[PersistedSubscription],
) -> Result<(), MooError> {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|err| {
            MooError::PersistenceError(format!(
                "failed to create subscription state parent {}: {err}",
                parent.display()
            ))
        })?;
    }
    let json = serde_json::to_string_pretty(subscriptions).map_err(|err| {
        MooError::PersistenceError(format!(
            "failed to serialize subscriptions for {}: {err}",
            path.display()
        ))
    })?;
    std::fs::write(path, json).map_err(|err| {
        MooError::PersistenceError(format!(
            "failed to write subscriptions to {}: {err}",
            path.display()
        ))
    })
}

pub fn read_subscriptions(path: impl AsRef<Path>) -> Result<Vec<PersistedSubscription>, MooError> {
    let path = path.as_ref();
    if !path.exists() {
        return Ok(Vec::new());
    }
    let json = std::fs::read_to_string(path).map_err(|err| {
        MooError::PersistenceError(format!(
            "failed to read subscriptions from {}: {err}",
            path.display()
        ))
    })?;
    serde_json::from_str(&json).map_err(|err| {
        MooError::PersistenceError(format!(
            "failed to parse subscriptions from {}: {err}",
            path.display()
        ))
    })
}
