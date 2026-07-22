use std::{fs, path::Path, path::PathBuf};

use moo::ipc::IpcCodec;
use moo::{IpcMessage, IpcRequest, IpcResponse, JsonIpcCodec};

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

#[test]
fn tui_production_has_no_opend_transport_or_protocol_dependency() {
    for path in production_rs_files(&root().join("src/tui")) {
        let source = fs::read_to_string(&path).unwrap();
        for forbidden in [
            "crate::opend",
            "moo::opend",
            "crate::transport",
            "moo::transport",
            "crate::proto",
            "MooClient",
            "OpendTransport",
            "OpendRequester",
        ] {
            assert!(
                !source.contains(forbidden),
                "{} contains {forbidden}",
                path.display()
            );
        }
    }
}

#[test]
fn daemon_production_has_no_tui_renderer_or_terminal_dependency() {
    for path in production_rs_files(&root().join("src/daemon")) {
        if path.file_name().and_then(|value| value.to_str()) == Some("rate_limit_state.rs") {
            // Existing inline integration fixture imports benchmark config mapping
            // under cfg(test); production code remains independent of TUI/rendering.
            continue;
        }
        let source = fs::read_to_string(&path).unwrap();
        for forbidden in [
            "crate::tui",
            "moo::tui",
            "ratatui",
            "crossterm",
            "Renderer",
            "Frame<'_",
        ] {
            assert!(
                !source.contains(forbidden),
                "{} contains {forbidden}",
                path.display()
            );
        }
    }
}

#[test]
fn ipc_contract_contains_no_tui_or_ratatui_types() {
    for path in production_rs_files(&root().join("src/ipc")) {
        let source = fs::read_to_string(&path).unwrap();
        for forbidden in [
            "crate::tui",
            "moo::tui",
            "ratatui",
            "Span<'",
            "Row<'",
            "Widget",
        ] {
            assert!(
                !source.contains(forbidden),
                "{} contains {forbidden}",
                path.display()
            );
        }
    }
}

#[test]
fn renderers_cannot_access_ipc_transport_filesystem_or_daemon_internals() {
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
            "TuiIpcClient",
            "IpcRequest",
            "send_recv",
            "UnixStream",
            "TcpStream",
            "std::fs",
            "OpenOptions",
            "crate::daemon",
        ] {
            assert!(
                !source.contains(forbidden),
                "{} contains {forbidden}",
                path.display()
            );
        }
    }
}

#[test]
fn opend_client_connection_is_constructed_only_by_daemon_supervisor() {
    let mut sites = Vec::new();
    for path in production_rs_files(&root().join("src")) {
        let source = fs::read_to_string(&path).unwrap();
        if source.contains("MooClient::connect(") {
            sites.push(path.strip_prefix(root()).unwrap().to_path_buf());
        }
    }
    assert_eq!(
        sites,
        vec![PathBuf::from("src/bin/moo-daemon/supervisor.rs")]
    );
}

#[test]
fn subscription_authority_types_exist_only_in_daemon_layer() {
    let tui = production_rs_files(&root().join("src/tui"));
    for path in tui {
        let source = fs::read_to_string(&path).unwrap();
        for authority in [
            "FeedLeaseTable",
            "SubscriptionTable",
            "FeedLeaseOwner",
            "pending_unsubscribes",
            "opend_subscribed",
        ] {
            assert!(
                !source.contains(authority),
                "{} duplicates {authority}",
                path.display()
            );
        }
    }
    assert!(fs::read_to_string(root().join("src/daemon/feed_lease.rs"))
        .unwrap()
        .contains("FeedLeaseTable"));
    assert!(
        fs::read_to_string(root().join("src/daemon/subscription_table.rs"))
            .unwrap()
            .contains("SubscriptionTable")
    );
}

#[test]
fn tui_ipc_reconnect_cannot_spawn_an_opend_supervisor() {
    let runtime = fs::read_to_string(root().join("src/bin/moo-daemon/runtime.rs")).unwrap();
    assert_eq!(
        runtime
            .matches("tokio::spawn(run_opend_supervisor(")
            .count(),
        1
    );
    for path in production_rs_files(&root().join("src/tui")) {
        let source = fs::read_to_string(&path).unwrap();
        assert!(
            !source.contains("run_opend_supervisor"),
            "{} spawns daemon supervisor",
            path.display()
        );
    }
}

#[test]
fn quote_change_and_rank_business_calculations_are_not_duplicated_in_tui() {
    for path in production_rs_files(&root().join("src/tui")) {
        let source = fs::read_to_string(&path).unwrap();
        for forbidden in [
            "cur_price - quote.last_close_price",
            "change / quote.last_close_price",
            "sort_by(|a, b| b.change_rate",
            "get_us_five_minute_gainers(&self)",
        ] {
            assert!(
                !source.contains(forbidden),
                "{} duplicates business calculation",
                path.display()
            );
        }
    }
}

