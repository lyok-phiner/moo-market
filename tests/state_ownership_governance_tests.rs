use std::{collections::BTreeSet, fs, path::Path, path::PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn production_rs_files(dir: &Path) -> Vec<PathBuf> {
    fn visit(dir: &Path, paths: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                visit(&path, paths);
                continue;
            }
            let name = path
                .file_name()
                .and_then(|value| value.to_str())
                .unwrap_or("");
            if path.extension().and_then(|value| value.to_str()) == Some("rs")
                && !name.ends_with("_tests.rs")
            {
                paths.push(path);
            }
        }
    }

    let mut paths = Vec::new();
    visit(dir, &mut paths);
    paths.sort();
    paths
}

fn governance() -> String {
    fs::read_to_string(root().join("docs/state_ownership_governance.md")).unwrap()
}

fn section<'a>(document: &'a str, heading: &str, next_heading: &str) -> &'a str {
    let start = document.find(heading).unwrap();
    let rest = &document[start..];
    let end = rest.find(next_heading).unwrap_or(rest.len());
    &rest[..end]
}

fn public_state_declarations() -> BTreeSet<String> {
    let mut declarations = BTreeSet::new();
    for area in ["src/daemon", "src/tui", "src/ipc"] {
        for path in production_rs_files(&root().join(area)) {
            let source = fs::read_to_string(path).unwrap();
            for line in source.lines() {
                let line = line.trim();
                for kind in ["struct", "enum", "type"] {
                    let prefix = format!("pub {kind} ");
                    let Some(rest) = line.strip_prefix(&prefix) else {
                        continue;
                    };
                    let name = rest.split(['<', '=', '{', ';']).next().unwrap().trim();
                    if name.ends_with("State")
                        || name.ends_with("Workflow")
                        || name.ends_with("Cache")
                        || name.ends_with("Snapshot")
                    {
                        declarations.insert(name.to_string());
                    }
                }
            }
        }
    }
    declarations
}

#[test]
fn every_core_business_state_has_exactly_one_declared_owner_and_writer() {
    let document = governance();
    let inventory = section(
        &document,
        "## Core state ownership inventory",
        "## Cache registry",
    );
    for state in [
        "Watchlist remote membership",
        "Quote",
        "Market Breadth",
        "Rank",
        "Industry",
        "ETF",
        "Relative Strength",
        "Subscription",
        "Connection",
        "Session",
        "Cache",
        "Selection",
        "UI State",
    ] {
        let rows: Vec<_> = inventory
            .lines()
            .filter(|line| line.starts_with(&format!("| {state} |")))
            .collect();
        assert_eq!(rows.len(), 1, "{state} must have one inventory row");
        let columns: Vec<_> = rows[0].split('|').map(str::trim).collect();
        assert!(columns.len() >= 11, "{state} inventory row is incomplete");
        assert!(!columns[3].is_empty(), "{state} has no owner");
        assert!(!columns[4].is_empty(), "{state} has no writer");
    }
}

#[test]
fn renderer_has_no_owned_state_or_business_write_path() {
    for path in production_rs_files(&root().join("src/tui")) {
        let name = path
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("");
        if !name.starts_with("render") {
            continue;
        }
        let source = fs::read_to_string(&path).unwrap();
        for forbidden in [
            "pub struct ",
            "pub enum ",
            "struct Renderer",
            "&mut App",
            "IpcRequest",
            "TuiIpcClient",
            "send_recv",
            "load_market_",
            "load_cached_",
            "ensure_symbol_feeds",
            "add_to_watchlist",
            "remove_from_watchlist",
            "SubscriptionTable",
            "FeedLeaseTable",
        ] {
            assert!(
                !source.contains(forbidden),
                "{} contains renderer-owned state or write path {forbidden}",
                path.display()
            );
        }
    }
}

#[test]
fn ipc_dtos_are_data_only_and_contain_no_business_logic() {
    let source = fs::read_to_string(root().join("src/ipc/message.rs")).unwrap();
    for forbidden in [
        "impl IpcRequest",
        "impl IpcResponse",
        "impl IpcEvent",
        "tokio::spawn",
        "std::fs",
        "TcpStream",
        "UnixStream",
        "HashMap",
        "sort_by(",
        "retain(",
        "insert(",
        "remove(",
        "sleep(",
    ] {
        assert!(!source.contains(forbidden), "IPC DTO contains {forbidden}");
    }
}

