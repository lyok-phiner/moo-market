//! Governance artifact guard tests.
//!
//! These tests verify that required governance documents exist and
//! contain stable content markers. They are not full contract checks.
//! Do not make them depend on exact wording.
//!
//! If a file is moved or removed, these tests will fail and the
//! governance process must be explicitly updated first.

use std::path::Path;

/// Paths relative to the crate root (where Cargo.toml lives).
const AGENTS_MD: &str = "AGENTS.md";
const BASELINE_DOC: &str = "docs/daemon_operational_baseline.md";
const GOVERNANCE_DOC: &str = "docs/post_baseline_change_governance.md";
const PROPOSAL_TEMPLATE: &str = "tasks/templates/phase-change-proposal-template.md";
const REPORT_TEMPLATE: &str = "reports/templates/phase-report-template.md";

fn file_exists(path: &str) -> bool {
    Path::new(path).exists()
}

fn file_contains(path: &str, marker: &str) -> bool {
    std::fs::read_to_string(path)
        .ok()
        .map(|content| content.contains(marker))
        .unwrap_or(false)
}

// ── Existence checks ─────────────────────────────────────────────

#[test]
fn agents_md_exists() {
    assert!(file_exists(AGENTS_MD), "AGENTS.md must exist at repo root");
}

#[test]
fn operational_baseline_doc_exists() {
    assert!(
        file_exists(BASELINE_DOC),
        "docs/daemon_operational_baseline.md must exist"
    );
}

#[test]
fn governance_doc_exists() {
    assert!(
        file_exists(GOVERNANCE_DOC),
        "docs/post_baseline_change_governance.md must exist"
    );
}

#[test]
fn proposal_template_exists() {
    assert!(
        file_exists(PROPOSAL_TEMPLATE),
        "tasks/templates/phase-change-proposal-template.md must exist"
    );
}

#[test]
fn report_template_exists() {
    assert!(
        file_exists(REPORT_TEMPLATE),
        "reports/templates/phase-report-template.md must exist"
    );
}

// ── Content marker checks ────────────────────────────────────────

#[test]
fn agents_md_contains_completion_standard() {
    assert!(
        file_contains(AGENTS_MD, "Completion Standard"),
        "AGENTS.md must contain 'Completion Standard'"
    );
}

#[test]
fn baseline_doc_contains_market_state_authority() {
    assert!(
        file_contains(BASELINE_DOC, "Qot_GetMarketState = 3223"),
        "baseline doc must reference Qot_GetMarketState = 3223"
    );
}

#[test]
fn baseline_doc_contains_kline_path() {
    assert!(
        file_contains(BASELINE_DOC, "Qot_RequestHistoryKL = 3103"),
        "baseline doc must reference Qot_RequestHistoryKL = 3103"
    );
}

#[test]
fn governance_doc_contains_baseline_sensitive() {
    assert!(
        file_contains(GOVERNANCE_DOC, "baseline-sensitive"),
        "governance doc must contain 'baseline-sensitive'"
    );
}

#[test]
fn proposal_template_contains_runtime_verification_plan() {
    assert!(
        file_contains(PROPOSAL_TEMPLATE, "Runtime verification plan"),
        "proposal template must contain 'Runtime verification plan'"
    );
}

#[test]
fn report_template_contains_final_git_status() {
    assert!(
        file_contains(REPORT_TEMPLATE, "Final"),
        "report template must contain 'Final' as part of the git status section header"
    );
}

// --- Market data view doc guards ---

#[test]
fn market_data_view_baseline_doc_exists() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/market_data_view_baseline.md");
    assert!(
        path.exists(),
        "docs/market_data_view_baseline.md must exist"
    );
}

#[test]
fn market_data_view_doc_contains_qot_get_basic_qot() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/market_data_view_baseline.md");
    if path.exists() {
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            content.contains("Qot_GetBasicQot = 3004"),
            "market data view doc must reference Qot_GetBasicQot = 3004"
        );
    }
}

#[test]
fn market_data_view_doc_contains_qot_request_history_kl() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/market_data_view_baseline.md");
    if path.exists() {
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            content.contains("Qot_RequestHistoryKL = 3103"),
            "market data view doc must reference Qot_RequestHistoryKL = 3103"
        );
    }
}