#[test]
fn ipc_contract_round_trips_requests_and_responses() {
    let codec = JsonIpcCodec;
    let messages = [
        IpcMessage::Request(IpcRequest::GetStatus {
            request_id: Some(17),
        }),
        IpcMessage::Response(IpcResponse::EventsSubscribed {
            request_id: Some(18),
        }),
        IpcMessage::Response(IpcResponse::ConnectionError {
            message: "temporarily unavailable".into(),
        }),
    ];
    for message in messages {
        let encoded = codec.encode(&message).unwrap();
        let decoded = codec.decode(&encoded).unwrap();
        assert_eq!(decoded, message);
    }
}

#[test]
fn tui_ipc_access_boundary_audit_documents_feature_and_runtime_ownership() {
    let audit = fs::read_to_string(root().join("docs/tui_ipc_access_boundary.md")).unwrap();
    for heading in [
        "## Feature usage inventory",
        "## What feature code knows today",
        "## Error, timeout, and reconnect ownership",
        "## Target design for a later implementation phase",
        "## Candidate decision",
        "## Required migration evidence",
        "## Compatibility and rollback",
    ] {
        assert!(
            audit.contains(heading),
            "TUI IPC access audit missing {heading}"
        );
    }
    for marker in [
        "request correlation",
        "TuiIpcClient",
        "IpcTransportError",
        "Persistent-session detail",
        "should remain unchanged",
        "does not change IPC v1 serialization",
    ] {
        assert!(
            audit.contains(marker),
            "TUI IPC access audit missing {marker}"
        );
    }
}

#[test]
fn live_ipc_session_audit_documents_lifecycle_ownership_and_deferral() {
    let audit = fs::read_to_string(root().join("docs/tui_live_ipc_session_boundary.md")).unwrap();
    for heading in [
        "## Session ownership map",
        "## Lifecycle sequence",
        "## Generation, freshness, and stale delivery",
        "## Boundary classification",
        "## Relationship to one-shot `TuiIpcConnection`",
        "## Risks and existing evidence",
        "## Future migration proposal",
        "## Rollback",
    ] {
        assert!(
            audit.contains(heading),
            "live IPC session audit missing {heading}"
        );
    }
    for marker in [
        "Do not apply the one-shot `TuiIpcConnection` abstraction",
        "250ms",
        "TuiLiveUpdates::Drop",
        "no general per-event timestamp rejection gate",
        "No extraction is authorized by this audit",
        "no second event stream exists",
    ] {
        assert!(
            audit.contains(marker),
            "live IPC session audit missing {marker}"
        );
    }
}

#[test]
fn private_tui_connection_layer_stays_transport_only_and_group_activation_keeps_policy() {
    let connection_source = fs::read_to_string(root().join("src/tui/ipc_connection.rs")).unwrap();
    let connection = connection_source
        .split("#[cfg(test)]")
        .next()
        .expect("connection production source");
    let activation = fs::read_to_string(root().join("src/tui/group_activation.rs")).unwrap();
    let membership = fs::read_to_string(root().join("src/tui/membership_refresh.rs")).unwrap();

    for required in [
        "UnixStream::connect",
        "write_framed_message_typed",
        "read_framed_message_checked",
        "IpcTransportError",
        "IpcMessage::Response",
    ] {
        assert!(
            connection.contains(required),
            "connection layer missing {required}"
        );
    }
    for forbidden in [
        "RequestIdAllocator",
        "tokio::time::timeout",
        "WatchlistView",
        "activation_view",
        "retry",
    ] {
        assert!(
            !connection.contains(forbidden),
            "connection layer owns feature policy {forbidden}"
        );
    }
    assert!(activation.contains("TuiIpcConnection::new(socket).exchange(request)"));
    assert!(activation.contains("tokio::time::timeout"));
    assert!(activation.contains("activation_view(response)"));
    assert!(!activation.contains("send_recv_typed"));
    assert!(membership.contains("TuiIpcConnection::new(socket)"));
    assert!(membership.contains("tokio::time::timeout"));
    assert!(membership.contains("validate_response(pending.request_id, group, response)"));
    assert!(!membership.contains("send_recv_typed"));
}

#[test]
fn tui_app_event_loop_audit_retains_single_writer_and_composition_loop_boundaries() {
    let audit = fs::read_to_string(root().join("docs/tui_app_event_loop_ownership.md")).unwrap();
    let app = fs::read_to_string(root().join("src/tui/app.rs")).unwrap();

    for heading in [
        "## App responsibility inventory",
        "## Event-loop boundary audit",
        "## State-field classification",
        "## Worker acceptance and generation ledger",
        "## Future refactoring decisions",
        "## Verification and rollback",
    ] {
        assert!(
            audit.contains(heading),
            "App/event-loop audit missing {heading}"
        );
    }
    for marker in [
        "**Decision: retain `App` as the sole main-thread presentation/UI writer",
        "first frame draw + metric/timing",
        "second live drain",
        "A central counter or generic outcome envelope would erase",
        "Generic event queue/bus or event framework | **Rejected**",
        "`app_event_loop.rs` extraction | **High risk / defer**",
        "Read-only App accessor grouping | **Completed; maintenance only**",
    ] {
        assert!(
            audit.contains(marker),
            "App/event-loop audit missing {marker}"
        );
    }
    for required in [
        "self.drain_startup_events();",
        "self.drain_membership_refresh();",
        "self.drain_group_activation();",
        "self.drain_live_updates();",
        "terminal.draw(|frame| render::draw(frame, self))?;",
        "self.refresh_period_rank_if_due();",
        "self.refresh_market_breadth_if_due();",
    ] {
        assert!(
            app.contains(required),
            "App loop lost required step {required}"
        );
    }
}

