use crossterm::event::{KeyCode, KeyEvent, KeyEventKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Quit,
    Reload,
    RefreshConfiguredMembership,
    ToggleStatus,
    CycleTheme,
    MoveUp,
    MoveDown,
    MovePageUp,
    MovePageDown,
    MoveFirst,
    MoveLast,
    ToggleWatchlistFocus,
    FocusWatchlistPanel,
    FocusRankPanel,
    AddSelectedRankToWatchlist,
    AddSelectedSymbolToWatchlist,
    RemoveSelectedSymbolFromWatchlist,
    OpenPicker,
    PickerApply,
    PickerCancel,
    ToggleHelp,
    BeginFilter,
    FilterChar(char),
    FilterBackspace,
    FilterApply,
    FilterCancel,
    ClearFilter,
    RefreshDetailFeeds,
}

pub fn map_key_event(
    event: KeyEvent,
    picker_open: bool,
    help_open: bool,
    filter_input_open: bool,
) -> Option<Action> {
    if event.kind != KeyEventKind::Press {
        return None;
    }

    // Precedence 1: help mode
    if help_open {
        return match event.code {
            KeyCode::Esc => Some(Action::ToggleHelp),
            KeyCode::Char('h') => Some(Action::ToggleHelp),
            KeyCode::Char('?') => Some(Action::ToggleHelp),
            KeyCode::Char('q') => Some(Action::Quit),
            _ => None,
        };
    }

    // Precedence 2: group picker mode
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

    // Precedence 3: filter input mode
    if filter_input_open {
        return match event.code {
            KeyCode::Esc => Some(Action::FilterCancel),
            KeyCode::Enter => Some(Action::FilterApply),
            KeyCode::Backspace => Some(Action::FilterBackspace),
            KeyCode::Char(ch) => Some(Action::FilterChar(ch)),
            _ => None,
        };
    }

    // Precedence 4: normal mode
    match event.code {
        KeyCode::Char('q') => Some(Action::Quit),
        KeyCode::Char('r') => Some(Action::Reload),
        KeyCode::Char('u') => Some(Action::RefreshConfiguredMembership),
        KeyCode::Char('s') => Some(Action::ToggleStatus),
        KeyCode::Char('t') => Some(Action::CycleTheme),
        KeyCode::Char('g') => Some(Action::OpenPicker),
        KeyCode::Char('w') => Some(Action::FocusWatchlistPanel),
        KeyCode::Char('m') => Some(Action::FocusRankPanel),
        KeyCode::Char('z') => Some(Action::AddSelectedSymbolToWatchlist),
        KeyCode::Char('x') => Some(Action::RemoveSelectedSymbolFromWatchlist),
        KeyCode::Char('a') => Some(Action::AddSelectedRankToWatchlist),
        KeyCode::Char('h') | KeyCode::Char('?') => Some(Action::ToggleHelp),
        KeyCode::Char('/') => Some(Action::BeginFilter),
        KeyCode::Char('c') => Some(Action::ClearFilter),
        KeyCode::Char('d') => Some(Action::RefreshDetailFeeds),
        KeyCode::Tab => Some(Action::ToggleWatchlistFocus),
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
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    fn press(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn maps_quit_reload_toggle_navigation_and_picker_open() {
        assert_eq!(
            map_key_event(press(KeyCode::Char('q')), false, false, false),
            Some(Action::Quit)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('r')), false, false, false),
            Some(Action::Reload)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('u')), false, false, false),
            Some(Action::RefreshConfiguredMembership)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('s')), false, false, false),
            Some(Action::ToggleStatus)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('t')), false, false, false),
            Some(Action::CycleTheme)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('g')), false, false, false),
            Some(Action::OpenPicker)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('h')), false, false, false),
            Some(Action::ToggleHelp)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('/')), false, false, false),
            Some(Action::BeginFilter)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('c')), false, false, false),
            Some(Action::ClearFilter)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('d')), false, false, false),
            Some(Action::RefreshDetailFeeds)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Up), false, false, false),
            Some(Action::MoveUp)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Down), false, false, false),
            Some(Action::MoveDown)
        );
        assert_eq!(
            map_key_event(press(KeyCode::PageUp), false, false, false),
            Some(Action::MovePageUp)
        );
        assert_eq!(
            map_key_event(press(KeyCode::PageDown), false, false, false),
            Some(Action::MovePageDown)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Home), false, false, false),
            Some(Action::MoveFirst)
        );
        assert_eq!(
            map_key_event(press(KeyCode::End), false, false, false),
            Some(Action::MoveLast)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Tab), false, false, false),
            Some(Action::ToggleWatchlistFocus)
        );
    }

    #[test]
    fn picker_open_mode_maps_enter_escape_and_arrows() {
        assert_eq!(
            map_key_event(press(KeyCode::Enter), true, false, false),
            Some(Action::PickerApply)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Esc), true, false, false),
            Some(Action::PickerCancel)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Up), true, false, false),
            Some(Action::MoveUp)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Down), true, false, false),
            Some(Action::MoveDown)
        );
        // h/? from picker mode opens help
        assert_eq!(
            map_key_event(press(KeyCode::Char('h')), true, false, false),
            Some(Action::ToggleHelp)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('?')), true, false, false),
            Some(Action::ToggleHelp)
        );
    }

    #[test]
    fn help_open_mode_maps_close_keys_only() {
        assert_eq!(
            map_key_event(press(KeyCode::Esc), false, true, false),
            Some(Action::ToggleHelp)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('h')), false, true, false),
            Some(Action::ToggleHelp)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('?')), false, true, false),
            Some(Action::ToggleHelp)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('q')), false, true, false),
            Some(Action::Quit)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('r')), false, true, false),
            None
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('g')), false, true, false),
            None
        );
        assert_eq!(map_key_event(press(KeyCode::Up), false, true, false), None);
    }

    #[test]
    fn filter_input_mode_maps_chars_and_controls() {
        assert_eq!(
            map_key_event(press(KeyCode::Char('A')), false, false, true),
            Some(Action::FilterChar('A'))
        );
        assert_eq!(
            map_key_event(press(KeyCode::Backspace), false, false, true),
            Some(Action::FilterBackspace)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Enter), false, false, true),
            Some(Action::FilterApply)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Esc), false, false, true),
            Some(Action::FilterCancel)
        );
        // All chars are accepted in filter input mode
        assert_eq!(
            map_key_event(press(KeyCode::Char('q')), false, false, true),
            Some(Action::FilterChar('q'))
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('?')), false, false, true),
            Some(Action::FilterChar('?'))
        );
    }

    #[test]
    fn maps_watchlist_add_remove_keys() {
        assert_eq!(
            map_key_event(press(KeyCode::Char('z')), false, false, false),
            Some(Action::AddSelectedSymbolToWatchlist)
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('x')), false, false, false),
            Some(Action::RemoveSelectedSymbolFromWatchlist)
        );
    }

    #[test]
    fn ignores_unmapped_keys() {
        assert_eq!(
            map_key_event(press(KeyCode::Left), false, false, false),
            None
        );
        assert_eq!(
            map_key_event(press(KeyCode::Char('a')), true, false, false),
            None
        );
        assert_eq!(
            map_key_event(press(KeyCode::Left), false, true, false),
            None
        );
    }
}
