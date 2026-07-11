use std::{fs, path::PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path)).unwrap()
}

#[test]
fn binary_is_composition_root_only() {
    let binary = read("src/bin/moo-daemon.rs");
    assert!(binary.lines().count() <= 40);
    assert!(binary.contains("DaemonStartup::resolve()?"));
    for forbidden in [
        "DaemonService::",
        "MooClient::connect",
        "tokio::spawn",
        "IpcServer::new",
    ] {
        assert!(!binary.contains(forbidden), "binary contains {forbidden}");
    }
}

#[test]
fn config_parsing_stays_in_config_module() {
    let production = [
        "src/bin/moo-daemon.rs",
        "src/bin/moo-daemon/runtime.rs",
        "src/daemon/lifecycle_config.rs",
    ];
    for path in production {
        let source = read(path);
        assert!(
            !source.contains("toml::from_str"),
            "TOML parsing leaked into {path}"
        );
    }
    assert_eq!(
        read("src/config/app_config.rs")
            .matches("toml::from_str")
            .count(),
        1
    );
}

#[test]
fn tui_does_not_depend_on_opend_protocol_modules() {
    for entry in fs::read_dir(root().join("src/tui")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|value| value.to_str()) == Some("rs") {
            let source = fs::read_to_string(&path).unwrap();
            assert!(
                !source.contains("crate::opend"),
                "{} depends on opend",
                path.display()
            );
            assert!(
                !source.contains("crate::proto"),
                "{} depends on proto",
                path.display()
            );
        }
    }
}

#[test]
fn renderers_do_not_perform_ipc_or_state_mutation() {
    for entry in fs::read_dir(root().join("src/tui")).unwrap() {
        let path = entry.unwrap().path();
        let name = path
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or_default();
        if name.starts_with("render") && name.ends_with(".rs") && !name.contains("tests") {
            let source = fs::read_to_string(&path).unwrap();
            assert!(!source.contains("IpcRequest"), "{name} performs IPC");
            assert!(!source.contains("&mut App"), "{name} mutates App");
        }
    }
}

#[test]
fn core_symbols_have_single_configuration_authority() {
    let config = read("src/config/app_config.rs");
    let daemon_mod = read("src/daemon/mod.rs");
    let lifecycle = read("src/daemon/lifecycle_config.rs");
    assert_eq!(config.matches("pub const DEFAULT_CORE_SYMBOLS").count(), 1);
    assert!(!daemon_mod.contains("core_symbols"));
    assert!(!lifecycle.contains("MOO_CORE_SYMBOLS"));
}

#[test]
fn quote_cache_reads_do_not_acquire_feed_leases() {
    let cache = read("src/daemon/service_snapshot.rs");
    assert!(!cache.contains("FeedLeaseOwner"));
    assert!(!cache.contains("ensure_symbol_feeds"));
    assert!(!cache.contains("subscribe_basic_quote"));
}