#[test]
fn tui_app_readonly_accessor_design_preserves_paths_and_rejects_mutation_leaks() {
    let design =
        fs::read_to_string(root().join("docs/tui_app_readonly_accessor_grouping.md")).unwrap();
    let app = fs::read_to_string(root().join("src/tui/app.rs")).unwrap();
    let accessors = fs::read_to_string(root().join("src/tui/app_accessors.rs")).unwrap();

    for heading in [
        "## Consumer inventory and current boundaries",
        "## Accessor boundary design",
        "## Migration decisions and evidence gates",
        "## Compatibility, validation, and rollback",
    ] {
        assert!(
            design.contains(heading),
            "App read-only accessor design missing {heading}"
        );
    }
    for marker in [
        "conditionally safe for a narrow set of existing pure presentation",
        "Phase-065 implements this approved declaration-location-only extraction.",
        "`Cell`-backed layout-observation writes",
        "generic snapshot, state-container, `Deref`, `AsRef`, `Cell`, or `RefCell`",
        "provided every existing `App` method path and signature is retained",
        "`app_accessors.rs` for the approved generic immutable getter subset | **Extracted privately in Phase-065**",
        "`AppView`, generic state container, or renderer snapshot aggregate",
    ] {
        assert!(
            design.contains(marker),
            "App read-only accessor design missing {marker}"
        );
    }
    assert!(app.contains("mod app_accessors;"));
    for existing_path in [
        "pub fn theme(&self)",
        "pub fn current_model(&self)",
        "pub fn show_help(&self)",
        "pub fn current_group_label(&self)",
    ] {
        assert!(
            accessors.contains(existing_path),
            "private App accessor implementation missing {existing_path}"
        );
    }
    for retained_current_owner_path in [
        "pub fn set_detail_visible_body_rows(&self, rows: usize)",
        "pub fn set_visible_group_viewport_width(&self, width: usize)",
        "pub fn socket_path(&self)",
        "pub fn live_event_diagnostics_snapshot(&self)",
    ] {
        assert!(
            app.contains(retained_current_owner_path),
            "non-read-only App method moved unexpectedly {retained_current_owner_path}"
        );
    }
    for forbidden in [
        "&mut self",
        ".set(",
        "self.client",
        "drain_",
        "AppView",
        "RefCell",
    ] {
        assert!(
            !accessors.contains(forbidden),
            "private accessor module leaked non-read-only authority {forbidden}"
        );
    }
}

#[test]
fn tui_app_accessor_consumer_validation_freezes_private_read_boundary() {
    let validation =
        fs::read_to_string(root().join("docs/tui_app_accessor_consumer_validation.md")).unwrap();
    let accessors = fs::read_to_string(root().join("src/tui/app_accessors.rs")).unwrap();

    for heading in [
        "## Consumer path validation",
        "## Responsibility review",
        "## Duplicate-path review",
        "## Roadmap decision",
        "## Verification and rollback",
    ] {
        assert!(
            validation.contains(heading),
            "App accessor consumer validation missing {heading}"
        );
    }
    for marker in [
        "No further accessor extraction or compatibility cleanup is authorized.",
        "No consumer imports `app_accessors`",
        "alternate accessor call path exists",
        "No generic accessor move.",
        "Phase-052 public-surface compatibility task",
        "accessor grouping is not a path to an event framework",
    ] {
        assert!(
            validation.contains(marker),
            "App accessor consumer validation missing {marker}"
        );
    }
    for required_method in [
        "pub fn theme(&self)",
        "pub fn current_model(&self)",
        "pub fn current_group_label(&self)",
        "pub fn visible_group_items(&self)",
    ] {
        assert!(
            accessors.contains(required_method),
            "frozen private accessor method missing {required_method}"
        );
    }
    for forbidden in [
        "&mut self",
        ".set(",
        "self.client",
        "drain_",
        "AppView",
        "Deref",
        "AsRef",
        "RefCell",
    ] {
        assert!(
            !accessors.contains(forbidden),
            "consumer-validated accessor boundary leaked {forbidden}"
        );
    }
}

#[test]
fn tui_remaining_app_boundary_risk_inventory_rejects_unsupported_extractions() {
    let inventory =
        fs::read_to_string(root().join("docs/tui_remaining_app_boundary_risk_inventory.md"))
            .unwrap();

    for heading in [
        "## Completed App-boundary improvements",
        "## Remaining coupling inventory",
        "## Ownership and acceptance boundary ledger",
        "## Evidence gates for future work",
        "## Roadmap disposition",
        "## Verification and rollback",
    ] {
        assert!(
            inventory.contains(heading),
            "remaining App-boundary inventory missing {heading}"
        );
    }
    for marker in [
        "**Decision: no further App-boundary extraction is currently justified.**",
        "generic event bus, event queue, outcome envelope, or workflow engine",
        "generic transition/navigation framework or shared lifecycle manager",
        "Distinct generation values remain intentionally non-unifiable",
        "No listed gate authorizes an extraction automatically.",
        "No justified next extraction",
        "platform for broad accessor cleanup",
    ] {
        assert!(
            inventory.contains(marker),
            "remaining App-boundary inventory missing {marker}"
        );
    }
}

