use super::{app_test_fixtures::*, *};

#[test]
fn current_group_label_defaults_to_empty_state() {
    let app = App::new(TuiIpcClient::new("/tmp/test.sock"));
    assert_eq!(app.current_group_label(), "No custom groups");
    assert_eq!(app.current_group(), None);
}

#[test]
fn app_state_initial_load_success() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(Ok(load_result(&["AAPL", "NVDA"], None, true)), None);
    match app.state() {
        ScreenState::Loaded { model, last_error } => {
            assert_eq!(model.rows.len(), 2);
            assert!(last_error.is_none());
        }
        other => panic!("expected loaded state, got {other:?}"),
    }
}

#[test]
fn app_state_initial_load_failure() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(Err("offline".to_string()), None);
    match app.state() {
        ScreenState::Error { message } => assert_eq!(message, "offline"),
        other => panic!("expected error state, got {other:?}"),
    }
}

#[test]
fn named_group_load_commits_current_group_on_success() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(
        Ok(load_result(&["AAPL"], Some("Tech"), true)),
        Some("Tech".to_string()),
    );
    assert_eq!(app.current_group(), Some("Tech"));
    assert_eq!(app.current_group_label(), "Tech");
}

#[test]
fn reload_failure_preserves_previous_rows_and_current_group() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(
        Ok(load_result(&["AAPL", "NVDA"], Some("Tech"), true)),
        Some("Tech".to_string()),
    );
    app.apply_load_result(Err("reload failed".to_string()), Some("Growth".to_string()));
    match app.state() {
        ScreenState::Loaded { model, last_error } => {
            assert_eq!(model.rows.len(), 2);
            assert_eq!(last_error.as_deref(), Some("reload failed"));
        }
        other => panic!("expected loaded state with preserved rows, got {other:?}"),
    }
    assert_eq!(app.current_group(), Some("Tech"));
    assert_eq!(app.current_group_label(), "Tech");
}

#[test]
fn group_not_found_success_empty_renders_cleanly() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(
        Ok(load_result(&[], Some("MissingGroup"), false)),
        Some("MissingGroup".to_string()),
    );
    match app.state() {
        ScreenState::Loaded { model, .. } => {
            assert!(model.rows.is_empty());
            assert_eq!(
                model.empty_message.as_deref(),
                Some("Watchlist group not found: MissingGroup")
            );
        }
        other => panic!("expected loaded empty missing-group state, got {other:?}"),
    }
    assert_eq!(app.current_group(), Some("MissingGroup"));
}

#[test]
fn empty_group_success_empty_renders_cleanly() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(
        Ok(load_result(&[], Some("EmptyGroup"), true)),
        Some("EmptyGroup".to_string()),
    );
    match app.state() {
        ScreenState::Loaded { model, .. } => {
            assert!(model.rows.is_empty());
            assert_eq!(
                model.empty_message.as_deref(),
                Some("No watchlist symbols available")
            );
        }
        other => panic!("expected loaded empty group state, got {other:?}"),
    }
    assert_eq!(app.current_group(), Some("EmptyGroup"));
    assert!(app.current_detail().is_none());
}

#[test]
fn empty_watchlist_state_is_loaded_not_error() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(Ok(load_result(&[], None, true)), None);
    match app.state() {
        ScreenState::Loaded { model, .. } => {
            assert!(model.rows.is_empty());
            assert!(app.current_detail().is_none());
            assert_eq!(
                model.empty_message.as_deref(),
                Some("No watchlist symbols available")
            );
        }
        other => panic!("expected loaded empty state, got {other:?}"),
    }
}

#[test]
fn apply_named_group_after_all() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    // Start with All
    app.apply_load_result(Ok(load_result(&["AAPL", "NVDA"], None, true)), None);
    assert_eq!(app.current_group(), None);
    assert_eq!(app.current_group_label(), "No custom groups");
    // Apply named group
    app.apply_load_result(
        Ok(load_result(&["AAPL"], Some("Tech"), true)),
        Some("Tech".to_string()),
    );
    assert_eq!(app.current_group(), Some("Tech"));
    assert_eq!(app.current_group_label(), "Tech");
}
