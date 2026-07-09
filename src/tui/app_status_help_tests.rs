use super::{app_test_fixtures::*, *};
use crate::tui::input::Action;

#[test]
fn toggle_status_and_quit_are_hardened() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    assert!(!app.show_status());
    assert!(!app.apply(Action::ToggleStatus));
    assert!(app.show_status());
    assert!(app.apply(Action::Quit));
}

#[test]
fn help_toggle_does_not_clear_loaded_rows() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(Ok(load_result(&["AAPL", "NVDA"], None, true)), None);
    assert!(app.current_model().is_some());
    let row_count = app.current_model().unwrap().rows.len();
    // Toggle help on
    app.apply(Action::ToggleHelp);
    assert!(app.show_help());
    // Toggle help off
    app.apply(Action::ToggleHelp);
    assert!(!app.show_help());
    // Rows should still be present
    assert!(app.current_model().is_some());
    assert_eq!(app.current_model().unwrap().rows.len(), row_count);
}

#[test]
fn help_toggle_does_not_change_group() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(
        Ok(load_result(&["AAPL"], Some("Tech"), true)),
        Some("Tech".to_string()),
    );
    assert_eq!(app.current_group(), Some("Tech"));
    app.apply(Action::ToggleHelp);
    assert!(app.show_help());
    assert_eq!(app.current_group(), Some("Tech"));
    app.apply(Action::ToggleHelp);
    assert!(!app.show_help());
    assert_eq!(app.current_group(), Some("Tech"));
}

#[test]
fn help_toggle_closes_picker() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(Ok(load_result(&["AAPL"], None, true)), None);
    // Open picker
    app.apply(Action::OpenPicker);
    assert!(app.picker_open());
    // Toggle help should close picker and open help
    app.apply(Action::ToggleHelp);
    assert!(!app.picker_open());
    assert!(app.show_help());
    // Close help
    app.apply(Action::ToggleHelp);
    assert!(!app.show_help());
}

#[test]
fn help_open_from_loaded_state() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(Ok(load_result(&["AAPL", "NVDA"], None, true)), None);
    assert!(!app.show_help());
    app.apply(Action::ToggleHelp);
    assert!(app.show_help());
    // Selection unchanged
    assert_eq!(app.selected(), 0);
    // Diagnostics visibility unchanged
    assert!(!app.show_status());
}

#[test]
fn help_opens_from_empty_state() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(Ok(load_result(&[], None, true)), None);
    assert!(!app.show_help());
    app.apply(Action::ToggleHelp);
    assert!(app.show_help());
}

#[test]
fn help_opens_from_error_state() {
    let client = TuiIpcClient::new("/tmp/test.sock");
    let mut app = App::new(client);
    app.apply_load_result(Err("offline".to_string()), None);
    match app.state() {
        ScreenState::Error { .. } => {}
        other => panic!("expected error state, got {other:?}"),
    }
    assert!(!app.show_help());
    app.apply(Action::ToggleHelp);
    assert!(app.show_help());
}
