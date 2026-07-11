mod app_config;
mod legacy;

pub use app_config::AppConfig;
pub use legacy::MooConfig;

pub use app_config::{
    load_app_config, resolve_config_path, DEFAULT_CONFIG_PATH, MOO_CONFIG_PATH_ENV,
};
