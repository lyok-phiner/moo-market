use super::App;
use crate::tui::model::{build_group_picker, GroupPickerState};

impl App {
    pub fn picker_open(&self) -> bool {
        self.group_picker.as_ref().map(|p| p.open).unwrap_or(false)
    }

    pub fn picker_state(&self) -> Option<&GroupPickerState> {
        self.group_picker.as_ref()
    }

    pub fn picker_selected_index(&self) -> usize {
        self.group_picker
            .as_ref()
            .map(|p| p.selected_index)
            .unwrap_or(0)
    }

    pub fn picker_selected_group_name(&self) -> Option<String> {
        self.group_picker
            .as_ref()
            .and_then(|p| p.items.get(p.selected_index))
            .and_then(|item| item.group_name.clone())
    }

    pub(super) fn open_picker(&mut self) {
        if self.picker_open() {
            return;
        }

        // Initialize or reuse existing group picker state
        let picker = self
            .group_picker
            .get_or_insert_with(|| build_group_picker(None, None));
        picker.open = true;
        // Set selected index to current group if possible
        if let Some(current) = &self.current_group {
            let idx = picker
                .items
                .iter()
                .position(|item| item.group_name.as_deref() == Some(current.as_str()));
            if let Some(i) = idx {
                picker.selected_index = i;
            } else {
                picker.selected_index = 0;
            }
        } else {
            picker.selected_index = 0;
        }
    }

    pub(super) fn close_picker(&mut self) {
        if let Some(picker) = &mut self.group_picker {
            picker.open = false;
        }
    }

    pub(super) fn move_picker_up(&mut self) {
        if let Some(picker) = &mut self.group_picker {
            if picker.selected_index > 0 {
                picker.selected_index -= 1;
            }
        }
    }

    pub(super) fn move_picker_down(&mut self) {
        if let Some(picker) = &mut self.group_picker {
            let max = picker.items.len().saturating_sub(1);
            if picker.selected_index < max {
                picker.selected_index += 1;
            }
        }
    }

    pub(super) fn apply_selected_picker_group(&mut self) {
        let selected_group = self.picker_selected_group_name();
        self.close_picker();
        self.reload_for_group(selected_group);
    }

    pub(super) fn move_visible_group(&mut self, delta: isize) {
        let len = self.visible_group_items().len();
        if len == 0 {
            self.visible_group_index = 0;
            return;
        }
        self.visible_group_index = if delta.is_negative() {
            self.visible_group_index
                .saturating_sub(delta.unsigned_abs())
        } else {
            self.visible_group_index
                .saturating_add(delta as usize)
                .min(len - 1)
        };
    }

    pub(super) fn activate_visible_group(&mut self) {
        let group = self
            .visible_group_items()
            .get(self.visible_group_index)
            .and_then(|item| item.group_name.clone());
        self.reload_for_group(group);
    }
}