#[test]
fn every_cache_declares_owner_and_invalidation_policy() {
    let document = governance();
    let registry = section(
        &document,
        "## Cache registry",
        "## State declaration registry",
    );
    for marker in [
        "| `SnapshotCache` |",
        "| `order_books` |",
        "| `ticker_cache` |",
        "| `candles_cache` |",
        "| `KlineCache` |",
        "| `timeline_cache` |",
        "| `CustomGroupCache` |",
        "| `GroupMembershipCacheEntry` |",
        "| `IndustryDetailCache` |",
        "| `UniverseCache` |",
        "| `UsIndustryMonitor` result cache |",
        "| `RateLimitState` |",
        "| `TtlCache` |",
        "| `BenchmarkSeriesCache` |",
        "| `industry_detail_last_good` |",
        "| `EtfMarketState::quotes` |",
        "| `core_quotes` |",
        "| `PeriodRankWorkflow::previous_successful_ranks` |",
        "| `RelativeStrengthFeatureState::live_overrides` |",
    ] {
        let rows: Vec<_> = registry
            .lines()
            .filter(|line| line.starts_with(marker))
            .collect();
        assert_eq!(rows.len(), 1, "cache {marker} must have one registry row");
        let columns: Vec<_> = rows[0].split('|').map(str::trim).collect();
        assert!(columns.len() >= 11, "cache {marker} row is incomplete");
        assert!(!columns[2].is_empty(), "cache {marker} has no owner");
        assert!(!columns[8].is_empty(), "cache {marker} has no policy");
        assert!(
            !columns[9].is_empty(),
            "cache {marker} has no invalidation strategy"
        );
    }
}

#[test]
fn tui_does_not_duplicate_daemon_writable_authority() {
    for path in production_rs_files(&root().join("src/tui")) {
        let source = fs::read_to_string(&path).unwrap();
        for authority in [
            "MooClient",
            "SupervisedOpendClient",
            "OpenDConnectionState",
            "SubscriptionTable",
            "FeedLeaseTable",
            "SnapshotCache",
            "KlineCache",
            "IndustryDetailCache",
            "CustomGroupCache",
            "GroupMembershipCacheEntry",
            "opend_subscribed",
            "restored_subscriptions",
        ] {
            assert!(
                !source.contains(authority),
                "{} duplicates daemon authority {authority}",
                path.display()
            );
        }
    }
}

#[test]
fn single_source_of_truth_direction_is_documented_and_enforced() {
    let document = governance();
    assert!(document.contains(
        "OpenD -> Daemon owner -> typed IPC DTO -> TUI App presentation state -> Renderer (&App)"
    ));
    assert!(document.contains("one and only one owner/writer"));
    assert!(document.contains("TUI copy cannot perform upstream mutation directly"));
}

#[test]
fn state_lifetimes_and_invalidation_are_declared() {
    let document = governance();
    assert!(document.contains("| State | Class | Owner | Writer | Reader | Lifetime | Refresh Source | Cache Policy | Invalidation Strategy |"));
    assert!(document.contains("| Cache | Owner | Writer | Reader | Lifetime | Key / Bound | Refresh Source | Cache Policy | Invalidation Strategy |"));
    for state in public_state_declarations() {
        assert!(
            document.contains(&format!("| `{state}` |")),
            "public state declaration {state} has no lifecycle registry entry"
        );
    }
}

#[test]
fn state_updates_follow_owner_to_dto_to_app_to_renderer() {
    let document = governance();
    assert!(document.contains(
        "A user action travels in the opposite direction only as a typed command/request"
    ));
    assert!(document.contains("A renderer never sends a command"));

    for path in production_rs_files(&root().join("src/tui")) {
        let name = path
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("");
        if name.starts_with("render") {
            let source = fs::read_to_string(path).unwrap();
            assert!(!source.contains("IpcRequest"));
            assert!(!source.contains("TuiIpcClient"));
        }
    }
}

#[test]
fn presentation_derivation_cannot_write_business_state() {
    let document = governance();
    assert!(document.contains("Display-only derivation"));
    assert!(document.contains("cannot write daemon state"));
    assert!(document.contains("Mutations require an explicit typed IPC command"));
}

#[test]
fn every_new_public_state_declaration_must_be_registered() {
    let document = governance();
    let declarations = public_state_declarations();
    assert!(!declarations.is_empty());
    for declaration in declarations {
        assert!(
            document.contains(&format!("| `{declaration}` |")),
            "new state {declaration} must declare owner, writer, lifetime, and invalidation"
        );
    }
}

#[test]
fn future_phase_reports_require_state_ownership_impact() {
    let performance = fs::read_to_string(root().join("docs/performance_governance.md")).unwrap();
    assert!(performance.contains("## State Ownership Impact"));
    let document = governance();
    for question in [
        "Was business state added or changed?",
        "Who is the single owner and writer?",
        "Was a cache added or changed",
        "Is any value duplicated across daemon/TUI",
        "Did the refresh/update direction change?",
        "Did any state lifetime, generation, persistence, or disposal path change?",
    ] {
        assert!(
            document.contains(question),
            "missing report question: {question}"
        );
    }
}
