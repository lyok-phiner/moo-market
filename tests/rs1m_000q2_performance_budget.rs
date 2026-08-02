//! 000Q.2 machine-readable budget and redundant-work acceptance checks.

#[test]
fn runtime_budget_contains_required_scenarios_and_hard_limits() {
    let source = std::fs::read_to_string("docs/performance/runtime_budget.toml").unwrap();
    for scenario in [
        "cold_start",
        "warm_start",
        "steady_after_hours",
        "live_flow",
        "lifecycle",
    ] {
        assert!(source.contains(&format!("scenario = \"{scenario}\"")));
    }
    for metric in [
        "identical_historical_requests",
        "duplicate_subscriptions",
        "historical_cache_hit_rate",
        "unchanged_model_builds",
        "unchanged_terminal_writes",
        "rs_model_builds_per_changed_symbol_revision",
        "task_growth_after_reconnect_cycles",
    ] {
        assert!(source.contains(&format!("metric = \"{metric}\"")));
    }
}
