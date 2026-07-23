use crate::tui::model::{BenchmarkPickerItem, BenchmarkPickerSelection, BenchmarkPickerState};

use super::{App, MainPanelFocus, UiMessageSeverity, UiMessageSource};

impl App {
    pub fn benchmark_picker_open(&self) -> bool {
        self.benchmark_picker
            .as_ref()
            .is_some_and(|picker| picker.open)
    }

    pub fn benchmark_picker_state(&self) -> Option<&BenchmarkPickerState> {
        self.benchmark_picker.as_ref()
    }

    pub(super) fn open_benchmark_picker(&mut self) {
        if self.main_panel_focus != MainPanelFocus::Watchlist || !self.visible_symbols_focused() {
            self.publish_status(
                UiMessageSeverity::Info,
                UiMessageSource::System,
                "No Watchlist symbol selected".into(),
            );
            return;
        }
        let Some(subject) = self.selected_security() else {
            self.publish_status(
                UiMessageSeverity::Info,
                UiMessageSource::System,
                "No Watchlist symbol selected".into(),
            );
            return;
        };
        let config = self.benchmark_config.clone().unwrap_or_default();
        let (effective, source) = config.resolve(&subject);
        let mut items = vec![BenchmarkPickerItem {
            security: None,
            label: format!(
                "Use default benchmark ({})",
                crate::api::helpers::format_symbol(&config.default_benchmark)
            ),
            is_default: true,
        }];
        items.extend(
            crate::etf_manifest::approved_etf_manifest()
                .into_iter()
                .map(|security| BenchmarkPickerItem {
                    label: format!(
                        "{} {}",
                        crate::api::helpers::format_symbol(&security),
                        crate::etf_manifest::etf_industry_name(&security.code).unwrap_or("ETF")
                    ),
                    security: Some(security),
                    is_default: false,
                }),
        );
        let selection = if source == crate::tui::relative_strength::BenchmarkSource::Explicit {
            BenchmarkPickerSelection::Explicit(effective.clone())
        } else {
            BenchmarkPickerSelection::Default
        };
        let selected_index = items
            .iter()
            .position(|item| match (&selection, &item.security) {
                (BenchmarkPickerSelection::Default, None) => true,
                (BenchmarkPickerSelection::Explicit(current), Some(candidate)) => {
                    current == candidate
                }
                _ => false,
            })
            .unwrap_or(0);
        let mut picker = BenchmarkPickerState {
            subject,
            all_items: items,
            filtered_indices: Vec::new(),
            selected_index,
            query: String::new(),
            search_active: false,
            original_selection: selection,
            open: true,
        };
        picker.filter();
        self.benchmark_picker = Some(picker);
    }

    pub(super) fn close_benchmark_picker(&mut self) {
        if let Some(picker) = &mut self.benchmark_picker {
            picker.open = false;
        }
    }

    fn move_benchmark_picker(&mut self, delta: isize) {
        if let Some(picker) = &mut self.benchmark_picker {
            picker.move_by(delta);
        }
    }

