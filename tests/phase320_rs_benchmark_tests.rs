use moo::{config::AppConfigOverrides, load_app_config_from, Market, Security};

#[test]
fn rs_default_benchmark_is_qqq_and_not_spy() {
    let config = load_app_config_from(None, false, AppConfigOverrides::default()).unwrap();
    assert_eq!(
        config.rs_benchmark_security(),
        Security::new(Market::Us, "QQQ")
    );
    assert_ne!(
        config.rs_benchmark_security(),
        Security::new(Market::Us, "SPY")
    );
}

#[test]
fn rs_benchmark_loads_from_toml_and_preserves_full_security() {
    let path = std::env::temp_dir().join(format!("moo-rs-{}.toml", std::process::id()));
    std::fs::write(
        &path,
        "[indicators.relative_strength]\nbenchmark = \"HK.2800\"\n",
    )
    .unwrap();
    let config = load_app_config_from(Some(&path), true, AppConfigOverrides::default()).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(
        config.rs_benchmark_security(),
        Security::new(Market::Hk, "2800")
    );
}

#[test]
fn rs_benchmark_environment_override_wins() {
    let config = load_app_config_from(
        None,
        false,
        AppConfigOverrides {
            rs_benchmark: Some("US.IWM".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        config.rs_benchmark_security(),
        Security::new(Market::Us, "IWM")
    );
}

#[test]
fn invalid_rs_benchmark_fails() {
    let result = load_app_config_from(
        None,
        false,
        AppConfigOverrides {
            rs_benchmark: Some("QQQ".into()),
            ..Default::default()
        },
    );
    assert!(result.is_err());
}

#[test]
fn runtime_request_uses_resolved_full_security_identity() {
    let request = moo::tui::ipc_live::build_relative_strength_request(
        vec![Security::new(Market::Us, "AAPL")],
        Security::new(Market::Hk, "QQQ"),
    );
    let moo::IpcRequest::EnsureRelativeStrengthK1m { securities, .. } = request else {
        panic!("unexpected request");
    };
    assert_eq!(securities[0], Security::new(Market::Hk, "QQQ"));
    assert!(!securities.contains(&Security::new(Market::Us, "QQQ")));
}
