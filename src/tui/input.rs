use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Quit,
    Back,
    Reload,
    RefreshConfiguredMembership,
    ToggleStatus,
    ToggleDetail,
    MoveUp,
    MoveDown,
    MoveLeft,
    MoveRight,
    ReorderUp,
    ReorderDown,
    MovePageUp,
    MovePageDown,
    MoveFirst,
    MoveLast,
    TogglePanelFocus,
    FocusWatchlistPanel,
    FocusRankPanel,
    AddSelectedRankToWatchlist,
    AddSelectedSymbolToWatchlist,
    RemoveSelectedSymbolFromWatchlist,
    OpenPicker,
    PickerApply,
    PickerCancel,
    OpenBenchmarkPicker,
    BenchmarkPickerApply,
    BenchmarkPickerCancel,
    BenchmarkPickerSearch,
    BenchmarkPickerChar(char),
    BenchmarkPickerBackspace,
    BenchmarkPickerClear,
    ToggleHelp,
    ToggleDiagnostics,

    BeginManualAdd,
    ManualAddChar(char),
    ManualAddBackspace,
    ManualAddClear,
    Enter,
    ManualAddSubmit,
    ManualAddCancel,
}

pub fn map_key_event(
    event: KeyEvent,
    picker_open: bool,
    help_open: bool,
    manual_add_open: bool,
) -> Option<Action> {
    map_key_event_with_benchmark_picker(event, picker_open, false, help_open, manual_add_open)
}

