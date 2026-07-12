use super::{App, MainPanelFocus, UiMessageSeverity, UiMessageSource};
use crate::tui::manual_symbol::{parse_manual_watchlist_symbol, MAX_MANUAL_SYMBOL_LEN};

impl App {
    pub fn manual_add_open(&self) -> bool {
        self.manual_add_input.is_some()
    }
    pub fn manual_add_value(&self) -> Option<&str> {
        self.manual_add_input.as_deref()
    }

    pub(super) fn begin_manual_add(&mut self) {
        if self.manual_add_input.is_none() {
            self.manual_add_restore_focus = Some(self.main_panel_focus);
            self.manual_add_input = Some(String::new());
            self.publish_status(
                UiMessageSeverity::Info,
                UiMessageSource::System,
                "Enter a symbol, e.g. AAPL or US.AAPL".into(),
            );
        }
    }

    pub(super) fn manual_add_char(&mut self, ch: char) {
        if let Some(input) = &mut self.manual_add_input {
            if input.len() < MAX_MANUAL_SYMBOL_LEN && ch.is_ascii() && !ch.is_ascii_control() {
                input.push(ch);
            }
        }
    }
    pub(super) fn manual_add_backspace(&mut self) {
        if let Some(input) = &mut self.manual_add_input {
            input.pop();
        }
    }
    pub(super) fn manual_add_clear(&mut self) {
        if let Some(input) = &mut self.manual_add_input {
            input.clear();
        }
    }
    pub(super) fn manual_add_cancel(&mut self) {
        self.close_manual_add();
    }

    pub(super) fn manual_add_submit(&mut self) {
        let Some(input) = self.manual_add_input.as_deref() else {
            return;
        };
        let security = match parse_manual_watchlist_symbol(input) {
            Ok(security) => security,
            Err(error) => {
                self.publish_status(
                    UiMessageSeverity::Warning,
                    UiMessageSource::System,
                    error.to_string(),
                );
                return;
            }
        };
        if self.membership_view(&security)
            == crate::tui::watchlist_membership::MembershipView::Member
        {
            let label = crate::api::helpers::format_symbol(&security);
            let group = self
                .membership
                .snapshot()
                .map(|snapshot| snapshot.group_name.as_str())
                .unwrap_or("watchlist");
            self.publish_status(
                UiMessageSeverity::Info,
                UiMessageSource::System,
                format!("{label} is already in {group}"),
            );
            self.close_manual_add();
            return;
        }
        self.close_manual_add();
        self.watchlist_mutation_for(security, crate::WatchlistModifyOperation::Add, "manual");
    }

    fn close_manual_add(&mut self) {
        self.manual_add_input = None;
        self.main_panel_focus = self
            .manual_add_restore_focus
            .take()
            .unwrap_or(MainPanelFocus::Watchlist);
    }
}
