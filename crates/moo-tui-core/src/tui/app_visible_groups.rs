use super::App;
use crate::tui::model::VisibleWatchlistFocus;

impl App {
    pub(super) fn toggle_visible_group_focus(&mut self) {
        self.visible_watchlist_focus = match self.visible_watchlist_focus {
            VisibleWatchlistFocus::Groups => VisibleWatchlistFocus::Symbols,
            VisibleWatchlistFocus::Symbols => VisibleWatchlistFocus::Groups,
        };
    }

    pub(super) fn visible_groups_focused(&self) -> bool {
        self.visible_watchlist_focus == VisibleWatchlistFocus::Groups
    }

    pub(super) fn visible_symbols_focused(&self) -> bool {
        self.visible_watchlist_focus == VisibleWatchlistFocus::Symbols
    }
}
