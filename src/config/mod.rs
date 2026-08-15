mod app_config;
mod legacy;
pub mod semantic_settings;
mod watchlist_config;

pub use app_config::AppConfig;
pub use legacy::MooConfig;
pub use semantic_settings::{
    load_semantic_settings, migrate_legacy_rs_benchmark, resolve_rs_policy,
    resolve_semantic_settings_path, save_semantic_settings, SemanticUserSettings,
    CURRENT_SEMANTIC_SETTINGS_VERSION,
};

pub use app_config::{
    load_app_config, load_app_config_from, parse_core_symbols, resolve_config_path,
    AppConfigOverrides, IndicatorsConfig, RelativeStrengthConfig, TuiConfig, DEFAULT_CONFIG_PATH,
    DEFAULT_CORE_SYMBOLS, MOO_CONFIG_PATH_ENV,
};
