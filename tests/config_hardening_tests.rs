use std::{fs, path::PathBuf};

use moo::{load_app_config_from, AppConfigOverrides};

fn temp_file(name: &str, contents: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "moo-phase306-{name}-{}-{}.toml",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::write(&path, contents).unwrap();
    path
}

#[test]
fn built_in_defaults_used_when_no_file_or_env() {
    let config = load_app_config_from(None, false, AppConfigOverrides::default()).unwrap();
    assert_eq!(config.daemon.opend_port, 11111);
    assert_eq!(config.tui.deprecated_theme, None);
    assert_eq!(config.market_data.core_symbols.len(), 4);
}

#[test]
fn config_file_and_environment_precedence_is_resolved() {
    let path = temp_file(
        "precedence",
        r#"[daemon]
opend_port = 22222
[market_data]
core_symbols = ["US.AAPL"]
[tui]
theme = "classic"
"#,
    );
    let from_file = load_app_config_from(Some(&path), true, AppConfigOverrides::default()).unwrap();
    assert_eq!(from_file.daemon.opend_port, 22222);
    assert_eq!(from_file.market_data.core_symbols, ["US.AAPL"]);
    assert_eq!(from_file.tui.deprecated_theme.as_deref(), Some("classic"));

    let overrides = AppConfigOverrides {
        opend_port: Some("33333".into()),
        core_symbols: Some("US.IWM,US.IWB".into()),
        ..Default::default()
    };
    let resolved = load_app_config_from(Some(&path), true, overrides).unwrap();
    assert_eq!(resolved.daemon.opend_port, 33333);
    assert_eq!(resolved.market_data.core_symbols, ["US.IWM", "US.IWB"]);
    assert_eq!(resolved.tui.deprecated_theme.as_deref(), Some("classic"));
    fs::remove_file(path).unwrap();
}

#[test]
fn environment_overrides_builtins_and_empty_disables() {
    let override_config = AppConfigOverrides {
        opend_port: Some("44444".into()),
        core_symbols: Some(String::new()),
        ..Default::default()
    };
    let config = load_app_config_from(None, false, override_config).unwrap();
    assert_eq!(config.daemon.opend_port, 44444);
    assert!(config.market_data.core_symbols.is_empty());
}

#[test]
fn legacy_tui_theme_field_is_inert_for_backward_deserialization() {
    let path = temp_file("legacy-theme", "[tui]\ntheme = \"unknown\"\n");
    let config = load_app_config_from(Some(&path), true, Default::default()).unwrap();
    assert_eq!(config.tui.deprecated_theme.as_deref(), Some("unknown"));
    assert_eq!(
        moo_tui_core::tui::theme::active_theme().name,
        "Terminal Black"
    );
    fs::remove_file(path).unwrap();
}

#[test]
fn empty_config_array_disables_defaults() {
    let path = temp_file("empty", "[market_data]\ncore_symbols = []\n");
    let config = load_app_config_from(Some(&path), true, Default::default()).unwrap();
    assert!(config.market_data.core_symbols.is_empty());
    fs::remove_file(path).unwrap();
}

#[test]
fn missing_and_malformed_paths_have_explicit_behavior() {
    let missing = std::env::temp_dir().join("moo-phase306-definitely-missing.toml");
    let allowed = load_app_config_from(Some(&missing), false, Default::default()).unwrap();
    assert_eq!(allowed.daemon.opend_port, 11111);
    let error = load_app_config_from(Some(&missing), true, Default::default()).unwrap_err();
    assert!(error.to_string().contains(missing.to_str().unwrap()));

    let malformed = temp_file("malformed", "[daemon\nopend_port = nope");
    let error = load_app_config_from(Some(&malformed), true, Default::default()).unwrap_err();
    assert!(error.to_string().contains(malformed.to_str().unwrap()));
    fs::remove_file(malformed).unwrap();
}

#[test]
fn validation_runs_after_overrides() {
    for (name, overrides) in [
        (
            "invalid port",
            AppConfigOverrides {
                opend_port: Some("nope".into()),
                ..Default::default()
            },
        ),
        (
            "zero port",
            AppConfigOverrides {
                opend_port: Some("0".into()),
                ..Default::default()
            },
        ),
        (
            "empty socket",
            AppConfigOverrides {
                ipc_socket_path: Some(String::new()),
                ..Default::default()
            },
        ),
        (
            "empty state",
            AppConfigOverrides {
                subscription_state_path: Some(String::new()),
                ..Default::default()
            },
        ),
        (
            "invalid log",
            AppConfigOverrides {
                log_level: Some("verbose".into()),
                ..Default::default()
            },
        ),
        (
            "bare symbol",
            AppConfigOverrides {
                core_symbols: Some("SPY".into()),
                ..Default::default()
            },
        ),
        (
            "invalid symbol",
            AppConfigOverrides {
                core_symbols: Some("XX.SPY".into()),
                ..Default::default()
            },
        ),
    ] {
        assert!(
            load_app_config_from(None, false, overrides).is_err(),
            "{name}"
        );
    }
}

#[test]
fn invalid_core_symbol_in_file_fails() {
    let path = temp_file("bad-symbol", "[market_data]\ncore_symbols = [\"SPY\"]\n");
    assert!(load_app_config_from(Some(&path), true, Default::default()).is_err());
    fs::remove_file(path).unwrap();
}

#[test]
fn unknown_config_field_behavior_is_explicit() {
    let path = temp_file("unknown", "[daemon]\nopend_por = 11111\n");
    let error = load_app_config_from(Some(&path), true, Default::default()).unwrap_err();
    assert!(error.to_string().contains("unknown field"));
    fs::remove_file(path).unwrap();
}

#[test]
fn app_config_is_only_production_config_loader() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let app = fs::read_to_string(root.join("src/config/app_config.rs")).unwrap();
    let daemon =
        fs::read_to_string(root.join("crates/moo-daemon-core/src/bin/moo-daemon.rs")).unwrap();
    let runtime =
        fs::read_to_string(root.join("crates/moo-daemon-core/src/bin/moo-daemon/runtime.rs"))
            .unwrap();

    assert_eq!(app.matches("toml::from_str").count(), 1);
    assert_eq!(
        app.matches("std::env::var(\"MOO_CORE_SYMBOLS\")").count(),
        1
    );
    let lifecycle =
        fs::read_to_string(root.join("crates/moo-daemon-core/src/daemon/lifecycle_config.rs"))
            .unwrap();
    assert!(!lifecycle.contains("MOO_CORE_SYMBOLS"));
    assert!(!lifecycle.contains("core_symbols:"));
    // 000S.10: the binary is a thin lifecycle dispatcher; DaemonStartup is
    // resolved by command::run_daemon inside the daemon command module.
    let command =
        fs::read_to_string(root.join("crates/moo-daemon-core/src/bin/moo-daemon/command.rs"))
            .unwrap();
    assert!(command.contains("DaemonStartup::resolve()?"));
    assert!(!daemon.contains("DaemonStartup::resolve"));
    assert!(runtime.contains("let app_config = load_app_config()?;"));
    assert!(!runtime.contains("MooConfig::from_env()"));
    assert!(runtime.contains("app_config.core_symbols_securities()"));
}
