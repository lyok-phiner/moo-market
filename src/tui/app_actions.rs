use super::App;
use crate::tui::input::Action;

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
                    self.move_picker_up();
                } else if self.selected > 0 {
                    self.selected -= 1;
                }
                false
            }
            Action::MoveDown => {
                if self.picker_open() {
                    self.move_picker_down();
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
                self.close_picker();
                self.show_help = !self.show_help;
                false
            }
            Action::OpenPicker => {
                self.open_picker();
                false
            }
            Action::PickerApply => {
                self.apply_selected_picker_group();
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
                self.close_picker();
                false
            }
        }
    }
}
