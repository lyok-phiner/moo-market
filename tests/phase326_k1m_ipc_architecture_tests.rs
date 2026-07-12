use std::{fs, path::PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn ipc_kline_path_does_not_import_tui_relative_strength_or_quantize() {
    let files = [
        "src/ipc/message.rs",
        "src/ipc/handlers.rs",
        "src/daemon/service_relative_strength_kline.rs",
    ];
    for file in files {
        let source = fs::read_to_string(root().join(file)).unwrap();
        assert!(!source.contains("tui::relative_strength"), "{file}");
        assert!(!source.contains("quantize"), "{file}");
        assert!(!source.contains("HeatLevel"), "{file}");
    }
}

#[test]
fn ipc_uses_phase325_service_initializer_without_request_history() {
    let source =
        fs::read_to_string(root().join("src/daemon/service_relative_strength_kline.rs")).unwrap();
    assert!(source.contains("ensure_relative_strength_k1m"));
    assert!(source.contains("ensure_relative_strength_k1m_for_subscriber"));
    assert!(!source.contains("request_history_kline"));
}

#[test]
fn tui_kline_consumption_stays_outside_renderers() {
    for path in [
        "src/tui/render.rs",
        "src/tui/render_helpers.rs",
        "src/tui/render_core_symbols.rs",
        "src/tui/render_rank.rs",
    ] {
        let source = fs::read_to_string(root().join(path)).unwrap();
        assert!(!source.contains("EnsureRelativeStrengthK1m"));
        assert!(!source.contains("KlineUpdated"));
        assert!(!source.contains("KlineCandleView"));
    }
}
