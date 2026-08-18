//! Versioned semantic user settings. Unlike TUI preferences, this file owns
//! indicator policy that affects reproducible computations.
use crate::{AppConfig, MooError};
use moo_domain::{BenchmarkId, RsBenchmarkPolicy, Symbol, CURRENT_RS_BENCHMARK_POLICY_VERSION};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf};

pub const CURRENT_SEMANTIC_SETTINGS_VERSION: u32 = 2;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct RelativeStrengthSemanticSettings {
    pub default_benchmark: Option<String>,
    #[serde(default)]
    pub symbol_benchmarks: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SemanticUserSettings {
    pub version: u32,
    #[serde(default)]
    pub rs_benchmark: Option<String>,
    #[serde(default)]
    pub relative_strength: Option<RelativeStrengthSemanticSettings>,
}
impl Default for SemanticUserSettings {
    fn default() -> Self {
        Self {
            version: CURRENT_SEMANTIC_SETTINGS_VERSION,
            rs_benchmark: None,
            relative_strength: None,
        }
    }
}

pub fn resolve_semantic_settings_path() -> PathBuf {
    std::env::var("MOO_SEMANTIC_SETTINGS_PATH")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("data/semantic_settings.json"))
}

pub fn migrate_legacy_rs_benchmark(value: Option<&str>, path: &PathBuf) -> Result<(), String> {
    let Some(value) = value else { return Ok(()) };
    let id = BenchmarkId::parse(value).map_err(|e| format!("invalid legacy RS benchmark: {e}"))?;
    let mut settings = load_semantic_settings(path)?;
    if settings.relative_strength.is_none() {
        settings.relative_strength = Some(RelativeStrengthSemanticSettings {
            default_benchmark: Some(id.as_str().to_string()),
            symbol_benchmarks: BTreeMap::new(),
        });
        settings.rs_benchmark = None;
        save_semantic_settings(path, &settings)?;
    }
    Ok(())
}
pub fn load_semantic_settings(path: &PathBuf) -> Result<SemanticUserSettings, String> {
    match std::fs::read_to_string(path) {
        Ok(content) => {
            let mut settings: SemanticUserSettings = serde_json::from_str(&content)
                .map_err(|e| format!("cannot parse semantic settings: {e}"))?;
            if settings.version == 1 {
                settings.relative_strength = Some(RelativeStrengthSemanticSettings {
                    default_benchmark: settings.rs_benchmark.clone(),
                    symbol_benchmarks: BTreeMap::new(),
                });
                settings.rs_benchmark = None;
                settings.version = CURRENT_SEMANTIC_SETTINGS_VERSION;
            } else if settings.version != CURRENT_SEMANTIC_SETTINGS_VERSION {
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
    let absolute_path = std::fs::canonicalize(path)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(path));
    let before = load_semantic_settings(path).unwrap_or_default();
    tracing::info!(
        target: "semantic_settings_writer",
        event = "SEMANTIC_SETTINGS_WRITER",
        writer = "save_semantic_settings",
        call_site = "config::semantic_settings::save_semantic_settings",
        path = %absolute_path.display(),
        before_symbol_benchmarks = ?before.relative_strength.as_ref().map(|rs| &rs.symbol_benchmarks),
        after_symbol_benchmarks = ?settings.relative_strength.as_ref().map(|rs| &rs.symbol_benchmarks),
        reason = std::env::var("MOO_SEMANTIC_SETTINGS_WRITE_REASON").unwrap_or_else(|_| "unspecified".into()),
        "semantic settings production writer"
    );
    let bytes = serde_json::to_vec_pretty(settings).map_err(|e| e.to_string())?;
    crate::security::write_private_atomic(path, &bytes).map_err(|e| e.to_string())
}
pub fn resolve_rs_policy(
    config: &AppConfig,
    settings: &SemanticUserSettings,
) -> Result<RsBenchmarkPolicy, MooError> {
    let value = settings
        .relative_strength
        .as_ref()
        .and_then(|v| v.default_benchmark.as_deref())
        .or(settings.rs_benchmark.as_deref())
        .unwrap_or(&config.indicators.relative_strength.default_benchmark);
    let mut symbol_overrides = BTreeMap::new();
    if let Some(rs) = &settings.relative_strength {
        for (symbol, benchmark) in &rs.symbol_benchmarks {
            let symbol = Symbol::parse_qualified(symbol)
                .map_err(|e| MooError::InvalidConfig(format!("invalid semantic symbol: {e}")))?;
            let benchmark = BenchmarkId::parse(benchmark)
                .map_err(|e| MooError::InvalidConfig(format!("invalid semantic benchmark: {e}")))?;
            symbol_overrides.insert(symbol, benchmark);
        }
    }
    let policy = RsBenchmarkPolicy {
        version: config.indicators.relative_strength.policy_version,
        default: BenchmarkId::parse(value)
            .map_err(|e| MooError::InvalidConfig(format!("invalid semantic RS benchmark: {e}")))?,
        market_overrides: Default::default(),
        symbol_overrides,
    };
    if policy.version != CURRENT_RS_BENCHMARK_POLICY_VERSION {
        return Err(MooError::InvalidConfig(
            "unsupported RS policy version".into(),
        ));
    }
    Ok(policy)
}