#[test]
fn tui_remaining_action_routing_evidence_gate_rejects_unproven_non_modal_moves() {
    let gate =
        fs::read_to_string(root().join("docs/tui_remaining_action_routing_evidence_gate.md"))
            .unwrap();
    let actions = fs::read_to_string(root().join("src/tui/app_actions.rs")).unwrap();

    for heading in [
        "## Precedence and routing boundary",
        "## Remaining action-family matrix",
        "## Routing versus workflow findings",
        "## Executable evidence gate",
        "## Candidate disposition and rollback",
    ] {
        assert!(
            gate.contains(heading),
            "remaining action-routing evidence gate missing {heading}"
        );
    }
    for marker in [
        "**Decision: no remaining non-modal action family is authorized for extraction.**",
        "handler may mutate scroll **and returns `false`**, so normal dashboard",
        "This phase introduces no\ncommand bus, event abstraction, generic workflow engine, navigation framework",
        "Completing the list does not itself\nauthorize extraction",
        "no request/fence/lifecycle/selection/render authority leak",
        "must not call a proposed\nhelper directly",
        "Generic command bus/workflow/event engine | Rejected",
    ] {
        assert!(
            gate.contains(marker),
            "remaining action-routing evidence gate missing {marker}"
        );
    }
    for required_precedence in [
        "if self.page == TuiPage::StockDetail",
        "self.apply_detail_scroll_action(&action)",
        "super::app_modal_routing::modal_route(&action)",
        "Action::AddSelectedRankToWatchlist",
        "Action::ReorderUp",
    ] {
        assert!(
            actions.contains(required_precedence),
            "central action precedence/routing changed {required_precedence}"
        );
    }
}

#[test]
fn tui_action_routing_maintenance_baseline_prevents_precedence_and_owner_drift() {
    let baseline =
        fs::read_to_string(root().join("docs/tui_action_routing_maintenance_baseline.md")).unwrap();
    let actions = fs::read_to_string(root().join("src/tui/app_actions.rs")).unwrap();
    let input = fs::read_to_string(root().join("src/tui/input.rs")).unwrap();

    for heading in [
        "## Frozen behavior baseline",
        "## Regression coverage ledger",
        "## Ownership-drift detection",
        "## Maintenance rules and future gate",
        "## Roadmap disposition and rollback",
    ] {
        assert!(
            baseline.contains(heading),
            "action-routing maintenance baseline missing {heading}"
        );
    }
    for marker in [
        "**Decision: retain `App::apply` as the single central non-modal precedence and",
        "detail scrolling may mutate scroll and return `false`",
        "A suppressed key remains `None`",
        "No remaining action family is authorized",
        "A new `Action` changes central compatibility surface",
        "Completing evidence does not automatically authorize movement.",
        "generic outcome envelope, or shared lifecycle",
    ] {
        assert!(
            baseline.contains(marker),
            "action-routing maintenance baseline missing {marker}"
        );
    }
    for required_action_path in [
        "if self.page == TuiPage::StockDetail",
        "self.apply_detail_scroll_action(&action)",
        "super::app_modal_routing::modal_route(&action)",
        "Action::Quit => true",
        "Action::Back => false",
        "Action::AddSelectedSymbolToWatchlist",
        "Action::ReorderDown",
    ] {
        assert!(
            actions.contains(required_action_path),
            "action-routing maintenance path changed {required_action_path}"
        );
    }
    for required_input_path in [
        "if manual_add_open",
        "if help_open",
        "if picker_open",
        "event.kind != KeyEventKind::Press",
        "_ => None",
    ] {
        assert!(
            input.contains(required_input_path),
            "input/modal/no-action baseline changed {required_input_path}"
        );
    }
}

