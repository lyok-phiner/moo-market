//! Modal-only action classification and App-owned transition commits.
//!
//! `modal_route` is a pure classification of already-mapped `Action` values.
//! The `App` implementation remains the main-thread state writer; this module
//! neither maps physical keys nor owns worker, IPC, generation, or stale-result
//! policy.

use crate::tui::input::Action;

use super::App;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ModalRoute {
    ToggleHelp,
    OpenPicker,
    ApplyPicker,
    CancelPicker,
    OpenBenchmarkPicker,
    ApplyBenchmarkPicker,
    CancelBenchmarkPicker,
    BeginManualAdd,
    ManualAddChar(char),
    ManualAddBackspace,
    ManualAddClear,
    SubmitManualAdd,
    CancelManualAdd,
}

pub(super) fn modal_route(action: &Action) -> Option<ModalRoute> {
    match action {
        Action::ToggleHelp => Some(ModalRoute::ToggleHelp),
        Action::OpenPicker => Some(ModalRoute::OpenPicker),
        Action::PickerApply => Some(ModalRoute::ApplyPicker),
        Action::PickerCancel => Some(ModalRoute::CancelPicker),
        Action::OpenBenchmarkPicker => Some(ModalRoute::OpenBenchmarkPicker),
        Action::BenchmarkPickerApply => Some(ModalRoute::ApplyBenchmarkPicker),
        Action::BenchmarkPickerCancel => Some(ModalRoute::CancelBenchmarkPicker),
        Action::BeginManualAdd => Some(ModalRoute::BeginManualAdd),
        Action::ManualAddChar(ch) => Some(ModalRoute::ManualAddChar(*ch)),
        Action::ManualAddBackspace => Some(ModalRoute::ManualAddBackspace),
        Action::ManualAddClear => Some(ModalRoute::ManualAddClear),
        Action::ManualAddSubmit => Some(ModalRoute::SubmitManualAdd),
        Action::ManualAddCancel => Some(ModalRoute::CancelManualAdd),
        _ => None,
    }
}

impl App {
    pub(super) fn commit_modal_route(&mut self, route: ModalRoute) {
        match route {
            ModalRoute::ToggleHelp => {
                // Preserve the established picker-close-before-help-toggle order.
                self.close_picker();
                self.show_help = !self.show_help;
            }
            ModalRoute::OpenPicker => self.open_picker(),
            ModalRoute::ApplyPicker => self.apply_selected_picker_group(),
            ModalRoute::CancelPicker => self.close_picker(),
            ModalRoute::OpenBenchmarkPicker => self.open_benchmark_picker(),
            ModalRoute::ApplyBenchmarkPicker => self.apply_benchmark_picker(),
            ModalRoute::CancelBenchmarkPicker => self.close_benchmark_picker(),
            ModalRoute::BeginManualAdd => self.begin_manual_add(),
            ModalRoute::ManualAddChar(ch) => self.manual_add_char(ch),
            ModalRoute::ManualAddBackspace => self.manual_add_backspace(),
            ModalRoute::ManualAddClear => self.manual_add_clear(),
            ModalRoute::SubmitManualAdd => self.manual_add_submit(),
            ModalRoute::CancelManualAdd => self.manual_add_cancel(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_only_modal_actions_without_assigning_feature_policy() {
        assert_eq!(
            modal_route(&Action::ToggleHelp),
            Some(ModalRoute::ToggleHelp)
        );
        assert_eq!(
            modal_route(&Action::ManualAddChar('A')),
            Some(ModalRoute::ManualAddChar('A'))
        );
        assert_eq!(
            modal_route(&Action::PickerApply),
            Some(ModalRoute::ApplyPicker)
        );
        assert_eq!(modal_route(&Action::Enter), None);
        assert_eq!(modal_route(&Action::MoveDown), None);
        assert_eq!(modal_route(&Action::Reload), None);
        assert_eq!(modal_route(&Action::AddSelectedSymbolToWatchlist), None);
    }
}
