use super::App;
use crate::tui::{input::Action, model::IndustryDetailFocus};

impl App {
    pub(super) fn apply_industry_detail_action(&mut self, action: Action) -> bool {
        let focus = self
            .industry_detail
            .as_ref()
            .map(|state| state.detail_focus)
            .unwrap_or_default();
        match action {
            Action::Quit | Action::Back => self.restore_dashboard_from_detail(),
            Action::EnterIndustryDetail if focus == IndustryDetailFocus::Constituents => {
                self.open_stock_detail_from_current_selection()
            }
            Action::TogglePanelFocus => self.toggle_detail_focus(),
            Action::MoveUp => self.move_industry_detail_selection(focus, -1),
            Action::MoveDown => self.move_industry_detail_selection(focus, 1),
            Action::MovePageUp if focus == IndustryDetailFocus::Constituents => {
                self.page_constituent_selection(-1)
            }
            Action::MovePageDown if focus == IndustryDetailFocus::Constituents => {
                self.page_constituent_selection(1)
            }
            Action::AddSelectedSymbolToWatchlist => self.add_selected_industry_detail_security(),
            Action::ToggleDetail => self.refresh_industry_detail_manual(),
            _ => {}
        }
        false
    }

    fn move_industry_detail_selection(&mut self, focus: IndustryDetailFocus, delta: isize) {
        match focus {
            IndustryDetailFocus::Gainers => self.move_gainer_selection(delta),
            IndustryDetailFocus::Losers => self.move_loser_selection(delta),
            IndustryDetailFocus::Constituents => self.move_constituent_selection(delta),
        }
    }

    fn add_selected_industry_detail_security(&mut self) {
        if let Some(security) = self.selected_security_for_industry_detail_action() {
            self.watchlist_mutation_for(
                security,
                crate::WatchlistModifyOperation::Add,
                "industry-detail-selected",
            );
        }
    }

    pub(super) fn selected_security_for_industry_detail_action(&self) -> Option<crate::Security> {
        self.industry_detail
            .as_ref()?
            .selected_industry_detail_security()
    }
}
