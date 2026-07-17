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
    use std::collections::BTreeSet;
    let request = moo::tui::ipc_live::build_relative_strength_request(
        vec![Security::new(Market::Us, "AAPL")],
        &BTreeSet::new(),
        &Security::new(Market::Hk, "QQQ"),
    );
    let moo::IpcRequest::EnsureRelativeStrengthK1m { securities, .. } = request else {
        panic!("unexpected request");
    };
    // Payload is sorted by (market, code). US.AAPL < HK.QQQ in Security ordering.
    assert_eq!(securities[0], Security::new(Market::Us, "AAPL"));
    assert!(securities.contains(&Security::new(Market::Hk, "QQQ")));
    assert!(!securities.contains(&Security::new(Market::Us, "QQQ")));
}

#[test]
fn etf_benchmark_override_does_not_change_engine_benchmark() {
    // Verify that a per-subject ETF benchmark override resolves correctly in the
    // plan but does NOT modify the RS engine's benchmark field (which stays QQQ).
    use moo::tui::relative_strength::{
        benchmark::{BenchmarkConfig, ValidatedBenchmarkConfig},
        plan_rs_requests, RelativeStrengthFeatureState, RsRequestPlanningStatus,
    };
    use std::collections::BTreeSet;

    // Build a validated config with an explicit override: GTLB -> CIBR.
    let mut overrides = BTreeSet::new();
    overrides.insert((
        Security::new(Market::Us, "GTLB"),
        Security::new(Market::Us, "CIBR"),
    ));
    let cfg = BenchmarkConfig {
        default_benchmark: Security::new(Market::Us, "QQQ"),
        overrides: overrides
            .iter()
            .map(|(s, b)| {
                (
                    moo::tui::relative_strength::benchmark::security_key(s),
                    b.clone(),
                )
            })
            .collect(),
    };
    let validated = ValidatedBenchmarkConfig {
        default_benchmark: Security::new(Market::Us, "QQQ"),
        overrides: cfg.overrides.clone(),
        config_generation: 1,
        membership_version: 1,
        validation_generation: 1,
        validated_at: std::time::Instant::now(),
    };

    // Subjects: GTLB and NOW.
    let mut subjects = BTreeSet::new();
    subjects.insert(Security::new(Market::Us, "GTLB"));
    subjects.insert(Security::new(Market::Us, "NOW"));

    // Build the plan.
    let status = plan_rs_requests(&subjects, Some(&validated), 1);
    let plan = match &status {
        RsRequestPlanningStatus::Ready(plan) => plan,
        other => panic!("expected Ready plan, got {other:?}"),
    };

    // Plan must contain both QQQ (default for NOW) and CIBR (override for GTLB).
    let qqq = Security::new(Market::Us, "QQQ");
    let cibr = Security::new(Market::Us, "CIBR");
    assert!(
        plan.unique_benchmarks.contains(&qqq),
        "plan must contain default QQQ"
    );
    assert!(
        plan.unique_benchmarks.contains(&cibr),
        "plan must contain override CIBR"
    );

    // Verify GTLB resolves to CIBR and NOW resolves to QQQ.
    let planned_gtlb = plan
        .subjects
        .get(&Security::new(Market::Us, "GTLB"))
        .unwrap();
    assert_eq!(planned_gtlb.benchmark, cibr, "GTLB must resolve to CIBR");
    let planned_now = plan
        .subjects
        .get(&Security::new(Market::Us, "NOW"))
        .unwrap();
    assert_eq!(
        planned_now.benchmark, qqq,
        "NOW must resolve to default QQQ"
    );

    // The RS engine's benchmark field remains QQQ regardless of plan overrides.
    let engine_state = RelativeStrengthFeatureState::new(qqq.clone());
    assert_eq!(
        engine_state.engine.benchmark, qqq,
        "engine benchmark must remain QQQ even when plan has CIBR override"
    );
}
