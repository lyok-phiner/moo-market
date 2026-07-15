#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IndustryDetailFocus {
    #[default]
    TopMovers,
    Constituents,
}

#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub enum IndustryDetailLoadState {
    Loading,
    Loaded(crate::api::IndustryDetailResult),
    Error(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndustryDetailRefreshReason {
    Initial,
    Manual,
    Automatic,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IndustryDetailPageState {
    pub industry_code: String,
    pub industry_name: String,
    pub load_state: IndustryDetailLoadState,
    pub request_generation: u64,
    pub origin_focus: super::model_types::MainPanelFocus,
    pub origin_selected_code: Option<String>,
    pub origin_logical_index: Option<usize>,
    pub detail_focus: IndustryDetailFocus,
    pub selected_constituent_code: Option<String>,
    pub selected_constituent_index: Option<usize>,
    pub constituent_scroll_offset: usize,
    pub is_refreshing: bool,
    pub refresh_reason: Option<IndustryDetailRefreshReason>,
    pub last_refresh_started_at: Option<std::time::Instant>,
    pub last_refresh_completed_at: Option<std::time::Instant>,
    pub next_refresh_at: Option<std::time::Instant>,
    pub active_connection_generation: u64,
}

impl IndustryDetailPageState {
    pub fn constituents(&self) -> &[crate::api::IndustryConstituentQuote] {
        match &self.load_state {
            IndustryDetailLoadState::Loaded(result) => &result.constituents,
            IndustryDetailLoadState::Loading | IndustryDetailLoadState::Error(_) => &[],
        }
    }

    pub fn replace_result(
        &mut self,
        result: crate::api::IndustryDetailResult,
        visible_rows: usize,
    ) {
        let old_code = self.selected_constituent_code.clone();
        let old_index = self.selected_constituent_index.unwrap_or(0);
        let selected = old_code
            .as_ref()
            .and_then(|code| {
                result
                    .constituents
                    .iter()
                    .position(|row| row.symbol == *code)
            })
            .or_else(|| {
                (!result.constituents.is_empty())
                    .then(|| old_index.min(result.constituents.len() - 1))
            });
        self.load_state = IndustryDetailLoadState::Loaded(result);
        self.set_constituent_selection(selected, visible_rows);
    }

    pub fn move_constituent_selection(&mut self, delta: isize, visible_rows: usize) {
        let len = self.constituents().len();
        if len == 0 {
            self.set_constituent_selection(None, visible_rows);
            return;
        }
        let current = self.selected_constituent_index.unwrap_or(0);
        let next = if delta.is_negative() {
            current.saturating_sub(delta.unsigned_abs())
        } else {
            current.saturating_add(delta as usize).min(len - 1)
        };
        self.set_constituent_selection(Some(next), visible_rows);
    }

    pub fn set_constituent_selection(&mut self, index: Option<usize>, visible_rows: usize) {
        let len = self.constituents().len();
        let index = index.filter(|_| len > 0).map(|value| value.min(len - 1));
        self.selected_constituent_index = index;
        self.selected_constituent_code =
            index.map(|value| self.constituents()[value].symbol.clone());
        if let Some(index) = index {
            let visible = visible_rows.max(1);
            if index < self.constituent_scroll_offset {
                self.constituent_scroll_offset = index;
            } else if index >= self.constituent_scroll_offset.saturating_add(visible) {
                self.constituent_scroll_offset = index + 1 - visible;
            }
            self.constituent_scroll_offset = self
                .constituent_scroll_offset
                .min(len.saturating_sub(visible));
        } else {
            self.constituent_scroll_offset = 0;
        }
    }
}
