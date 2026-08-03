use std::{collections::HashMap, fs, path::PathBuf};

#[derive(Debug, Clone)]
pub struct MetadataSymbol {
    pub id: String,
    pub symbol: String,
    pub path: String,
    pub owner: String,
    pub authority: String,
    pub specification: String,
    pub introduced_phase: String,
    pub status: String,
    pub replacement: String,
    pub rationale: String,
    pub production: bool,
    pub test_only: bool,
}

#[derive(Debug, Clone)]
pub struct MetadataDocument {
    pub specifications: HashMap<String, String>,
    pub symbols: Vec<MetadataSymbol>,
}

#[derive(Debug, Clone)]
pub struct RegistryEntry {
    pub path: String,
    pub symbol: String,
    pub classification: String,
    pub metadata_id: String,
    pub production: bool,
    pub allowed: bool,
}

pub fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

pub fn load() -> MetadataDocument {
    let text = fs::read_to_string(root().join("../../design/repository_metadata.toml"))
        .expect("repository metadata must exist");
    let value: toml::Value = toml::from_str(&text).expect("repository metadata must be valid TOML");
    let specifications = value
        .get("specifications")
        .and_then(toml::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    Some((
                        item.get("name")?.as_str()?.to_owned(),
                        item.get("path")?.as_str()?.to_owned(),
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    let symbols = value
        .get("symbols")
        .and_then(toml::Value::as_array)
        .map(|items| {
            items
                .iter()
                .map(|item| MetadataSymbol {
                    id: string(item, "id"),
                    symbol: string(item, "symbol"),
                    path: string(item, "path"),
                    owner: string(item, "owner"),
                    authority: string(item, "authority"),
                    specification: string(item, "specification"),
                    introduced_phase: string(item, "introduced_phase"),
                    status: string(item, "status"),
                    replacement: string(item, "replacement"),
                    rationale: string(item, "rationale"),
                    production: boolean(item, "production"),
                    test_only: boolean(item, "test_only"),
                })
                .collect()
        })
        .unwrap_or_default();
    MetadataDocument {
        specifications,
        symbols,
    }
}

pub fn load_registry() -> Vec<RegistryEntry> {
    let text = fs::read_to_string(root().join("../../design/timeline_ownership_registry.toml"))
        .expect("Timeline ownership registry must exist");
    let value: toml::Value = toml::from_str(&text).expect("ownership registry must be valid TOML");
    value
        .get("constructors")
        .and_then(toml::Value::as_array)
        .map(|items| {
            items
                .iter()
                .map(|item| RegistryEntry {
                    path: string(item, "path"),
                    symbol: string(item, "symbol"),
                    classification: string(item, "classification"),
                    metadata_id: string(item, "metadata_id"),
                    production: boolean(item, "production"),
                    allowed: boolean(item, "allowed"),
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn discover_timeline_constructors() -> Vec<String> {
    let mut files = Vec::new();
    collect_rs(&root().join("src"), &mut files);
    collect_rs(&root().join("crates"), &mut files);
    collect_rs(&root().join("tests"), &mut files);
    let mut discovered = files
        .into_iter()
        .flat_map(|path| {
            let relative = path
                .strip_prefix(root())
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let source = fs::read_to_string(path).unwrap();
            source
                .lines()
                .enumerate()
                .filter_map(move |(line, text)| {
                    if !text.contains("TimelinePointView {")
                        || text.contains("struct TimelinePointView")
                        || text.contains("contains(\"TimelinePointView {")
                        || text.contains("contains(\"LegacyTimelineOutput")
                    {
                        return None;
                    }
                    Some(format!("{relative}:{line}"))
                })
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    discovered.sort();
    discovered
}

fn collect_rs(path: &PathBuf, files: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(path) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rs(&path, files);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            files.push(path);
        }
    }
}

fn string(item: &toml::Value, key: &str) -> String {
    item.get(key)
        .and_then(toml::Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn boolean(item: &toml::Value, key: &str) -> bool {
    item.get(key)
        .and_then(toml::Value::as_bool)
        .unwrap_or(false)
}