#[test]
fn tui_ui_optimization_roadmap_preserves_presentation_and_action_boundaries() {
    let roadmap = fs::read_to_string(root().join("docs/tui_ui_optimization_roadmap.md")).unwrap();
    let theme = fs::read_to_string(root().join("src/tui/theme.rs")).unwrap();
    let render = fs::read_to_string(root().join("src/tui/render.rs")).unwrap();

    for heading in [
        "## Current interface inventory",
        "## Visual-system review",
        "## Trading-workflow review",
        "## Optimization roadmap",
        "### P0 — usability and evidence prerequisites",
        "### P1 — visual improvements after P0 evidence",
        "### P2 — workflow enhancements after visual stability",
        "### Future redesign candidates — deferred",
        "## Implementation protocol and guardrails",
        "## Acceptance plan",
    ] {
        assert!(
            roadmap.contains(heading),
            "TUI UI optimization roadmap missing {heading}"
        );
    }
    for marker in [
        "**Decision: optimize the existing keyboard-first terminal product",
        "not a current visual baseline",
        "visual-system documentation mismatch",
        "tui-theme.md` / `theme.rs` palette documentation conflict",
        "No major redesign is authorized by this roadmap.",
        "configurable layouts/themes, multi-page navigator",
        "App\nremains the sole main-thread presentation/UI writer",
        "no ETF universe/feature expansion",
    ] {
        assert!(
            roadmap.contains(marker),
            "TUI UI optimization roadmap missing {marker}"
        );
    }
    for required in [
        "pub const ACTIVE_PALETTE_COUNT: usize = 1;",
        "pub fn active_theme() -> &'static TuiTheme",
        "pub fn surface_style(&self, role: SurfaceRole)",
        "pub fn text_style(&self, role: TextRole)",
    ] {
        assert!(
            theme.contains(required),
            "theme boundary changed {required}"
        );
    }
    for required in [
        "fn render_visible_group_tabs(frame: &mut Frame<'_>, app: &App, area: Rect)",
        "app.set_visible_group_viewport_width(viewport);",
        "render_layout::main_panel_rects(chunks[0])",
    ] {
        assert!(
            render.contains(required),
            "renderer boundary changed {required}"
        );
    }
}

#[test]
fn watchlist_column_priority_preserves_data_and_responsive_rs_boundaries() {
    let render = fs::read_to_string(root().join("src/tui/render.rs")).unwrap();
    let layout = fs::read_to_string(root().join("src/tui/render_layout.rs")).unwrap();
    let rs = fs::read_to_string(root().join("src/tui/render_rs_windows.rs")).unwrap();

    let header_start = render.find("let mut header_cells = vec![").unwrap();
    let header = &render[header_start..render.find("let header =").unwrap()];
    for required in [
        "Cell::from(\"Last\")",
        "Cell::from(\"Change%\")",
        "Cell::from(\"Symbol\")",
        "header_cells.extend(rs_columns.iter()",
    ] {
        assert!(
            header.contains(required),
            "Watchlist header priority missing {required}"
        );
    }
    assert!(header.find("Cell::from(\"Last\")") < header.find("Cell::from(\"Change%\")"));
    assert!(header.find("Cell::from(\"Change%\")") < header.find("Cell::from(\"Symbol\")"));
    for required in [
        "app.price_flash_direction(&row.symbol, now)",
        "format_change_percent(&row.change_rate)",
        "Cell::from(row.symbol.clone())",
        "let windows = app.relative_strength_windows(&row.security);",
        "window.value(windows)",
    ] {
        assert!(
            render.contains(required),
            "Watchlist data/render boundary changed {required}"
        );
    }
    for required in [
        "pub(super) const RS_SHOW_CURRENT_MIN_WIDTH",
        "pub(super) const RS_SHOW_ALL_MIN_WIDTH",
        "const fn required_watchlist_width",
    ] {
        assert!(
            layout.contains(required),
            "responsive layout boundary missing {required}"
        );
    }
    for required in [
        "width_degradation_hides_sixty_fifteen_thirty_five_one_then_current",
        "[Current, One, Five, Fifteen, Thirty, Sixty]",
    ] {
        assert!(
            rs.contains(required),
            "responsive RS behavior changed {required}"
        );
    }
}

#[test]
fn watchlist_density_uses_compact_market_columns_and_preserves_rs_formula() {
    let layout = fs::read_to_string(root().join("src/tui/render_layout.rs")).unwrap();
    let render = fs::read_to_string(root().join("src/tui/render.rs")).unwrap();
    let rs = fs::read_to_string(root().join("src/tui/render_rs_windows.rs")).unwrap();

    for required in [
        "pub(super) const LAST_WIDTH: usize = 9;",
        "pub(super) const CHANGE_RATE_WIDTH: usize = 9;",
        "pub(super) const SYMBOL_MIN_WIDTH: u16 = 16;",
        "const fn required_watchlist_width",
    ] {
        assert!(
            layout.contains(required),
            "watchlist density layout boundary missing {required}"
        );
    }
    for required in [
        "Constraint::Length(LAST_WIDTH as u16)",
        "Constraint::Length(CHANGE_RATE_WIDTH as u16)",
        "Constraint::Min(SYMBOL_MIN_WIDTH)",
        "app.price_flash_direction(&row.symbol, now)",
        "format_change_percent(&row.change_rate)",
    ] {
        assert!(
            render.contains(required),
            "watchlist density/render behavior missing {required}"
        );
    }
    for required in [
        "RS_SHOW_CURRENT_MIN_WIDTH",
        "RS_SHOW_CURRENT_1M_MIN_WIDTH",
        "RS_SHOW_THROUGH_5M_MIN_WIDTH",
        "RS_SHOW_THROUGH_15M_MIN_WIDTH",
        "RS_SHOW_THROUGH_30M_MIN_WIDTH",
        "RS_SHOW_ALL_MIN_WIDTH",
        "[Current, One, Five, Fifteen, Thirty, Sixty]",
    ] {
        assert!(
            rs.contains(required) || layout.contains(required),
            "watchlist RS responsive boundary missing {required}"
        );
    }
}

