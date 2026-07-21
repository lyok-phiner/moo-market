use crate::MooError;
use std::{collections::BTreeMap, path::PathBuf};

const DEFAULT_PATH: &str = "data/rs_benchmark_overrides.json";
const PATH_ENV: &str = "MOO_RS_BENCHMARK_ASSIGNMENTS_PATH";

pub fn resolve_path() -> PathBuf {
    std::env::var_os(PATH_ENV)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_PATH))
}

pub fn load(path: &PathBuf) -> Result<Option<BTreeMap<String, String>>, MooError> {
    if !path.exists() {
        return Ok(None);
    }
    let bytes = std::fs::read(path).map_err(|err| {
        MooError::PersistenceError(format!("failed to read benchmark assignments: {err}"))
    })?;
    let values = serde_json::from_slice(&bytes).map_err(|err| {
        MooError::PersistenceError(format!("failed to parse benchmark assignments: {err}"))
    })?;
    Ok(Some(values))
}

pub fn save(path: &PathBuf, assignments: &BTreeMap<String, String>) -> Result<(), MooError> {
    let bytes = serde_json::to_vec_pretty(assignments).map_err(|err| {
        MooError::PersistenceError(format!("failed to serialize benchmark assignments: {err}"))
    })?;
    crate::security::write_private_atomic(path, &bytes).map_err(|err| {
        MooError::PersistenceError(format!("failed to persist benchmark assignments: {err}"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_store_is_optional() {
        let path = std::env::temp_dir().join(format!("moo-rs-missing-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        assert_eq!(load(&path).unwrap(), None);
    }

    #[test]
    fn round_trip_is_atomic_store_compatible() {
        let path = std::env::temp_dir().join(format!("moo-rs-roundtrip-{}", std::process::id()));
        let mut values = BTreeMap::new();
        values.insert("US.AAPL".to_string(), "US.XLK".to_string());
        save(&path, &values).unwrap();
        assert_eq!(load(&path).unwrap(), Some(values));
        let _ = std::fs::remove_file(path);
    }
}
