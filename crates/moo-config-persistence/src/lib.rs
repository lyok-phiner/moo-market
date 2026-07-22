use std::{collections::BTreeMap, path::Path};

pub fn load_benchmark_assignments(path: &Path) -> Result<Option<BTreeMap<String, String>>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let bytes = std::fs::read(path)
        .map_err(|err| format!("failed to read benchmark assignments: {err}"))?;
    moo_persistence_foundation::parse_string_map(&bytes).map(Some)
}

pub fn save_benchmark_assignments(
    path: &Path,
    assignments: &BTreeMap<String, String>,
) -> Result<(), String> {
    let bytes = moo_persistence_foundation::serialize_string_map(assignments)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|err| format!("failed to create persistence directory: {err}"))?;
    }
    let temporary = path.with_extension("tmp");
    std::fs::write(&temporary, bytes)
        .map_err(|err| format!("failed to persist benchmark assignments: {err}"))?;
    std::fs::rename(&temporary, path)
        .map_err(|err| format!("failed to commit benchmark assignments: {err}"))
}