#[test]
fn top_rank_move_indicator_is_compact_and_preserves_rank_workflow_boundary() {
    let rank_render = fs::read_to_string(root().join("src/tui/render_rank.rs")).unwrap();
    let rank_workflow = fs::read_to_string(root().join("src/tui/period_rank.rs")).unwrap();
    let app_rank = fs::read_to_string(root().join("src/tui/app_rank.rs")).unwrap();

    for required in [
        "table_header(app.theme(), [\"\", \"5m%\", \"Symbol\", \"Last\"])",
        "fn format_movement_indicator(movement: RankMovement) -> Option<String>",
        "Some(format!(\"▲{}\", previous - current))",
        "Some(format!(\"▼{}\", current - previous))",
        "Some(\"NEW\".to_string())",
        "format_movement_indicator(movement)",
        "assert_eq!(constraints().len(), 4);",
    ] {
        assert!(
            rank_render.contains(required),
            "TopRank compact movement presentation missing {required}"
        );
    }
    assert!(!rank_render.contains("MOVE_WIDTH"));
    assert!(!rank_render.contains("\"Move\""));
    for required in [
        "RankMovement::Up",
        "RankMovement::Down",
        "RankMovement::Unchanged",
        "previous_successful_ranks",
        "self.movements = result",
    ] {
        assert!(
            rank_workflow.contains(required),
            "rank movement derivation boundary changed {required}"
        );
    }
    for required in [
        "pub fn period_rank_movement(&self, security: &Security) -> RankMovement",
        "self.period_rank.movement(security)",
        "commit_period_rank_success",
    ] {
        assert!(
            app_rank.contains(required),
            "App rank selection/workflow boundary changed {required}"
        );
    }
}

#[test]
fn post_fixture_navigation_reassessment_records_evidence_gaps_and_keeps_high_risk_owners() {
    let reassessment =
        fs::read_to_string(root().join("docs/tui_post_fixture_navigation_reassessment.md"))
            .unwrap();
    let matrix = fs::read_to_string(root().join("docs/tui_transition_fixture_matrix.md")).unwrap();
    let roadmap =
        fs::read_to_string(root().join("docs/architecture_modernization_roadmap.md")).unwrap();

    for heading in [
        "## Evidence coverage assessment",
        "## Candidate decisions",
        "## Corrected compatibility reading",
        "## Roadmap reassessment",
        "## Preservation and rollback",
    ] {
        assert!(
            reassessment.contains(heading),
            "post-fixture navigation reassessment missing {heading}"
        );
    }
    for marker in [
        "**Decision: no deferred navigation extraction is authorized.**",
        "Keep feature-local and central page gate",
        "**Rejected**",
        "**High risk / remain deferred**",
        "current detail-scroll behavior",
        "no independent high-risk navigation extraction owner is proven",
    ] {
        assert!(
            reassessment.contains(marker),
            "post-fixture navigation reassessment missing {marker}"
        );
    }
    assert!(matrix.contains("current handler mutates detail scroll but returns false"));
    assert!(roadmap.contains("### Phase-062 — post-fixture navigation reassessment"));
}

#[test]
fn tui_transition_fixture_preparation_covers_lifecycle_sensitive_navigation_without_runtime_seams()
{
    let matrix = fs::read_to_string(root().join("docs/tui_transition_fixture_matrix.md")).unwrap();
    for heading in [
        "## Existing executable evidence map",
        "## Stock Detail scripted transition fixtures",
        "## Group activation scripted transition fixtures",
        "## Cross-panel compatibility matrix",
        "## Reconciliation predicate review",
        "## Future extraction gates",
        "## Rollback",
    ] {
        assert!(
            matrix.contains(heading),
            "transition fixture matrix missing {heading}"
        );
    }
    for marker in [
        "SD-WATCHLIST-IDENTITY",
        "SD-CONNECTION-MISMATCH",
        "GA-DUPLICATE-COALESCE",
        "GA-STALE-ERROR",
        "GA-LIVE-ORDER",
        "NAV-DETAIL-SCROLL",
        "NAV-GROUP-ENTER",
        "NAV-DETAIL-EXIT",
        "request_id == pending.generation",
        "`Security`-first index fallback",
        "It is **not extracted**",
        "Phase-061 adds only",
        "private `#[cfg(test)]` worker-channel injection/drain helpers",
        "Phase-061 executable baseline outcome",
    ] {
        assert!(
            matrix.contains(marker),
            "transition fixture matrix missing {marker}"
        );
    }
}

#[test]
fn high_risk_navigation_deferral_review_preserves_lifecycle_coupling_and_evidence_gates() {
    let review =
        fs::read_to_string(root().join("docs/tui_high_risk_navigation_deferral.md")).unwrap();
    for heading in [
        "## Transition dependency mapping",
        "## Candidate assessment",
        "## Narrow future evidence candidates",
        "## Architecture preservation requirements",
        "## Rollback",
    ] {
        assert!(
            review.contains(heading),
            "high-risk navigation review missing {heading}"
        );
    }
    for marker in [
        "**Decision: no additional implementation extraction is safe now.**",
        "Stock Detail scripted transition fixtures",
        "Group activation scripted transition fixtures",
        "Cross-panel transition table executable fixture",
        "App::apply` page/detail/modal precedence",
        "full `Security` identity before index fallback",
        "High risk / defer",
    ] {
        assert!(
            review.contains(marker),
            "high-risk navigation review missing {marker}"
        );
    }
}