    pub(super) fn apply_benchmark_picker_action(
        &mut self,
        action: crate::tui::input::Action,
    ) -> bool {
        if let Some(picker) = &mut self.benchmark_picker {
            if picker.search_active {
                match action {
                    crate::tui::input::Action::BenchmarkPickerChar(ch) => {
                        picker.query.push(ch);
                        picker.filter();
                        return false;
                    }
                    crate::tui::input::Action::BenchmarkPickerBackspace => {
                        picker.query.pop();
                        picker.filter();
                        return false;
                    }
                    crate::tui::input::Action::BenchmarkPickerClear => {
                        picker.query.clear();
                        picker.filter();
                        return false;
                    }
                    crate::tui::input::Action::BenchmarkPickerSearch => {
                        picker.search_active = false;
                        return false;
                    }
                    crate::tui::input::Action::BenchmarkPickerCancel => {
                        picker.search_active = false;
                        picker.query.clear();
                        picker.filter();
                        return false;
                    }
                    crate::tui::input::Action::MoveUp
                    | crate::tui::input::Action::MoveDown
                    | crate::tui::input::Action::MoveFirst
                    | crate::tui::input::Action::MoveLast => {}
                    crate::tui::input::Action::BenchmarkPickerApply => {
                        picker.search_active = false;
                        return false;
                    }
                    _ => {}
                }
            }
        }
        match action {
            crate::tui::input::Action::BenchmarkPickerSearch => {
                if let Some(picker) = &mut self.benchmark_picker {
                    picker.search_active = true;
                }
            }
            crate::tui::input::Action::BenchmarkPickerChar(ch) => {
                if let Some(picker) = &mut self.benchmark_picker {
                    if picker.search_active {
                        picker.query.push(ch);
                        picker.filter();
                    }
                }
            }
            crate::tui::input::Action::BenchmarkPickerBackspace => {
                if let Some(picker) = &mut self.benchmark_picker {
                    if picker.search_active {
                        picker.query.pop();
                        picker.filter();
                    }
                }
            }
            _ => match action {
                crate::tui::input::Action::MoveUp => self.move_benchmark_picker(-1),
                crate::tui::input::Action::MoveDown => self.move_benchmark_picker(1),
                crate::tui::input::Action::MoveFirst => {
                    if let Some(p) = &mut self.benchmark_picker {
                        p.move_first()
                    }
                }
                crate::tui::input::Action::MoveLast => {
                    if let Some(p) = &mut self.benchmark_picker {
                        p.move_last()
                    }
                }
                crate::tui::input::Action::BenchmarkPickerCancel => self.close_benchmark_picker(),
                crate::tui::input::Action::BenchmarkPickerApply => self.apply_benchmark_picker(),
                _ => {}
            },
        }
        false
    }

    pub(super) fn apply_benchmark_picker(&mut self) {
        let Some(picker) = self.benchmark_picker.clone() else {
            return;
        };
        let Some(item) = picker.selected() else {
            return;
        };
        let mut config = self.benchmark_config.clone().unwrap_or_default();
        let before = config.overrides.clone();
        match &item.security {
            Some(benchmark) => {
                if *benchmark == picker.subject {
                    self.publish_status(
                        UiMessageSeverity::Error,
                        UiMessageSource::System,
                        "A symbol cannot use itself as benchmark".into(),
                    );
                    return;
                }
                if !crate::etf_manifest::approved_etf_manifest().contains(benchmark) {
                    self.publish_status(
                        UiMessageSeverity::Error,
                        UiMessageSource::System,
                        "Selected benchmark is not supported".into(),
                    );
                    return;
                }
                config.set_override(picker.subject.clone(), benchmark.clone());
            }
            None => config.clear_override(&picker.subject),
        }
        let raw: std::collections::BTreeMap<_, _> = config
            .overrides
            .iter()
            .map(|(k, v)| (k.clone(), crate::api::helpers::format_symbol(v)))
            .collect();
        if let Err(error) = crate::config::rs_benchmark_persistence::save(
            &crate::config::rs_benchmark_persistence::resolve_path(),
            &raw,
        ) {
            self.publish_status(
                UiMessageSeverity::Error,
                UiMessageSource::System,
                format!("Unable to save benchmark assignment: {error}"),
            );
            config.overrides = before;
            return;
        }
        self.benchmark_config = Some(config);
        crate::tui::diagnostics::emit(
            "picker_apply",
            Some(format!(
                "subject={} old={:?} new={:?}",
                crate::api::helpers::format_symbol(&picker.subject),
                before.get(&crate::tui::relative_strength::security_key(
                    &picker.subject
                )),
                item.security
                    .as_ref()
                    .map(crate::api::helpers::format_symbol)
            )),
        );
        self.benchmark_assignment_generation =
            self.benchmark_assignment_generation.wrapping_add(1).max(1);
        self.last_ensure_rs_payload_hash = None;
        // Invalidate only the reassigned subject's derived RS state. Benchmark
        // history inputs are shared and remain reusable for unrelated subjects.
        self.relative_strength.invalidate_subject(&picker.subject);
        self.close_benchmark_picker();
        self.revalidate_benchmark_config();
        self.restart_live_updates_for_current_model();
        let message = match &item.security {
            Some(benchmark) => format!(
                "{} benchmark set to {}",
                crate::api::helpers::format_symbol(&picker.subject),
                crate::api::helpers::format_symbol(benchmark)
            ),
            None => format!(
                "{} now uses default benchmark",
                crate::api::helpers::format_symbol(&picker.subject)
            ),
        };
        self.publish_status(UiMessageSeverity::Info, UiMessageSource::System, message);
    }
}
