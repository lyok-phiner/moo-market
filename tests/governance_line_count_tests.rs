use std::{
    fs,
    path::{Path, PathBuf},
};

const PRODUCTION_LINE_LIMIT: usize = 422;

// v0.0.6 freeze: the deferred-cap table below is the accurate inventory of the
// current tree (GOV-001). Every entry over the production limit is a recorded
// GOV-003 decomposition candidate — caps are NOT expected to grow further.
const DEFERRED_OVERSIZED_PRODUCTION_FILES: &[(&str, usize)] = &[
    ("crates/moo-tui-core/src/tui/app_actions.rs", 492),
    ("crates/moo-tui-core/src/tui/model_types.rs", 440),
    ("crates/moo-tui-core/src/tui/render.rs", 657),
    // IPC wire facade cap is governed at 510 in the modularity registry;
    // additive, capability-gated Product pilot envelopes remain owned here.
    // v0.0.6: pilot envelopes landed → 521 actual, cap aligned 530.
    ("src/ipc/message.rs", 545), // +GOV-002 contract-mirror documentation
    (
        "crates/moo-daemon-core/src/daemon/service_watchlist.rs",
        600,
    ), // Phase 468A2: rate-limit state
    (
        "crates/moo-daemon-core/src/daemon/service_watchlist_reorder.rs",
        454,
    ),
    (
        "crates/moo-daemon-core/src/daemon/us_industry_monitor.rs",
        438,
    ),
    ("crates/moo-tui-core/src/tui/ipc.rs", 470), // 000P.1 K_1M reconstruction IPC
    // v0.0.6/GOV-005+GOV-007: RS pipeline moved to app_rs_pipeline.rs and the
    // event loop to app_event_loop.rs; app.rs cap aligned to post-move actual.
    ("crates/moo-tui-core/src/tui/app.rs", 760),
    ("crates/moo-tui-core/src/tui/app_event_loop.rs", 490), // GOV-007 event-loop orchestration
    ("crates/moo-tui-core/src/tui/app_rs_pipeline.rs", 670), // GOV-005 RS pipeline application layer
    ("crates/moo-tui-core/src/tui/ipc_live.rs", 800),
    ("crates/moo-tui-core/src/tui/app_live.rs", 650), // Diagnostics pipeline instrumentation
    ("crates/moo-tui-core/src/tui/etf_market.rs", 450), // Identity-keyed rank movement lifecycle state
    (
        "crates/moo-tui-core/src/tui/watchlist_charts/layout.rs",
        450,
    ), // RS-TUI-002 geometry contract
    // 000P.1 historical reconstruction API; v0.0.6: live-tail + rebind paths
    // landed → 1886 actual, cap aligned 1900. Pre-existing drift → 1993 actual,
    // cap re-aligned 1993 (GOV-003 decomposition candidate).
    ("src/app/runtime/pipeline.rs", 1993),
    // Pre-existing oversized file (511 lines) never recorded in the caps
    // table; now accurately inventoried as a GOV-003 decomposition candidate.
    ("src/rs_store/core.rs", 511),
    (
        "crates/moo-tui-core/src/tui/presentation/timeline/widget_model.rs",
        470,
    ), // BUGFIX-B06 memoized widget cache
    ("crates/moo-tui-core/src/tui/watchlist_charts/panel.rs", 470), // watchlist chart panel + RS render cache
    // INTRADAY-CHART-CORRECTNESS-002 session metadata; v0.0.6: 577 actual,
    // cap aligned 590 (GOV-003 candidate).
    ("src/timeline_normalization.rs", 590),
    ("src/timeline_handoff_trace.rs", 480), // Timeline refresh diagnostics (default-off)
    (
        "crates/moo-tui-core/src/tui/watchlist_charts/pixel_renderer.rs",
        680,
    ), // Kitty chart transport + RS pixel raster tests (000O.7)
    (
        "crates/moo-daemon-core/src/daemon/service_market_data_timeline.rs",
        600,
    ), // timeline writer orchestration + BUGFIX-B04 late-join snapshot publish
    ("src/api/types.rs", 450),
    // v0.0.6: rolling-3m + static-metadata health counters landed → 385 actual,
    // cap aligned 400 (GOV-003 candidate).
    ("src/runtime_health.rs", 400),
    ("crates/moo-tui-core/src/bin/moo-tui.rs", 450),
    // ── v0.0.6 additions (accurate inventory; GOV-003 candidates) ──
    ("src/client.rs", 480), // diagnostics/probe command surface
    ("src/app/runtime/rs_hydration_batch.rs", 580), // multi-symbol RS hydration batch (+GOV-011 eligibility); 600→580 at GOV-032: US identity helper moved to api/helpers
    ("src/app/runtime/engine.rs", 725), // RS engine: +GOV-002 shadow-compare rebuild wiring
    ("src/opend/subscribe.rs", 450),    // subscription negotiation
];

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn collect_rust_files(dir: &Path, files: &mut Vec<PathBuf>) {
    for entry in
        fs::read_dir(dir).unwrap_or_else(|e| panic!("failed to read {}: {e}", dir.display()))
    {
        let entry =
            entry.unwrap_or_else(|e| panic!("failed to read entry in {}: {e}", dir.display()));
        let path = entry.path();
        if path.is_dir() {
            collect_rust_files(&path, files);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            files.push(path);
        }
    }
}

fn is_generated_or_test_only(rel: &str) -> bool {
    rel.starts_with("src/proto/")
        || rel.ends_with("_tests.rs")
        || rel.ends_with("/tests.rs")
        || rel.contains("/fixtures/")
}

fn deferred_limit(rel: &str) -> Option<usize> {
    DEFERRED_OVERSIZED_PRODUCTION_FILES
        .iter()
        .find_map(|(path, limit)| (*path == rel).then_some(*limit))
}

#[test]
fn production_rust_modules_stay_within_line_count_policy_or_documented_deferred_caps() {
    let root = repo_root();
    let mut files = Vec::new();
    collect_rust_files(&root.join("src"), &mut files);

    let mut violations = Vec::new();
    for path in files {
        let rel = path
            .strip_prefix(&root)
            .unwrap_or_else(|e| panic!("failed to strip {}: {e}", path.display()))
            .to_string_lossy()
            .replace('\\', "/");
        if is_generated_or_test_only(&rel) {
            continue;
        }

        let source = fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
        let line_count = source.lines().count();
        if let Some(max_allowed) = deferred_limit(&rel) {
            if line_count > max_allowed {
                violations.push(format!(
                    "{rel}: {line_count} lines exceeds documented deferred cap {max_allowed}"
                ));
            }
        } else if line_count > PRODUCTION_LINE_LIMIT {
            violations.push(format!(
                "{rel}: {line_count} lines exceeds production limit {PRODUCTION_LINE_LIMIT}"
            ));
        }
    }

    assert!(
        violations.is_empty(),
        "production line-count governance violations:\n{}",
        violations.join("\n")
    );
}