#[test]
fn tui_navigation_focus_audit_preserves_app_authority_and_explicit_deferrals() {
    let audit = fs::read_to_string(root().join("docs/tui_navigation_focus_ownership.md")).unwrap();
    let actions = fs::read_to_string(root().join("src/tui/app_actions.rs")).unwrap();
    let detail = fs::read_to_string(root().join("src/tui/app_stock_detail.rs")).unwrap();

    for heading in [
        "## Navigation ownership inventory",
        "## Focus and UI-state ownership",
        "## Compatibility matrix",
        "## Safe-boundary assessment",
        "## Verification and rollback",
    ] {
        assert!(
            audit.contains(heading),
            "navigation/focus audit missing {heading}"
        );
    }
    for marker in [
        "App remains the sole main-thread writer",
        "Stock Detail Quit/Back interception",
        "focused detail-scroll interception",
        "generic navigation helper or transition engine is **not** currently safe",
        "High risk / defer",
        "canonical `Security`",
    ] {
        assert!(
            audit.contains(marker),
            "navigation/focus audit missing {marker}"
        );
    }
    for route in [
        "if self.page == TuiPage::StockDetail",
        "self.restore_stock_detail_origin();",
        "self.apply_detail_scroll_action(&action)",
        "self.toggle_panel_focus()",
        "self.activate_visible_group()",
    ] {
        assert!(
            actions.contains(route),
            "dispatcher lost navigation route {route}"
        );
    }
    for invariant in [
        "state.request_generation == generation",
        "state.active_connection_generation",
        "StockDetailOrigin::Watchlist",
        "StockDetailOrigin::PeriodRank",
        "StockDetailOrigin::EtfBenchmark",
    ] {
        assert!(
            detail.contains(invariant),
            "stock detail lost invariant {invariant}"
        );
    }
}

#[test]
fn tui_action_routing_audit_preserves_dispatcher_and_feature_authority() {
    let audit = fs::read_to_string(root().join("docs/tui_action_routing_ownership.md")).unwrap();
    let input = fs::read_to_string(root().join("src/tui/input.rs")).unwrap();
    let actions = fs::read_to_string(root().join("src/tui/app_actions.rs")).unwrap();

    for heading in [
        "## Action routing inventory",
        "## Routing versus feature logic",
        "## Authority and asynchronous invariants",
        "## Future migration classification",
        "## Verification and rollback",
    ] {
        assert!(
            audit.contains(heading),
            "action routing audit missing {heading}"
        );
    }
    for marker in [
        "one exhaustive `Action` dispatcher",
        "App remains the sole main-thread writer",
        "generation allocation, request IDs, timeout wording",
        "High risk / defer",
        "modal precedence",
    ] {
        assert!(
            audit.contains(marker),
            "action routing audit missing {marker}"
        );
    }
    assert!(input.contains("pub fn map_key_event"));
    assert!(actions.contains("pub fn apply(&mut self, action: Action) -> bool"));
    for route in [
        "self.apply_detail_scroll_action(&action)",
        "self.activate_visible_group()",
        "self.watchlist_mutation(",
        "self.add_selected_rank_to_watchlist()",
    ] {
        assert!(actions.contains(route), "dispatcher lost route {route}");
    }
}

#[test]
fn modal_routing_helper_is_private_action_only_and_preserves_app_precedence() {
    let app = fs::read_to_string(root().join("src/tui/app.rs")).unwrap();
    let actions = fs::read_to_string(root().join("src/tui/app_actions.rs")).unwrap();
    let modal = fs::read_to_string(root().join("src/tui/app_modal_routing.rs")).unwrap();
    let audit = fs::read_to_string(root().join("docs/tui_action_routing_ownership.md")).unwrap();

    assert!(app.contains("mod app_modal_routing;"));
    assert!(actions.contains("self.apply_detail_scroll_action(&action)"));
    assert!(actions.contains("super::app_modal_routing::modal_route(&action)"));
    assert!(actions.contains("self.commit_modal_route(route)"));
    for required in [
        "pub(super) enum ModalRoute",
        "pub(super) fn modal_route(action: &Action)",
        "pub(super) fn commit_modal_route(&mut self, route: ModalRoute)",
        "self.close_picker();",
        "self.manual_add_submit()",
    ] {
        assert!(modal.contains(required), "modal helper missing {required}");
    }
    for forbidden in [
        "KeyEvent",
        "map_key_event",
        "IpcRequest",
        "TuiIpcClient",
        "crate::daemon",
        "crate::opend",
        "thread::spawn",
        "tokio::spawn",
        "RequestIdAllocator",
    ] {
        assert!(
            !modal.contains(forbidden),
            "modal helper contains forbidden ownership token {forbidden}"
        );
    }
    for marker in [
        "### Phase-057 controlled modal extraction",
        "`modal_route(&Action)` is pure",
        "App::apply` still performs stock-detail and detail-scroll precedence",
    ] {
        assert!(
            audit.contains(marker),
            "modal routing audit missing {marker}"
        );
    }
}

