use crossterm::event::{KeyCode, KeyEvent, KeyEventKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Quit,
    Reload,
    ToggleStatus,
    MoveUp,
    MoveDown,
}

pub fn map_key_event(event: KeyEvent) -> Option<Action> {
    if event.kind != KeyEventKind::Press {
        return None;
    }

    match event.code {
        KeyCode::Char('q') => Some(Action::Quit),
        KeyCode::Char('r') => Some(Action::Reload),
        KeyCode::Char('s') => Some(Action::ToggleStatus),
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
    fn maps_quit_reload_toggle_and_navigation_keys() {
        assert_eq!(map_key_event(press(KeyCode::Char('q'))), Some(Action::Quit));
        assert_eq!(
            map_key_event(press(KeyCode::Char('r'))),
            Some(Action::Reload)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('s'))),
            Some(Action::ToggleStatus)
        );
        assert_eq!(map_key_event(press(KeyCode::Up)), Some(Action::MoveUp));
        assert_eq!(map_key_event(press(KeyCode::Down)), Some(Action::MoveDown));
    }

    #[test]
    fn ignores_unmapped_keys() {
        assert_eq!(map_key_event(press(KeyCode::Left)), None);
        assert_eq!(map_key_event(press(KeyCode::Char('x'))), None);
    }
}