#[test]
fn market_data_view_doc_contains_phase211_hidden_fallback_prohibition() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/market_data_view_baseline.md");
    let content = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(content.contains("Hidden market-data fallback prohibition"));
    assert!(content
        .contains("Historical K-line remains available only for explicit candle/history requests"));
    assert!(content.contains("Qot_GetKL = 3110"));
    assert!(content.contains("latest_quote_unavailable"));
}

#[test]
fn market_data_view_doc_contains_phase210_market_snapshot_policy() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/market_data_view_baseline.md");
    let content = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(content.contains("Qot_GetSecuritySnapshot = 3203"));
    assert!(content.contains("quote_source"));
    assert!(content.contains("quote_time"));
    assert!(content.contains("snapshot_quote_unusable"));
    assert!(content.contains("usable BasicQuote when already available/subscribed → usable Market Snapshot → explicit no-data/error diagnostic"));
}

#[test]
fn official_market_data_flow_doc_contains_layering_and_api_policy() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/official_market_data_flow.md");
    let content = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(content.contains("L1 OpenD protocol wrappers"));
    assert!(content.contains("L3 Daemon market-data service / policy"));
    assert!(content.contains("Qot_GetMarketState` | `3223"));
    assert!(content.contains("Qot_GetSecuritySnapshot` | `3203"));
    assert!(content.contains("Qot_GetBasicQot` | `3004"));
    assert!(content.contains("Qot_RequestHistoryKL` | `3103"));
    assert!(content.contains("Historical K-line policy"));
}

// --- TUI baseline doc guards ---

#[test]
fn tui_baseline_doc_contains_architecture_boundary() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("docs/tui_read_only_client_baseline.md");
    if path.exists() {
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            content.contains("moo-daemon  <-- IPC -->  moo-tui"),
            "TUI baseline doc must contain architecture boundary"
        );
    }
}

#[test]
fn tui_baseline_doc_contains_accepted_ipc() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("docs/tui_read_only_client_baseline.md");
    if path.exists() {
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            content.contains("GetStatus"),
            "TUI baseline doc must reference GetStatus"
        );
        assert!(
            content.contains("GetWatchlistGroups"),
            "TUI baseline doc must reference GetWatchlistGroups"
        );
        assert!(
            content.contains("GetWatchlistMarketDataView"),
            "TUI baseline doc must reference GetWatchlistMarketDataView"
        );
    }
}

#[test]
fn tui_baseline_doc_contains_safety_boundary() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("docs/tui_read_only_client_baseline.md");
    if path.exists() {
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            content.contains("No direct OpenD access"),
            "TUI baseline doc must contain No direct OpenD access"
        );
        assert!(
            content.contains("daemon IPC events"),
            "TUI baseline doc must document daemon IPC event live refresh"
        );
        assert!(
            content.contains("BasicQuote leases"),
            "TUI baseline doc must document daemon-owned BasicQuote leases"
        );
        assert!(
            content.contains("No trading"),
            "TUI baseline doc must contain No trading"
        );
        assert!(
            content.contains("No polling"),
            "TUI baseline doc must contain No polling"
        );
    }
}

#[test]
fn tui_baseline_doc_contains_acceptance_helpers() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("docs/tui_read_only_client_baseline.md");
    if path.exists() {
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            content.contains("phase187_tui_runtime_acceptance.sh"),
            "TUI baseline doc must reference phase187 acceptance script"
        );
        assert!(
            content.contains("phase198_tui_help_overlay_acceptance.sh"),
            "TUI baseline doc must reference phase198 acceptance script"
        );
    }
}

#[test]
fn tui_acceptance_checklist_contains_helpers() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/tui_acceptance_checklist.md");
    if path.exists() {
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            content.contains("phase187_tui_runtime_acceptance.sh"),
            "TUI acceptance checklist must reference phase187"
        );
        assert!(
            content.contains("phase191_tui_selected_symbol_detail_acceptance.sh"),
            "TUI acceptance checklist must reference phase191"
        );
        assert!(
            content.contains("phase198_tui_help_overlay_acceptance.sh"),
            "TUI acceptance checklist must reference phase198"
        );
    }
}

