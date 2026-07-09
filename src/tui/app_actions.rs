use super::App;
use crate::tui::{input::Action, model::build_group_picker};

impl App {
    pub fn apply(&mut self, action: Action) -> bool {
        match action {
            Action::Quit => true,
            Action::Reload => {
                self.reload();
                false
            }
            Action::ToggleStatus => {
                self.show_status = !self.show_status;
                false
            }
            Action::MoveUp => {
                if self.picker_open() {
                    if let Some(picker) = &mut self.group_picker {
                        if picker.selected_index > 0 {
                            picker.selected_index -= 1;
                        }
                    }
                } else if self.selected > 0 {
                    self.selected -= 1;
                }
                false
            }
            Action::MoveDown => {
                if self.picker_open() {
                    if let Some(picker) = &mut self.group_picker {
                        let max = picker.items.len().saturating_sub(1);
                        if picker.selected_index < max {
                            picker.selected_index += 1;
                        }
                    }
                } else {
                    let row_count = self.rows_len();
                    if self.selected + 1 < row_count {
                        self.selected += 1;
                    }
                }
                false
            }
            Action::ToggleHelp => {
                // Close picker if open, then toggle help
                if let Some(picker) = &mut self.group_picker {
                    picker.open = false;
                }
                self.show_help = !self.show_help;
                false
            }
            Action::OpenPicker => {
                if !self.picker_open() {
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
                false
            }
            Action::PickerApply => {
                let selected_group = self.picker_selected_group_name();
                if let Some(picker) = &mut self.group_picker {
                    picker.open = false;
                }
                // Apply only if different from current, or if same but we still reload
                // For simplicity, always reload with the selected group
                self.reload_for_group(selected_group);
                false
            }
            Action::BeginFilter => {
                if !self.filter_input_open() {
                    // Seed input with current filter query
                    self.filter_input = Some(self.filter_query.clone().unwrap_or_default());
                }
                false
            }
            Action::FilterChar(ch) => {
                if let Some(buffer) = &mut self.filter_input {
                    buffer.push(ch);
                }
                false
            }
            Action::FilterBackspace => {
                if let Some(buffer) = &mut self.filter_input {
                    buffer.pop();
                }
                false
            }
            Action::FilterApply => {
                if let Some(buffer) = self.filter_input.take() {
                    let trimmed = buffer.trim().to_string();
                    if trimmed.is_empty() {
                        self.filter_query = None;
                    } else {
                        self.filter_query = Some(trimmed);
                    }
                    self.clamp_selection_to_filtered();
                }
                false
            }
            Action::FilterCancel => {
                self.filter_input = None;
                false
            }
            Action::ClearFilter => {
                self.filter_query = None;
                self.filter_input = None;
                self.clamp_selection_to_filtered();
                false
            }
            Action::PickerCancel => {
                if let Some(picker) = &mut self.group_picker {
                    picker.open = false;
                }
                false
            }
        }
    }
}
