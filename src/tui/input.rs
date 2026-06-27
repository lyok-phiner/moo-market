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
}

pub fn map_key_event(event: KeyEvent, picker_open: bool) -> Option<Action> {
    if event.kind != KeyEventKind::Press {
        return None;
    }

    if picker_open {
        // When picker is open: Enter applies, Esc cancels, arrows navigate
        return match event.code {
            KeyCode::Enter => Some(Action::PickerApply),
            KeyCode::Esc => Some(Action::PickerCancel),
            KeyCode::Up => Some(Action::MoveUp),
            KeyCode::Down => Some(Action::MoveDown),
            _ => None,
        };
    }

    match event.code {
        KeyCode::Char('q') => Some(Action::Quit),
        KeyCode::Char('r') => Some(Action::Reload),
        KeyCode::Char('s') => Some(Action::ToggleStatus),
        KeyCode::Char('g') => Some(Action::OpenPicker),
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
            map_key_event(press(KeyCode::Char('q')), false),
            Some(Action::Quit)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('r')), false),
            Some(Action::Reload)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('s')), false),
            Some(Action::ToggleStatus)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('g')), false),
            Some(Action::OpenPicker)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Up), false),
            Some(Action::MoveUp)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Down), false),
            Some(Action::MoveDown)
        );
    }

    #[test]
    fn picker_open_mode_maps_enter_escape_and_arrows() {
        assert_eq!(
            map_key_event(press(KeyCode::Enter), true),
            Some(Action::PickerApply)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Esc), true),
            Some(Action::PickerCancel)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Up), true),
            Some(Action::MoveUp)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Down), true),
            Some(Action::MoveDown)
        );
    }

    #[test]
    fn ignores_unmapped_keys() {
        assert_eq!(map_key_event(press(KeyCode::Left), false), None);
        assert_eq!(map_key_event(press(KeyCode::Char('x')), false), None);
        assert_eq!(map_key_event(press(KeyCode::Char('a')), true), None);
    }
}
