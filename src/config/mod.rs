mod app_config;
mod legacy;
mod watchlist_config;

pub use app_config::AppConfig;
pub use legacy::MooConfig;

pub use app_config::{
    load_app_config, load_app_config_from, parse_core_symbols, resolve_config_path,
    AppConfigOverrides, IndicatorsConfig, RelativeStrengthIndicatorConfig, ThemeName, TuiConfig,
    DEFAULT_CONFIG_PATH, DEFAULT_CORE_SYMBOLS, MOO_CONFIG_PATH_ENV,
};