#[test]
fn tui_baseline_doc_contains_group_picker_reference() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("docs/tui_read_only_client_baseline.md");
    if path.exists() {
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            content.contains("GetWatchlistGroups"),
            "TUI baseline doc must reference GetWatchlistGroups"
        );
        assert!(
            content.contains("group picker"),
            "TUI baseline doc must reference group picker"
        );
        assert!(
            content.contains("superseded"),
            "TUI baseline doc must explicitly mark Phase 192 as superseded"
        );
    }
}

#[test]
fn tui_acceptance_checklist_marks_phase192_historical() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/tui_acceptance_checklist.md");
    if path.exists() {
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            !content.contains("current behavior")
                || content.contains("historical")
                || content.contains("superseded"),
            "TUI acceptance checklist must mark Phase 192 as historical/superseded"
        );
        // Verify the active scripts table still references current picker
        assert!(
            content.contains("phase196_tui_group_picker_acceptance.sh"),
            "TUI acceptance checklist must reference phase196 group picker"
        );
    }
}

#[test]
fn tui_acceptance_checklist_references_phase202() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/tui_acceptance_checklist.md");
    if path.exists() {
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            content.contains("phase202_tui_launch_options_acceptance.sh"),
            "TUI acceptance checklist must reference phase202"
        );
    }
}

#[test]
fn tui_baseline_doc_contains_launch_options() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("docs/tui_read_only_client_baseline.md");
    if path.exists() {
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            content.contains("--socket"),
            "TUI baseline doc must contain --socket"
        );
        assert!(
            content.contains("--group"),
            "TUI baseline doc must contain --group"
        );
        assert!(
            content.contains("--all"),
            "TUI baseline doc must contain --all"
        );
        assert!(
            content.contains("--help"),
            "TUI baseline doc must contain --help"
        );
        assert!(
            content.contains("Socket Precedence"),
            "TUI baseline doc must contain socket precedence"
        );
        assert!(
            content.contains("exits immediately without connecting"),
            "TUI baseline doc must state --help exits without daemon connection"
        );
    }
}

#[test]
fn tui_baseline_doc_launch_options_are_read_only() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("docs/tui_read_only_client_baseline.md");
    if path.exists() {
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            content.contains("Launch options are parsed before any daemon connection"),
            "TUI baseline doc must state launch options are local"
        );
    }
}

#[test]
fn tui_acceptance_checklist_references_phase204() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/tui_acceptance_checklist.md");
    if path.exists() {
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            content.contains("phase204_tui_symbol_filter_acceptance.sh"),
            "TUI acceptance checklist must reference phase204"
        );
    }
}

#[test]
fn tui_baseline_doc_contains_filter_controls() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("docs/tui_read_only_client_baseline.md");
    if path.exists() {
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            content.contains("/") && content.contains("filter"),
            "TUI baseline doc must contain filter key /"
        );
        assert!(
            content.contains("Clear active filter") || content.contains("c      clear filter"),
            "TUI baseline doc must contain 'c' clear filter"
        );
        assert!(
            content.contains("no IPC"),
            "TUI baseline doc must state filter does not emit IPC"
        );
        assert!(
            content.contains("does not compute market analytics"),
            "TUI baseline doc must state filter does not compute market data"
        );
    }
}

#[test]
fn help_text_contains_filter_controls() {
    let render = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tui/render.rs");
    let helpers =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/tui/render_helpers.rs");
    let content = format!(
        "{}\n{}",
        std::fs::read_to_string(&render).unwrap_or_default(),
        std::fs::read_to_string(&helpers).unwrap_or_default()
    );
    assert!(
        content.contains("/      filter symbols"),
        "Help text must contain / filter symbols"
    );
    assert!(
        content.contains("c      clear filter"),
        "Help text must contain c clear filter"
    );
}

#[test]
fn tui_acceptance_checklist_references_phase207() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/tui_acceptance_checklist.md");
    if path.exists() {
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            content.contains("phase207_tui_layout_status_bar_acceptance.sh"),
            "TUI acceptance checklist must reference phase207"
        );
    }
}

#[test]
fn tui_acceptance_checklist_marks_hidden_history_fallback_removed() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/tui_acceptance_checklist.md");
    let content = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(content.contains("phase211_official_market_data_flow_fallback_audit.sh"));
    assert!(content.contains(
        "explicit diagnostics are displayed instead of hidden `PrevDay` quote substitution"
    ));
}

