use crossterm::event::{KeyCode, KeyEvent, KeyEventKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Quit,
    Reload,
    ToggleStatus,
    MoveUp,
    MoveDown,
    BeginGroupInput,
    GroupInputChar(char),
    GroupInputBackspace,
    GroupInputApply,
    GroupInputCancel,
}

pub fn map_key_event(event: KeyEvent, group_input_active: bool) -> Option<Action> {
    if event.kind != KeyEventKind::Press {
        return None;
    }

    if group_input_active {
        return match event.code {
            KeyCode::Esc => Some(Action::GroupInputCancel),
            KeyCode::Enter => Some(Action::GroupInputApply),
            KeyCode::Backspace => Some(Action::GroupInputBackspace),
            KeyCode::Char(ch) => Some(Action::GroupInputChar(ch)),
            _ => None,
        };
    }

    match event.code {
        KeyCode::Char('q') => Some(Action::Quit),
        KeyCode::Char('r') => Some(Action::Reload),
        KeyCode::Char('s') => Some(Action::ToggleStatus),
        KeyCode::Char('g') => Some(Action::BeginGroupInput),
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
    fn maps_quit_reload_toggle_navigation_and_group_entry_keys() {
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
            Some(Action::BeginGroupInput)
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
    fn group_input_mode_maps_chars_enter_backspace_and_escape() {
        assert_eq!(
            map_key_event(press(KeyCode::Char('T')), true),
            Some(Action::GroupInputChar('T'))
        );
        assert_eq!(
            map_key_event(press(KeyCode::Backspace), true),
            Some(Action::GroupInputBackspace)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Enter), true),
            Some(Action::GroupInputApply)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Esc), true),
            Some(Action::GroupInputCancel)
        );
    }

    #[test]
    fn ignores_unmapped_keys() {
        assert_eq!(map_key_event(press(KeyCode::Left), false), None);
        assert_eq!(map_key_event(press(KeyCode::Char('x')), false), None);
        assert_eq!(map_key_event(press(KeyCode::Up), true), None);
    }
}
