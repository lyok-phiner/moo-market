//! Versioned semantic user settings. Unlike TUI preferences, this file owns
//! indicator policy that affects reproducible computations.
use crate::{AppConfig, MooError};
use moo_domain::{BenchmarkId, RsBenchmarkPolicy, CURRENT_RS_BENCHMARK_POLICY_VERSION};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const CURRENT_SEMANTIC_SETTINGS_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SemanticUserSettings {
    pub version: u32,
    #[serde(default)]
    pub rs_benchmark: Option<String>,
}
impl Default for SemanticUserSettings {
    fn default() -> Self {
        Self {
            version: CURRENT_SEMANTIC_SETTINGS_VERSION,
            rs_benchmark: None,
        }
    }
}

pub fn resolve_semantic_settings_path() -> PathBuf {
    std::env::var("MOO_SEMANTIC_SETTINGS_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("data/semantic_settings.json"))
}

pub fn migrate_legacy_rs_benchmark(value: Option<&str>, path: &PathBuf) -> Result<(), String> {
    let Some(value) = value else {
        return Ok(());
    };
    let id = BenchmarkId::parse(value).map_err(|e| format!("invalid legacy RS benchmark: {e}"))?;
    let mut settings = load_semantic_settings(path)?;
    if settings.rs_benchmark.is_none() {
        settings.rs_benchmark = Some(id.as_str().to_string());
        save_semantic_settings(path, &settings)?;
    }
    Ok(())
}
pub fn load_semantic_settings(path: &PathBuf) -> Result<SemanticUserSettings, String> {
    match std::fs::read_to_string(path) {
        Ok(content) => {
            let settings: SemanticUserSettings = serde_json::from_str(&content)
                .map_err(|e| format!("cannot parse semantic settings: {e}"))?;
            if settings.version != CURRENT_SEMANTIC_SETTINGS_VERSION {
                return Err(format!(
                    "semantic settings version mismatch: {}",
                    settings.version
                ));
            }
            Ok(settings)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(SemanticUserSettings::default()),
        Err(e) => Err(format!("cannot read semantic settings: {e}")),
    }
}
pub fn save_semantic_settings(
    path: &PathBuf,
    settings: &SemanticUserSettings,
) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(settings).map_err(|e| e.to_string())?;
    crate::security::write_private_atomic(path, &bytes).map_err(|e| e.to_string())
}
pub fn resolve_rs_policy(
    config: &AppConfig,
    settings: &SemanticUserSettings,
) -> Result<RsBenchmarkPolicy, MooError> {
    let value = settings
        .rs_benchmark
        .as_deref()
        .unwrap_or(&config.indicators.relative_strength.default_benchmark);
    let policy = RsBenchmarkPolicy {
        version: config.indicators.relative_strength.policy_version,
        default: BenchmarkId::parse(value)
            .map_err(|e| MooError::InvalidConfig(format!("invalid semantic RS benchmark: {e}")))?,
        market_overrides: Default::default(),
        symbol_overrides: Default::default(),
    };
    if policy.version != CURRENT_RS_BENCHMARK_POLICY_VERSION {
        return Err(MooError::InvalidConfig(
            "unsupported RS policy version".into(),
        ));
    }
    Ok(policy)
}