#[test]
fn tui_acceptance_checklist_references_phase210() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/tui_acceptance_checklist.md");
    let content = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(content.contains("phase210_market_snapshot_latest_quote_acceptance.sh"));
    assert!(content.contains("Snapshot"));
    assert!(content.contains("quote_time"));
}

#[test]
fn tui_baseline_doc_contains_phase207_layout_policy() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("docs/tui_read_only_client_baseline.md");
    if path.exists() {
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            content.contains("Header")
                && content.contains("does **not** show socket path or command prompts"),
            "TUI baseline doc must state header is concise and has no command prompts"
        );
        assert!(
            content.contains("Bottom Status Bar")
                && content.contains("subs=0")
                && content.contains("clients=1"),
            "TUI baseline doc must document bottom status bar labels"
        );
        assert!(
            content.contains("active daemon market-data subscriptions")
                && content.contains("connected to the daemon"),
            "TUI baseline doc must explain subscriptions/subscribers terminology"
        );
        assert!(
            content.contains("not shown by default"),
            "TUI baseline doc must state expanded diagnostics are not default"
        );
        assert!(
            content.contains("Raw row errors remain visible"),
            "TUI baseline doc must state raw errors remain visible"
        );
        assert!(
            content.contains("does not add IPC"),
            "TUI baseline doc must state layout cleanup adds no IPC"
        );
    }
}

#[test]
fn tui_baseline_doc_contains_phase211_no_hidden_history_quote_policy() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("docs/tui_read_only_client_baseline.md");
    let content = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(content.contains("Hidden History Quote Fallback Prohibited"));
    assert!(content.contains("does not display `PrevDay` as a normal latest quote source"));
    assert!(
        content.contains("Qot_RequestHistoryKL = 3103` only for explicit candle/history requests")
    );
}

#[test]
fn tui_baseline_doc_contains_phase210_market_snapshot_display_policy() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("docs/tui_read_only_client_baseline.md");
    let content = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(content.contains("Official Latest Quote Display"));
    assert!(content.contains("quote_time=<update_time>"));
    assert!(content.contains("Qot_GetSecuritySnapshot = 3203"));
    assert!(content.contains("does not compute snapshot prices"));
}

#[test]
fn tui_acceptance_checklist_references_phase206() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/tui_acceptance_checklist.md");
    if path.exists() {
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            content.contains("phase206_tui_preferences_acceptance.sh"),
            "TUI acceptance checklist must reference phase206"
        );
    }
}

#[test]
fn tui_baseline_doc_contains_preferences_section() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("docs/tui_read_only_client_baseline.md");
    if path.exists() {
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            content.contains("Local UI Preferences"),
            "TUI baseline doc must contain Local UI Preferences section"
        );
        assert!(
            content.contains("show_status")
                && content.contains("last_group")
                && content.contains("filter_query"),
            "TUI baseline doc must contain persisted field names"
        );
        assert!(
            content.contains("CLI --group/--all  >  persisted last_group"),
            "TUI baseline doc must contain preferences precedence"
        );
        assert!(
            content.contains("exits before reading"),
            "TUI baseline doc must state --help does not read prefs"
        );
        assert!(
            content.contains("local UI-only"),
            "TUI baseline doc must state preferences are local UI-only"
        );
        assert!(
            content.contains("never trigger daemon mutation"),
            "TUI baseline doc must state preferences do not mutate daemon"
        );
    }
}

// ── Source file size governance ────────────────────────────────────

#[test]
fn agents_md_contains_file_size_governance_rule() {
    let content = std::fs::read_to_string(AGENTS_MD)
        .unwrap_or_else(|e| panic!("failed to read {AGENTS_MD}: {e}"));
    assert!(
        content.contains("400"),
        "{AGENTS_MD} must mention the 400-line file size target"
    );
    assert!(
        content.contains("production source"),
        "{AGENTS_MD} file size rule must reference production source files"
    );
    assert!(
        content.contains("exception"),
        "{AGENTS_MD} file size rule must mention exception handling"
    );
    assert!(
        content.contains("phase report"),
        "{AGENTS_MD} file size rule must mention phase reports"
    );
    assert!(
        content.contains("behavior")
            || content.contains("correctness")
            || content.contains("layering"),
        "{AGENTS_MD} file size rule must reference behavior or correctness or layering"
    );
}
