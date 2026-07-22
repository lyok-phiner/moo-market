use crate::MooError;
use moo_config_persistence::{load_benchmark_assignments, save_benchmark_assignments};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

const DEFAULT_PATH: &str = "data/rs_benchmark_overrides.json";
const PATH_ENV: &str = "MOO_RS_BENCHMARK_ASSIGNMENTS_PATH";

pub fn resolve_path() -> PathBuf {
    std::env::var_os(PATH_ENV)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_PATH))
}

pub fn load(path: &Path) -> Result<Option<BTreeMap<String, String>>, MooError> {
    load_benchmark_assignments(path).map_err(MooError::PersistenceError)
}

pub fn save(path: &Path, assignments: &BTreeMap<String, String>) -> Result<(), MooError> {
    save_benchmark_assignments(path, assignments).map_err(MooError::PersistenceError)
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
