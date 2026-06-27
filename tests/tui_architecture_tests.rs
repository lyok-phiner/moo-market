use std::{fs, path::Path};

fn repo_root() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()))
}

#[test]
fn tui_binary_exists() {
    assert!(repo_root().join("src/bin/moo-tui.rs").exists());
}

#[test]
fn tui_modules_use_no_opend_imports() {
    let root = repo_root();
    let paths = [
        root.join("src/bin/moo-tui.rs"),
        root.join("src/tui/app.rs"),
        root.join("src/tui/input.rs"),
        root.join("src/tui/ipc.rs"),
        root.join("src/tui/model.rs"),
        root.join("src/tui/render.rs"),
    ];
    let forbidden = ["crate::opend", "moo::opend", "OpendRequester", "MooClient"];

    for path in paths {
        let source = read(&path);
        for token in forbidden {
            assert!(
                !source.contains(token),
                "{} contains forbidden token {token}",
                path.display()
            );
        }
    }
}

#[test]
fn daemon_runtime_modules_do_not_import_tui() {
    let root = repo_root();
    let paths = [
        root.join("src/daemon/service.rs"),
        root.join("src/daemon/lifecycle.rs"),
        root.join("src/ipc/handlers.rs"),
        root.join("src/bin/moo-daemon.rs"),
    ];

    for path in paths {
        let source = read(&path);
        assert!(
            !source.contains("crate::tui") && !source.contains("moo::tui"),
            "{} must not import TUI modules",
            path.display()
        );
    }
}

#[test]
fn tui_modules_do_not_call_mutating_ipc_requests() {
    let root = repo_root();
    let paths = [
        root.join("src/bin/moo-tui.rs"),
        root.join("src/tui/app.rs"),
        root.join("src/tui/input.rs"),
        root.join("src/tui/ipc.rs"),
        root.join("src/tui/model.rs"),
        root.join("src/tui/render.rs"),
    ];
    let forbidden = ["RefreshWatchlist", "EnsureSymbolFeeds", "SubscribeEvents"];

    for path in paths {
        let source = read(&path);
        for token in forbidden {
            assert!(
                !source.contains(token),
                "{} must not reference mutating IPC request {token}",
                path.display()
            );
        }
    }
}

#[test]
fn tui_has_no_polling_timer_loop() {
    let path = repo_root().join("src/tui/app.rs");
    let source = read(&path);
    let forbidden = [
        "event::poll(",
        "tokio::time::interval",
        "std::thread::sleep",
        "sleep(",
    ];
    for token in forbidden {
        assert!(
            !source.contains(token),
            "{} must not contain polling/timer token {token}",
            path.display()
        );
    }
}

#[test]
fn tui_does_not_compute_local_change_or_change_rate() {
    let root = repo_root();
    let paths = [
        root.join("src/bin/moo-tui.rs"),
        root.join("src/tui/app.rs"),
        root.join("src/tui/input.rs"),
        root.join("src/tui/ipc.rs"),
        root.join("src/tui/model.rs"),
        root.join("src/tui/render.rs"),
    ];
    let forbidden = [
        "cur_price -",
        "- quote.last_close_price",
        "/ quote.last_close_price",
        "priceSpread",
    ];

    for path in paths {
        let source = read(&path);
        for token in forbidden {
            assert!(
                !source.contains(token),
                "{} must not contain local quote calculation token {token}",
                path.display()
            );
        }
    }
}

#[test]
fn tui_does_not_compute_local_indicators_or_rankings() {
    let root = repo_root();
    let paths = [
        root.join("src/bin/moo-tui.rs"),
        root.join("src/tui/app.rs"),
        root.join("src/tui/input.rs"),
        root.join("src/tui/ipc.rs"),
        root.join("src/tui/model.rs"),
        root.join("src/tui/render.rs"),
    ];
    let forbidden = [
        "moving_average",
        "top_mover",
        "top movers",
        "ranking",
        "rankings",
        "relative_strength",
        "signal_generator",
        "rsi(",
        "ema(",
        "sma(",
    ];

    for path in paths {
        let source = read(&path);
        for token in forbidden {
            assert!(
                !source.contains(token),
                "{} must not contain local indicator/ranking token {token}",
                path.display()
            );
        }
    }
}
