use moo::MooConfig;

#[test]
fn default_config_uses_local_opend() {
    let config = MooConfig::default();
    assert_eq!(config.opend_host, "127.0.0.1");
    assert_eq!(config.opend_port, 11111);
    assert_eq!(config.address(), "127.0.0.1:11111");
}

#[test]
fn config_has_only_connection_env_allowlist() {
    assert_eq!(
        MooConfig::ALLOWED_ENV,
        [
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
            "MOO_RATE_LIMIT_3203_WINDOW_MS"
        ]
    );
}
