use std::path::Path;

use crate::daemon::PersistedSubscription;
use moo::MooError;

use moo_persistence_foundation::{parse_json, serialize_json};

pub fn write_subscriptions(
    path: impl AsRef<Path>,
    subscriptions: &[PersistedSubscription],
) -> Result<(), MooError> {
    let path = path.as_ref();
    let json = serialize_json(subscriptions).map_err(|err| {
        MooError::PersistenceError(format!(
            "failed to serialize subscriptions for {}: {err}",
            path.display()
        ))
    })?;
    moo::security::write_private_atomic(path, &json).map_err(|err| {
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
    let json = std::fs::read(path).map_err(|err| {
        MooError::PersistenceError(format!(
            "failed to read subscriptions from {}: {err}",
            path.display()
        ))
    })?;
    parse_json(&json).map_err(|err| {
        MooError::PersistenceError(format!(
            "failed to parse subscriptions from {}: {err}",
            path.display()
        ))
    })
}
