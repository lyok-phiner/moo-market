use std::{env, time::Duration};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    Invalid(String),
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(message) => write!(f, "invalid configuration: {message}"),
        }
    }
}

impl std::error::Error for ConfigError {}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MooConfig {
    pub opend_host: String,
    pub opend_port: u16,
    pub connect_timeout_ms: u64,
    pub request_timeout_ms: u64,
}

impl Default for MooConfig {
    fn default() -> Self {
        Self {
            opend_host: "127.0.0.1".into(),
            opend_port: 11111,
            connect_timeout_ms: 5_000,
            request_timeout_ms: 10_000,
        }
    }
}

impl MooConfig {
    pub const ALLOWED_ENV: [&'static str; 15] = [
        "MOO_OPEND_HOST",
        "MOO_OPEND_PORT",
        "MOO_CONNECT_TIMEOUT_MS",
        "MOO_REQUEST_TIMEOUT_MS",
        "MOO_OPEND_RATE_LIMIT_ENABLED",
        "MOO_OPEND_RATE_LIMIT_MODE",
        "MOO_OPEND_RATE_LIMIT_SAFETY_MARGIN_MS",
        "MOO_RATE_LIMIT_3222_CAPACITY",
        "MOO_RATE_LIMIT_3222_WINDOW_MS",
        "MOO_RATE_LIMIT_3213_CAPACITY",
        "MOO_RATE_LIMIT_3213_WINDOW_MS",
        "MOO_RATE_LIMIT_3214_CAPACITY",
        "MOO_RATE_LIMIT_3214_WINDOW_MS",
        "MOO_RATE_LIMIT_3203_CAPACITY",
        "MOO_RATE_LIMIT_3203_WINDOW_MS",
    ];

    pub fn from_env() -> Result<Self, ConfigError> {
        let mut config = Self::default();
        if let Ok(host) = env::var("MOO_OPEND_HOST") {
            if host.trim().is_empty() {
                return Err(ConfigError::Invalid("MOO_OPEND_HOST is empty".into()));
            }
            config.opend_host = host;
        }
        if let Ok(port) = env::var("MOO_OPEND_PORT") {
            config.opend_port = port
                .parse()
                .map_err(|_| ConfigError::Invalid("MOO_OPEND_PORT must be u16".into()))?;
        }
        if let Ok(timeout) = env::var("MOO_CONNECT_TIMEOUT_MS") {
            config.connect_timeout_ms = parse_timeout("MOO_CONNECT_TIMEOUT_MS", &timeout)?;
        }
        if let Ok(timeout) = env::var("MOO_REQUEST_TIMEOUT_MS") {
            config.request_timeout_ms = parse_timeout("MOO_REQUEST_TIMEOUT_MS", &timeout)?;
        }
        config.validate()?;
        Ok(config)
    }

    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.opend_host.trim().is_empty() {
            return Err(ConfigError::Invalid("opend_host is empty".into()));
        }
        if self.opend_port == 0 {
            return Err(ConfigError::Invalid("opend_port must be non-zero".into()));
        }
        if self.connect_timeout_ms == 0 || self.request_timeout_ms == 0 {
            return Err(ConfigError::Invalid("timeouts must be non-zero".into()));
        }
        Ok(())
    }

    pub fn address(&self) -> String {
        format!("{}:{}", self.opend_host, self.opend_port)
    }
    pub fn connect_timeout(&self) -> Duration {
        Duration::from_millis(self.connect_timeout_ms)
    }
    pub fn request_timeout(&self) -> Duration {
        Duration::from_millis(self.request_timeout_ms)
    }
}

fn parse_timeout(name: &str, value: &str) -> Result<u64, ConfigError> {
    let parsed = value
        .parse::<u64>()
        .map_err(|_| ConfigError::Invalid(format!("{name} must be u64 milliseconds")))?;
    if parsed == 0 {
        return Err(ConfigError::Invalid(format!("{name} must be non-zero")));
    }
    Ok(parsed)
}
