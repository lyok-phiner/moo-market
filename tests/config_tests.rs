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
            "MOO_REQUEST_TIMEOUT_MS"
        ]
    );
}
