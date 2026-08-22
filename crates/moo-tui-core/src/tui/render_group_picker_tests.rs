use super::*;
use crate::tui::ipc::TuiIpcClient;
use crate::tui::model::{GroupPickerItem, GroupPickerState};
use ratatui::{backend::TestBackend, Terminal};

fn app_with_groups(groups: &[(&str, u32)]) -> App {
    let mut app = App::new(TuiIpcClient::new("/tmp/group-picker-test.sock"));
    let items: Vec<GroupPickerItem> = groups
        .iter()
        .map(|(name, count)| GroupPickerItem {
            label: format!("{name} ({count})"),
            group_name: name.to_string(),
        })
        .collect();
    app.group_picker = Some(GroupPickerState {
        items,
        selected_index: 0,
        open: true,
        last_error: None,
    });
    app
}

fn render_to_text(app: &App, width: u16, height: u16) -> String {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).unwrap();
    terminal
        .draw(|frame| {
            render(frame, app, frame.area());
        })
        .unwrap();
    let buf = terminal.backend().buffer().clone();
    let mut text = String::new();
    for y in 0..buf.area.height {
        for x in 0..buf.area.width {
            text.push(buf[(x, y)].symbol().chars().next().unwrap_or(' '));
        }
        text.push('\n');
    }
    text
}

#[test]
fn not_rendered_when_no_picker() {
    let app = App::new(TuiIpcClient::new("/tmp/group-picker-test.sock"));
    let text = render_to_text(&app, 50, 15);
    assert!(!text.contains("Watchlist Group"));
}

#[test]
fn not_rendered_when_picker_closed() {
    let mut app = app_with_groups(&[("Tech", 5)]);
    app.group_picker.as_mut().unwrap().open = false;
    let text = render_to_text(&app, 50, 15);
    assert!(!text.contains("Watchlist Group"));
}

#[test]
fn rendered_when_open() {
    let app = app_with_groups(&[("Tech", 5), ("Finance", 3)]);
    let text = render_to_text(&app, 50, 15);
    assert!(text.contains("Watchlist Group"), "title must appear");
    assert!(text.contains("Tech"), "first group must appear");
    assert!(text.contains("Finance"), "second group must appear");
}

#[test]
fn selected_row_has_marker_and_highlight() {
    let app = app_with_groups(&[("Tech", 5), ("Finance", 3)]);
    let text = render_to_text(&app, 50, 15);
    assert!(
        text.contains("> Tech (5)"),
        "first group must be selected with marker, got:\n{text}"
    );
}

#[test]
fn changing_selected_index_moves_marker() {
    let mut app = app_with_groups(&[("Tech", 5), ("Finance", 3)]);
    app.group_picker.as_mut().unwrap().selected_index = 1;
    let text = render_to_text(&app, 50, 15);
    assert!(
        text.contains("> Finance (3)"),
        "second group must be selected, got:\n{text}"
    );
    assert!(!text.contains("> Tech"), "first group must not have marker");
}

#[test]
fn empty_groups_shows_empty_state() {
    let mut app = App::new(TuiIpcClient::new("/tmp/group-picker-test.sock"));
    app.group_picker = Some(GroupPickerState {
        items: vec![],
        selected_index: 0,
        open: true,
        last_error: None,
    });
    let text = render_to_text(&app, 50, 15);
    assert!(
        text.contains("No groups"),
        "empty message expected, got:\n{text}"
    );
}

#[test]
fn error_message_visible() {
    let mut app = App::new(TuiIpcClient::new("/tmp/group-picker-test.sock"));
    app.group_picker = Some(GroupPickerState {
        items: vec![GroupPickerItem {
            label: "MyGroup (2)".into(),
            group_name: "MyGroup".into(),
        }],
        selected_index: 0,
        open: true,
        last_error: Some("metadata unavailable".into()),
    });
    let text = render_to_text(&app, 60, 15);
    assert!(
        text.contains("metadata unavailable"),
        "error must be visible, got:\n{text}"
    );
}

#[test]
fn long_list_keeps_selected_visible() {
    let groups: Vec<(&str, u32)> = (0..30)
        .map(|i| {
            // Leak a string to get a &'static str for the tuple
            let s: &str = Box::leak(format!("Group{i:02}").into_boxed_str());
            (s, i)
        })
        .collect();
    let mut app = app_with_groups(&groups);
    app.group_picker.as_mut().unwrap().selected_index = 29;
    let text = render_to_text(&app, 50, 15);
    assert!(
        text.contains("Group29"),
        "last group must be visible, got:\n{text}"
    );
}

#[test]
fn small_terminal_does_not_panic() {
    let app = app_with_groups(&[("Tech", 5)]);
    let _ = render_to_text(&app, 10, 5);
    let _ = render_to_text(&app, 4, 3);
    let _ = render_to_text(&app, 1, 1);
}

#[test]
fn footer_instruction_visible() {
    let app = app_with_groups(&[("Tech", 5)]);
    let text = render_to_text(&app, 60, 15);
    assert!(
        text.contains("Navigate") && text.contains("Cancel"),
        "footer instructions expected, got:\n{text}"
    );
}
