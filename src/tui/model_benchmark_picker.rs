use crate::Security;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BenchmarkPickerSelection {
    Default,
    Explicit(Security),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BenchmarkPickerItem {
    pub security: Option<Security>,
    pub label: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BenchmarkPickerState {
    pub subject: Security,
    pub all_items: Vec<BenchmarkPickerItem>,
    pub filtered_indices: Vec<usize>,
    pub selected_index: usize,
    pub query: String,
    pub search_active: bool,
    pub original_selection: BenchmarkPickerSelection,
    pub open: bool,
}

impl BenchmarkPickerState {
    pub fn selected(&self) -> Option<&BenchmarkPickerItem> {
        self.filtered_indices
            .get(self.selected_index)
            .and_then(|index| self.all_items.get(*index))
    }

    pub fn visible_items(&self) -> impl Iterator<Item = &BenchmarkPickerItem> {
        self.filtered_indices
            .iter()
            .filter_map(|index| self.all_items.get(*index))
    }

    pub fn filter(&mut self) {
        let previous_security = self.selected().and_then(|item| item.security.clone());
        let query = self.query.trim().to_ascii_lowercase();
        self.filtered_indices = self
            .all_items
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                query.is_empty()
                    || item.is_default
                        && (query == "default" || item.label.to_ascii_lowercase().contains(&query))
                    || item.label.to_ascii_lowercase().contains(&query)
            })
            .map(|(index, _)| index)
            .collect();
        self.selected_index = self
            .selected_index
            .min(self.filtered_indices.len().saturating_sub(1));
        if let Some(security) = previous_security {
            let matching_index = self
                .filtered_indices
                .iter()
                .position(|index| self.all_items[*index].security.as_ref() == Some(&security));
            if let Some(index) = matching_index {
                self.selected_index = index;
            }
        }
    }

    pub fn set_query(&mut self, query: String) {
        self.query = query;
        self.filter();
    }

    pub fn move_by(&mut self, delta: isize) {
        let max = self.filtered_indices.len().saturating_sub(1);
        self.selected_index = if delta.is_negative() {
            self.selected_index.saturating_sub(delta.unsigned_abs())
        } else {
            self.selected_index.saturating_add(delta as usize).min(max)
        };
    }

    pub fn move_first(&mut self) {
        self.selected_index = 0;
    }

    pub fn move_last(&mut self) {
        self.selected_index = self.filtered_indices.len().saturating_sub(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picker() -> BenchmarkPickerState {
        let items = vec![
            BenchmarkPickerItem {
                security: None,
                label: "Use default benchmark (QQQ)".into(),
                is_default: true,
            },
            BenchmarkPickerItem {
                security: Some(Security::new(crate::Market::Us, "SMH")),
                label: "SMH Semiconductor ETF".into(),
                is_default: false,
            },
            BenchmarkPickerItem {
                security: Some(Security::new(crate::Market::Us, "XLE")),
                label: "XLE Energy ETF".into(),
                is_default: false,
            },
        ];
        let mut picker = BenchmarkPickerState {
            subject: Security::new(crate::Market::Us, "NVDA"),
            all_items: items,
            filtered_indices: Vec::new(),
            selected_index: 0,
            query: String::new(),
            search_active: false,
            original_selection: BenchmarkPickerSelection::Default,
            open: true,
        };
        picker.filter();
        picker
    }

    #[test]
    fn filtering_is_case_insensitive_and_preserves_order() {
        let mut picker = picker();
        picker.set_query("sMh".into());
        assert_eq!(picker.visible_items().count(), 1);
        assert_eq!(
            picker.selected().unwrap().security.as_ref().unwrap().code,
            "SMH"
        );
    }

    #[test]
    fn default_row_matches_default_query_and_no_results_are_safe() {
        let mut picker = picker();
        picker.set_query("default".into());
        assert_eq!(picker.visible_items().count(), 1);
        picker.set_query("nothing".into());
        assert_eq!(picker.visible_items().count(), 0);
        assert!(picker.selected().is_none());
    }
}
