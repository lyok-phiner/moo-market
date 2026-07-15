#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum IndustryDetailFocus {
    #[default]
    Gainers,
    Losers,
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
    pub selected_gainer_code: Option<String>,
    pub selected_gainer_index: Option<usize>,
    pub selected_loser_code: Option<String>,
    pub selected_loser_index: Option<usize>,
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
    pub fn gainers(&self) -> &[crate::api::IndustryConstituentQuote] {
        match &self.load_state {
            IndustryDetailLoadState::Loaded(result) => &result.top_gainers,
            IndustryDetailLoadState::Loading | IndustryDetailLoadState::Error(_) => &[],
        }
    }

    pub fn losers(&self) -> &[crate::api::IndustryConstituentQuote] {
        match &self.load_state {
            IndustryDetailLoadState::Loaded(result) => &result.top_losers,
            IndustryDetailLoadState::Loading | IndustryDetailLoadState::Error(_) => &[],
        }
    }

    pub fn constituents(&self) -> &[crate::api::IndustryConstituentQuote] {
        match &self.load_state {
            IndustryDetailLoadState::Loaded(result) => &result.constituents,
            IndustryDetailLoadState::Loading | IndustryDetailLoadState::Error(_) => &[],
        }
    }

    pub fn selected_gainer(&self) -> Option<&crate::api::IndustryConstituentQuote> {
        self.selected_gainer_index
            .and_then(|index| self.gainers().get(index))
    }

    pub fn selected_loser(&self) -> Option<&crate::api::IndustryConstituentQuote> {
        self.selected_loser_index
            .and_then(|index| self.losers().get(index))
    }

    pub fn selected_constituent(&self) -> Option<&crate::api::IndustryConstituentQuote> {
        self.selected_constituent_index
            .and_then(|index| self.constituents().get(index))
    }

    pub fn selected_industry_detail_security(&self) -> Option<crate::Security> {
        let row = match self.detail_focus {
            IndustryDetailFocus::Gainers => self.selected_gainer(),
            IndustryDetailFocus::Losers => self.selected_loser(),
            IndustryDetailFocus::Constituents => self.selected_constituent(),
        }?;
        Some(crate::Security::new(crate::Market::Us, row.symbol.clone()))
    }

    pub fn replace_result(
        &mut self,
        result: crate::api::IndustryDetailResult,
        visible_rows: usize,
    ) {
        let gainer = reconcile_selection(
            self.selected_gainer_code.as_deref(),
            self.selected_gainer_index,
            &result.top_gainers,
        );
        let loser = reconcile_selection(
            self.selected_loser_code.as_deref(),
            self.selected_loser_index,
            &result.top_losers,
        );
        let constituent = reconcile_selection(
            self.selected_constituent_code.as_deref(),
            self.selected_constituent_index,
            &result.constituents,
        );
        self.load_state = IndustryDetailLoadState::Loaded(result);
        self.set_gainer_selection(gainer);
        self.set_loser_selection(loser);
        self.set_constituent_selection(constituent, visible_rows);
    }

    pub fn move_gainer_selection(&mut self, delta: isize) {
        let next = moved_index(self.selected_gainer_index, self.gainers().len(), delta);
        self.set_gainer_selection(next);
    }

    pub fn move_loser_selection(&mut self, delta: isize) {
        let next = moved_index(self.selected_loser_index, self.losers().len(), delta);
        self.set_loser_selection(next);
    }

    pub fn move_constituent_selection(&mut self, delta: isize, visible_rows: usize) {
        let next = moved_index(
            self.selected_constituent_index,
            self.constituents().len(),
            delta,
        );
        self.set_constituent_selection(next, visible_rows);
    }

    fn set_gainer_selection(&mut self, index: Option<usize>) {
        let index = clamp_index(index, self.gainers().len());
        self.selected_gainer_index = index;
        self.selected_gainer_code = index.map(|value| self.gainers()[value].symbol.clone());
    }

    fn set_loser_selection(&mut self, index: Option<usize>) {
        let index = clamp_index(index, self.losers().len());
        self.selected_loser_index = index;
        self.selected_loser_code = index.map(|value| self.losers()[value].symbol.clone());
    }

    pub fn set_constituent_selection(&mut self, index: Option<usize>, visible_rows: usize) {
        let len = self.constituents().len();
        let index = clamp_index(index, len);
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

fn reconcile_selection(
    old_code: Option<&str>,
    old_index: Option<usize>,
    rows: &[crate::api::IndustryConstituentQuote],
) -> Option<usize> {
    old_code
        .and_then(|code| rows.iter().position(|row| row.symbol == code))
        .or_else(|| (!rows.is_empty()).then(|| old_index.unwrap_or(0).min(rows.len() - 1)))
}

fn clamp_index(index: Option<usize>, len: usize) -> Option<usize> {
    index.filter(|_| len > 0).map(|value| value.min(len - 1))
}

fn moved_index(current: Option<usize>, len: usize, delta: isize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let current = current.unwrap_or(0);
    Some(if delta.is_negative() {
        current.saturating_sub(delta.unsigned_abs())
    } else {
        current.saturating_add(delta as usize).min(len - 1)
    })
}
