use crossterm::event::{KeyCode, KeyEvent, KeyEventKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Quit,
    Reload,
    ToggleStatus,
    MoveUp,
    MoveDown,
    OpenPicker,
    PickerApply,
    PickerCancel,
    ToggleHelp,
}

pub fn map_key_event(event: KeyEvent, picker_open: bool, help_open: bool) -> Option<Action> {
    if event.kind != KeyEventKind::Press {
        return None;
    }

    if help_open {
        // When help is open: h/?/Esc close help, q still quits
        return match event.code {
            KeyCode::Esc => Some(Action::ToggleHelp),
            KeyCode::Char('h') => Some(Action::ToggleHelp),
            KeyCode::Char('?') => Some(Action::ToggleHelp),
            KeyCode::Char('q') => Some(Action::Quit),
            _ => None,
        };
    }

    if picker_open {
        // When picker is open: Enter applies, Esc cancels, arrows navigate
        // h/? also opens help (closing picker)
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
        KeyCode::Char('s') => Some(Action::ToggleStatus),
        KeyCode::Char('g') => Some(Action::OpenPicker),
        KeyCode::Char('h') | KeyCode::Char('?') => Some(Action::ToggleHelp),
        KeyCode::Up => Some(Action::MoveUp),
        KeyCode::Down => Some(Action::MoveDown),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    fn press(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn maps_quit_reload_toggle_navigation_and_picker_open() {
        assert_eq!(
            map_key_event(press(KeyCode::Char('q')), false, false),
            Some(Action::Quit)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('r')), false, false),
            Some(Action::Reload)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('s')), false, false),
            Some(Action::ToggleStatus)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('g')), false, false),
            Some(Action::OpenPicker)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('h')), false, false),
            Some(Action::ToggleHelp)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('?')), false, false),
            Some(Action::ToggleHelp)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Up), false, false),
            Some(Action::MoveUp)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Down), false, false),
            Some(Action::MoveDown)
        );
    }

    #[test]
    fn picker_open_mode_maps_enter_escape_and_arrows() {
        assert_eq!(
            map_key_event(press(KeyCode::Enter), true, false),
            Some(Action::PickerApply)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Esc), true, false),
            Some(Action::PickerCancel)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Up), true, false),
            Some(Action::MoveUp)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Down), true, false),
            Some(Action::MoveDown)
        );
        // h/? from picker mode opens help
        assert_eq!(
            map_key_event(press(KeyCode::Char('h')), true, false),
            Some(Action::ToggleHelp)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('?')), true, false),
            Some(Action::ToggleHelp)
        );
    }

    #[test]
    fn help_open_mode_maps_close_keys_only() {
        // Esc closes help
        assert_eq!(
            map_key_event(press(KeyCode::Esc), false, true),
            Some(Action::ToggleHelp)
        );
        // h/? close help
        assert_eq!(
            map_key_event(press(KeyCode::Char('h')), false, true),
            Some(Action::ToggleHelp)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('?')), false, true),
            Some(Action::ToggleHelp)
        );
        // q still quits
        assert_eq!(
            map_key_event(press(KeyCode::Char('q')), false, true),
            Some(Action::Quit)
        );
        // Other keys are ignored when help is open
        assert_eq!(map_key_event(press(KeyCode::Char('r')), false, true), None);
        assert_eq!(map_key_event(press(KeyCode::Char('s')), false, true), None);
        assert_eq!(map_key_event(press(KeyCode::Char('g')), false, true), None);
        assert_eq!(map_key_event(press(KeyCode::Enter), false, true), None);
        assert_eq!(map_key_event(press(KeyCode::Up), false, true), None);
    }

    #[test]
    fn ignores_unmapped_keys() {
        assert_eq!(map_key_event(press(KeyCode::Left), false, false), None);
        assert_eq!(map_key_event(press(KeyCode::Char('x')), false, false), None);
        assert_eq!(map_key_event(press(KeyCode::Char('a')), true, false), None);
        assert_eq!(map_key_event(press(KeyCode::Left), false, true), None);
    }
}
