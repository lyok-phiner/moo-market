use super::{App, MainPanelFocus};

const DETAIL_PAGE_STEP: usize = 8;

impl App {
    pub(super) fn apply_detail_scroll_action(
        &mut self,
        action: &crate::tui::input::Action,
    ) -> bool {
        self.sync_detail_offset();
        match action {
            crate::tui::input::Action::MoveUp => {
                self.detail_scroll.scroll_up(1);
                false
            }
            crate::tui::input::Action::MoveDown => {
                self.detail_scroll.scroll_down(
                    1,
                    self.detail_total_rows().unwrap_or(0),
                    self.detail_visible_rows(),
                );
                false
            }
            crate::tui::input::Action::MovePageUp => {
                self.detail_scroll.scroll_up(DETAIL_PAGE_STEP);
                false
            }
            crate::tui::input::Action::MovePageDown => {
                self.detail_scroll.scroll_down(
                    DETAIL_PAGE_STEP,
                    self.detail_total_rows().unwrap_or(0),
                    self.detail_visible_rows(),
                );
                false
            }
            crate::tui::input::Action::MoveFirst => {
                self.detail_scroll.scroll_to_top();
                false
            }
            crate::tui::input::Action::MoveLast => {
                let total = self.detail_total_rows().unwrap_or(0);
                let visible = self.detail_visible_rows();
                self.detail_scroll.scroll_to_bottom(total, visible);
                false
            }
            _ => false,
        }
    }

    pub(super) fn open_detail_panel(&mut self) {
        self.show_detail = !self.show_detail;
        self.detail_scroll.reset();
        if self.show_detail {
            self.main_panel_focus = MainPanelFocus::DetailPanel;
        } else if self.main_panel_focus == MainPanelFocus::DetailPanel {
            self.main_panel_focus = MainPanelFocus::Watchlist;
        }
    }

    fn sync_detail_offset(&mut self) {
        let total = self.detail_total_rows().unwrap_or(0);
        let visible = self.detail_visible_body_rows.get().max(1);
        let max = crate::tui::model::max_detail_scroll_offset(total, visible);
        self.detail_scroll.offset = self.detail_scroll.offset.min(max);
    }
}
