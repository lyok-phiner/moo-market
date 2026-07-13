use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Quit,
    Reload,
    RefreshConfiguredMembership,
    ToggleStatus,
    ToggleDetail,
    CycleTheme,
    MoveUp,
    MoveDown,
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
    ToggleHelp,
    BeginManualAdd,
    ManualAddChar(char),
    ManualAddBackspace,
    ManualAddClear,
    ManualAddSubmit,
    ManualAddCancel,
}

pub fn map_key_event(
    event: KeyEvent,
    picker_open: bool,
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
    if help_open {
        return match event.code {
            KeyCode::Esc | KeyCode::Char('h') | KeyCode::Char('?') => Some(Action::ToggleHelp),
            KeyCode::Char('q') => Some(Action::Quit),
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
    match event.code {
        KeyCode::Char('q') => Some(Action::Quit),
        KeyCode::Char('r') => Some(Action::Reload),
        KeyCode::Char('u') => Some(Action::RefreshConfiguredMembership),
        KeyCode::Char('s') => Some(Action::ToggleStatus),
        KeyCode::Char('d') => Some(Action::ToggleDetail),
        KeyCode::Char('t') => Some(Action::CycleTheme),
        KeyCode::Char('g') => Some(Action::OpenPicker),
        KeyCode::Char('w') => Some(Action::FocusWatchlistPanel),
        KeyCode::Char('m') => Some(Action::FocusRankPanel),
        KeyCode::Char('z') => Some(Action::AddSelectedSymbolToWatchlist),
        KeyCode::Char('x') => Some(Action::RemoveSelectedSymbolFromWatchlist),
        KeyCode::Char('a') => Some(Action::AddSelectedRankToWatchlist),
        KeyCode::Char('h') | KeyCode::Char('?') => Some(Action::ToggleHelp),
        KeyCode::Char('/') => Some(Action::BeginManualAdd),
        KeyCode::Tab => Some(Action::TogglePanelFocus),
        KeyCode::Up => Some(Action::MoveUp),
        KeyCode::Down => Some(Action::MoveDown),
        KeyCode::PageUp => Some(Action::MovePageUp),
        KeyCode::PageDown => Some(Action::MovePageDown),
        KeyCode::Home => Some(Action::MoveFirst),
        KeyCode::End => Some(Action::MoveLast),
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
    fn slash_and_tab_map_in_normal_mode() {
        assert_eq!(
            map_key_event(press(KeyCode::Char('/')), false, false, false),
            Some(Action::BeginManualAdd)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Tab), false, false, false),
            Some(Action::TogglePanelFocus)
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