pub fn map_key_event_with_benchmark_picker(
    event: KeyEvent,
    picker_open: bool,
    benchmark_picker_open: bool,
    help_open: bool,
    manual_add_open: bool,
) -> Option<Action> {
    if event.kind != KeyEventKind::Press {
        return None;
    }
    if manual_add_open {
        return match (event.code, event.modifiers) {
            (KeyCode::Esc, _) => Some(Action::ManualAddCancel),
            (KeyCode::Enter, _) => Some(Action::ManualAddSubmit),
            (KeyCode::Backspace, _) => Some(Action::ManualAddBackspace),
            (KeyCode::Char('u'), modifiers) if modifiers.contains(KeyModifiers::CONTROL) => {
                Some(Action::ManualAddClear)
            }
            (KeyCode::Char(ch), _) => Some(Action::ManualAddChar(ch)),
            _ => None,
        };
    }
    if event.code == KeyCode::F(12) {
        return Some(Action::ToggleDiagnostics);
    }
    if help_open {
        return match event.code {
            KeyCode::Esc | KeyCode::Char('h') | KeyCode::Char('?') => Some(Action::ToggleHelp),
            KeyCode::Char('q') => Some(Action::Quit),
            _ => None,
        };
    }
    if benchmark_picker_open {
        return match event.code {
            KeyCode::Char('/') => Some(Action::BenchmarkPickerSearch),
            KeyCode::Enter => Some(Action::BenchmarkPickerApply),
            KeyCode::Esc => Some(Action::BenchmarkPickerCancel),
            KeyCode::Backspace => Some(Action::BenchmarkPickerBackspace),
            KeyCode::Char('u') if event.modifiers.contains(KeyModifiers::CONTROL) => {
                Some(Action::BenchmarkPickerClear)
            }
            KeyCode::Up | KeyCode::Char('k') => Some(Action::MoveUp),
            KeyCode::Down | KeyCode::Char('j') => Some(Action::MoveDown),
            KeyCode::Home => Some(Action::MoveFirst),
            KeyCode::End => Some(Action::MoveLast),
            KeyCode::Char(ch) => Some(Action::BenchmarkPickerChar(ch)),
            _ => None,
        };
    }
    if picker_open {
        return match event.code {
            KeyCode::Enter => Some(Action::PickerApply),
            KeyCode::Esc => Some(Action::PickerCancel),
            KeyCode::Up => Some(Action::MoveUp),
            KeyCode::Down => Some(Action::MoveDown),
            KeyCode::Char('h') | KeyCode::Char('?') => Some(Action::ToggleHelp),
            _ => None,
        };
    }
    match (event.code, event.modifiers) {
        (KeyCode::Char('k'), modifiers) if modifiers.contains(KeyModifiers::CONTROL) => {
            Some(Action::ReorderUp)
        }
        (KeyCode::Char('j'), modifiers) if modifiers.contains(KeyModifiers::CONTROL) => {
            Some(Action::ReorderDown)
        }
        (KeyCode::Char('q'), _) => Some(Action::Quit),
        (KeyCode::Esc, _) => Some(Action::Back),
        (KeyCode::Char('r'), _) => Some(Action::Reload),
        (KeyCode::Char('u'), _) => Some(Action::RefreshConfiguredMembership),
        (KeyCode::Char('s'), _) => Some(Action::ToggleStatus),
        (KeyCode::Char('d'), _) => Some(Action::ToggleDetail),
        (KeyCode::Char('g'), _) => Some(Action::OpenPicker),
        (KeyCode::Char('b'), _) => Some(Action::OpenBenchmarkPicker),
        (KeyCode::Char('w'), _) => Some(Action::FocusWatchlistPanel),
        (KeyCode::Char('m'), _) => Some(Action::FocusRankPanel),
        (KeyCode::Char('z'), _) => Some(Action::AddSelectedSymbolToWatchlist),
        (KeyCode::Char('x'), _) => Some(Action::RemoveSelectedSymbolFromWatchlist),
        (KeyCode::Char('a'), _) => Some(Action::AddSelectedRankToWatchlist),
        (KeyCode::Char('h'), _) | (KeyCode::Char('?'), _) => Some(Action::ToggleHelp),
        (KeyCode::Char('/'), _) => Some(Action::BeginManualAdd),

        (KeyCode::Tab, _) => Some(Action::TogglePanelFocus),

        (KeyCode::Enter, _) => Some(Action::Enter),
        (KeyCode::Up, _) => Some(Action::MoveUp),
        (KeyCode::Down, _) => Some(Action::MoveDown),
        (KeyCode::Left, _) => Some(Action::MoveLeft),
        (KeyCode::Right, _) => Some(Action::MoveRight),
        (KeyCode::PageUp, _) => Some(Action::MovePageUp),
        (KeyCode::PageDown, _) => Some(Action::MovePageDown),
        (KeyCode::Home, _) => Some(Action::MoveFirst),
        (KeyCode::End, _) => Some(Action::MoveLast),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn press(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }
    #[test]
    fn ctrl_j_k_map_to_reorder_without_changing_navigation() {
        assert_eq!(
            map_key_event(
                KeyEvent::new(KeyCode::Char('k'), KeyModifiers::CONTROL),
                false,
                false,
                false
            ),
            Some(Action::ReorderUp)
        );
        assert_eq!(
            map_key_event(
                KeyEvent::new(KeyCode::Char('j'), KeyModifiers::CONTROL),
                false,
                false,
                false
            ),
            Some(Action::ReorderDown)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Up), false, false, false),
            Some(Action::MoveUp)
        );
    }

    #[test]
    fn slash_and_tab_map_in_normal_mode() {
        assert_eq!(
            map_key_event(press(KeyCode::Char('/')), false, false, false),
            Some(Action::BeginManualAdd)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Tab), false, false, false),
            Some(Action::TogglePanelFocus)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Esc), false, false, false),
            Some(Action::Back)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Left), false, false, false),
            Some(Action::MoveLeft)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Right), false, false, false),
            Some(Action::MoveRight)
        );
    }
    #[test]
    fn manual_mode_suppresses_tab_and_global_shortcuts() {
        assert_eq!(map_key_event(press(KeyCode::Tab), false, false, true), None);
        assert_eq!(
            map_key_event(press(KeyCode::Char('z')), false, false, true),
            Some(Action::ManualAddChar('z'))
        );
        assert_eq!(
            map_key_event(press(KeyCode::Enter), false, false, true),
            Some(Action::ManualAddSubmit)
        );
    }
    #[test]
    fn benchmark_shortcut_maps_in_normal_mode() {
        assert_eq!(
            map_key_event(press(KeyCode::Char('b')), false, false, false),
            Some(Action::OpenBenchmarkPicker)
        );
    }

    #[test]
    fn benchmark_picker_owns_input_precedence() {
        assert_eq!(
            map_key_event_with_benchmark_picker(
                press(KeyCode::Char('/')),
                false,
                true,
                false,
                false
            ),
            Some(Action::BenchmarkPickerSearch)
        );
        assert_eq!(
            map_key_event_with_benchmark_picker(
                press(KeyCode::Char('s')),
                false,
                true,
                false,
                false
            ),
            Some(Action::BenchmarkPickerChar('s'))
        );
        assert_eq!(
            map_key_event_with_benchmark_picker(
                press(KeyCode::Backspace),
                false,
                true,
                false,
                false
            ),
            Some(Action::BenchmarkPickerBackspace)
        );
        assert_eq!(
            map_key_event_with_benchmark_picker(press(KeyCode::Enter), false, true, false, false),
            Some(Action::BenchmarkPickerApply)
        );
        assert_eq!(
            map_key_event_with_benchmark_picker(press(KeyCode::Esc), false, true, false, false),
            Some(Action::BenchmarkPickerCancel)
        );
    }

    #[test]
    fn picker_and_help_precedence_remains() {
        assert_eq!(
            map_key_event(press(KeyCode::Enter), true, false, false),
            Some(Action::PickerApply)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Esc), false, true, false),
            Some(Action::ToggleHelp)
        );
    }
}