#[test]
fn renderer_layout_extraction_stays_private_pure_and_documented() {
    let render = fs::read_to_string(root().join("src/tui/render.rs")).unwrap();
    let layout = fs::read_to_string(root().join("src/tui/render_layout.rs")).unwrap();
    let record =
        fs::read_to_string(root().join("docs/tui_renderer_layout_composition.md")).unwrap();

    for required in [
        "mod render_layout;",
        "render_layout::main_panel_rects",
        "render_layout::left_panel_rects",
    ] {
        assert!(render.contains(required), "renderer missing {required}");
    }
    for required in ["fn main_panel_rects", "fn left_panel_rects", "mod tests"] {
        assert!(
            layout.contains(required),
            "layout module missing {required}"
        );
    }
    for forbidden in [
        "App",
        "Frame",
        "IpcRequest",
        "TuiIpcClient",
        "crate::daemon",
        "crate::opend",
        "UnixStream",
        "std::fs",
        "&mut",
    ] {
        assert!(
            !layout.contains(forbidden),
            "layout module contains forbidden ownership token {forbidden}"
        );
    }
    for marker in [
        "## Responsibility inventory",
        "deterministic responsive dashboard layout policy",
        "App remains the main-thread writer",
        "## Evidence and rollback",
    ] {
        assert!(
            record.contains(marker),
            "renderer layout record missing {marker}"
        );
    }
}

#[test]
fn tui_page_family_model_extraction_preserves_facade_and_tui_only_ownership() {
    let model = fs::read_to_string(root().join("src/tui/model.rs")).unwrap();
    let watchlist = fs::read_to_string(root().join("src/tui/model_watchlist.rs")).unwrap();
    let picker = fs::read_to_string(root().join("src/tui/model_picker.rs")).unwrap();
    let shared = fs::read_to_string(root().join("src/tui/model_types.rs")).unwrap();
    let record =
        fs::read_to_string(root().join("docs/tui_page_family_model_extraction.md")).unwrap();

    for required in [
        "mod model_watchlist;",
        "mod model_picker;",
        "pub use model_watchlist",
        "pub use model_picker",
    ] {
        assert!(model.contains(required), "model facade missing {required}");
    }
    for required in [
        "pub struct LoadedViewModel",
        "pub struct WatchlistTableRow",
        "pub struct SelectedSymbolDetail",
    ] {
        assert!(
            watchlist.contains(required),
            "watchlist family missing {required}"
        );
        assert!(
            !shared.contains(required),
            "shared model types retains {required}"
        );
    }
    for required in [
        "pub struct GroupPickerItem",
        "pub struct GroupPickerState",
        "pub fn build_group_picker",
    ] {
        assert!(
            picker.contains(required),
            "picker family missing {required}"
        );
        assert!(
            !shared.contains(required),
            "shared model types retains {required}"
        );
    }
    for source in [&watchlist, &picker] {
        for forbidden in ["IpcRequest", "serde::", "crate::daemon", "crate::opend"] {
            assert!(
                !source.contains(forbidden),
                "page model contains {forbidden}"
            );
        }
    }
    for marker in [
        "## Consumer evidence and disposition",
        "stable `tui::model` re-exports retained",
        "App remains the main-thread writer",
        "## Verification and rollback",
    ] {
        assert!(
            record.contains(marker),
            "page-family record missing {marker}"
        );
    }
}

#[test]
fn tui_module_ownership_audit_documents_state_render_and_safe_extraction_boundaries() {
    let audit = fs::read_to_string(root().join("docs/tui_module_ownership.md")).unwrap();
    for heading in [
        "## Responsibility and ownership map",
        "## Mutable-state ownership review",
        "## Oversized-module analysis",
        "## Rendering boundary audit",
        "## Safe future refactoring sequence",
        "## Migration and rollback contract",
    ] {
        assert!(
            audit.contains(heading),
            "TUI module ownership audit missing {heading}"
        );
    }
    for marker in [
        "App` is the main-thread presentation-state coordinator",
        "Background workers",
        "Do not reuse one-shot `TuiIpcConnection`",
        "Render modules consume `&App`",
        "No extraction is authorized by this audit",
        "stale-result",
    ] {
        assert!(
            audit.contains(marker),
            "TUI module ownership audit missing {marker}"
        );
    }
}

#[test]
fn daemon_and_tui_composition_roots_remain_separate() {
    let daemon = fs::read_to_string(root().join("src/bin/moo-daemon.rs")).unwrap();
    let tui = fs::read_to_string(root().join("src/bin/moo-tui.rs")).unwrap();
    assert!(daemon.contains("DaemonStartup::resolve"));
    assert!(!daemon.contains("ratatui"));
    assert!(tui.contains("TuiIpcClient"));
    assert!(!tui.contains("MooClient"));
}
