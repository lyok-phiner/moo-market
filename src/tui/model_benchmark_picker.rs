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
    pub items: Vec<BenchmarkPickerItem>,
    pub selected_index: usize,
    pub original_selection: BenchmarkPickerSelection,
    pub open: bool,
}

impl BenchmarkPickerState {
    pub fn selected(&self) -> Option<&BenchmarkPickerItem> {
        self.items.get(self.selected_index)
    }

    pub fn move_by(&mut self, delta: isize) {
        let max = self.items.len().saturating_sub(1);
        self.selected_index = if delta.is_negative() {
            self.selected_index.saturating_sub(delta.unsigned_abs())
        } else {
            self.selected_index.saturating_add(delta as usize).min(max)
        };
    }
}
