use super::App;
use crate::tui::model::{build_group_picker, GroupPickerState};

impl App {
    pub(crate) fn input_trace_enabled(&self) -> bool {
        std::env::var_os("MOO_INPUT_TRACE").is_some()
    }

    pub(crate) fn input_trace_selected_symbol(&self) -> String {
        self.current_model()
            .and_then(|model| model.rows.get(self.selected()))
            .map(|row| moo::api::helpers::format_symbol(&row.security))
            .unwrap_or_else(|| "<none>".into())
    }

    pub(crate) fn input_trace_modal_state(&self) -> &'static str {
        if self.benchmark_picker_open() {
            "benchmark_picker"
        } else if self.picker_open() {
            "group_picker"
        } else if self.manual_add_open() {
            "manual_add"
        } else if self.show_help {
            "help"
        } else {
            "none"
        }
    }

    fn trace_benchmark_event(
        &self,
        event: &str,
        symbol: &str,
        requested: &str,
        effective: &str,
        override_value: Option<&str>,
        worker_id: Option<&str>,
    ) {
        tracing::info!(
            target: "rs_benchmark_transaction",
            event,
            selected_symbol = symbol,
            requested_benchmark = requested,
            default_benchmark = %self.rs_policy.default.as_str(),
            symbol_override = override_value.unwrap_or("<none>"),
            effective_benchmark = effective,
            policy_generation = self.rs_policy_generation,
            worker_id = worker_id.unwrap_or("<none>"),
            "benchmark picker event"
        );
    }

    pub(super) fn apply_rs_rebind_result(
        &mut self,
        result: Result<moo::app::runtime::rs_hydration_batch::SymbolRsRebindCandidate, String>,
    ) -> bool {
        let completion_symbol = result
            .as_ref()
            .ok()
            .map(|candidate| candidate.symbol.as_str().to_string())
            .unwrap_or_else(|| "<unknown>".into());
        tracing::info!(
            target: "rs_benchmark_transaction",
            event = "SYMBOL_REBIND_COMPLETION_ENTER",
            selected_symbol = %completion_symbol,
            "selected-symbol rebind completion entered"
        );
        let outcome = self.apply_rs_rebind_result_inner(result);
        tracing::info!(
            target: "rs_benchmark_transaction",
            event = "SYMBOL_REBIND_COMPLETION_EXIT",
            selected_symbol = %completion_symbol,
            outcome,
            "selected-symbol rebind completion exited"
        );
        outcome
    }

    fn apply_rs_rebind_result_inner(
        &mut self,
        result: Result<moo::app::runtime::rs_hydration_batch::SymbolRsRebindCandidate, String>,
    ) -> bool {
        let candidate = match result {
            Ok(candidate) => candidate,
            Err(error) => {
                tracing::warn!(
                    target: "rs_benchmark_transaction",
                    event = "SYMBOL_REBIND_RESULT_REJECTED",
                    reason = "CandidateInvalid",
                    error = %error,
                    "selected-symbol rebind worker returned an error"
                );
                return false;
            }
        };
        self.trace_benchmark_event(
            "SYMBOL_REBIND_RESULT_RECEIVED",
            candidate.symbol.as_str(),
            candidate.target_benchmark.as_str(),
            candidate.target_benchmark.as_str(),
            candidate
                .policy_after
                .symbol_overrides
                .get(&candidate.symbol)
                .map(|id| id.as_str()),
            Some("selected-symbol"),
        );
        let semantic_before = self.semantic_settings_for_rebind();
        if self
            .persist_symbol_rebind_policy(&candidate.symbol, &candidate.policy_after)
            .is_err()
        {
            tracing::warn!(
                target: "rs_benchmark_transaction",
                event = "SEMANTIC_SETTINGS_WRITE_REJECTED",
                selected_symbol = %candidate.symbol,
                requested_benchmark = %candidate.target_benchmark.as_str(),
                reason = "Other(PersistenceWriteFailed)",
                "semantic settings write failed before runtime commit"
            );
            return false;
        }
        let current_pair = self
            .rs_runtime
            .tracked_benchmark(&candidate.symbol)
            .map(|benchmark| benchmark.as_str().to_string())
            .unwrap_or_else(|| "<none>".into());
        let candidate_validation_reasons = candidate.validation_failure_reasons();
        let candidate_valid = candidate_validation_reasons.is_empty();
        let current_policy_generation = self.rs_policy_generation;
        let current_store_revision = self.rs_runtime.store_revision();
        tracing::info!(
            target: "rs_benchmark_transaction",
            event = "RUNTIME_COMMIT_ATTEMPT",
            selected_symbol = %candidate.symbol,
            old_benchmark = %candidate.old_benchmark.as_str(),
            target_benchmark = %candidate.target_benchmark.as_str(),
            expected_policy_generation = candidate.expected_policy_generation,
            current_policy_generation,
            expected_store_revision = candidate.expected_store_revision,
            current_store_revision,
            expected_runtime_pair = %candidate.old_benchmark.as_str(),
            current_runtime_pair = %current_pair,
            candidate_validation = candidate_valid,
            candidate_validation_reasons = ?candidate_validation_reasons,
            target_dependency_acquired = candidate.ownership_acquired,
            "selected-symbol runtime commit attempt"
        );
        let commit_reason = |error: &str| -> &'static str {
            if error.contains("policy generation") {
                "PolicyGenerationMismatch"
            } else if error.contains("store revision") {
                "StoreRevisionMismatch"
            } else if error.contains("installed RS benchmark") {
                "OldPairMismatch"
            } else if error.contains("invalid RS rebind candidate") {
                "CandidateInvalid"
            } else if error.contains("dependency") {
                "DependencyUnavailable"
            } else {
                "Other"
            }
        };
        #[cfg(test)]
        if self.rs_inject_commit_failure {
            self.rs_runtime
                .inject_rebind_failure(moo::app::runtime::pipeline::RebindFailurePoint::TargetPair);
        }
        let commit_result = self
            .rs_runtime
            .commit_symbol_rs_rebind(&candidate, self.rs_policy_generation);
        if commit_result.is_ok() {
            tracing::info!(
                target: "rs_benchmark_transaction",
                event = "RUNTIME_COMMIT_ACCEPTED",
                selected_symbol = %candidate.symbol,
                old_benchmark = %candidate.old_benchmark.as_str(),
                target_benchmark = %candidate.target_benchmark.as_str(),
                current_store_revision = self.rs_runtime.store_revision(),
                "selected-symbol runtime commit accepted"
            );
            self.rs_policy = candidate.policy_after;
            self.rs_policy_generation = candidate.expected_policy_generation;
            self.trace_benchmark_event(
                "RUNTIME_REBIND_COMMIT",
                candidate.symbol.as_str(),
                candidate.target_benchmark.as_str(),
                self.rs_policy
                    .resolve_benchmark_for(&candidate.symbol)
                    .as_str(),
                self.rs_policy
                    .symbol_overrides
                    .get(&candidate.symbol)
                    .map(|id| id.as_str()),
                Some("selected-symbol"),
            );
            self.trace_benchmark_event(
                "ACTIVE_POLICY_AFTER_COMMIT",
                candidate.symbol.as_str(),
                candidate.target_benchmark.as_str(),
                self.rs_policy
                    .resolve_benchmark_for(&candidate.symbol)
                    .as_str(),
                self.rs_policy
                    .symbol_overrides
                    .get(&candidate.symbol)
                    .map(|id| id.as_str()),
                Some("selected-symbol"),
            );
            tracing::info!(
                target: "rs_benchmark_transaction",
                event = "EFFECTIVE_BENCHMARK_AFTER_COMMIT",
                selected_symbol = %candidate.symbol,
                default_benchmark = %self.rs_policy.default.as_str(),
                symbol_override = self.rs_policy.symbol_overrides.get(&candidate.symbol).map(|id| id.as_str()).unwrap_or("<none>"),
                effective_benchmark = %self.rs_policy.resolve_benchmark_for(&candidate.symbol).as_str(),
                runtime_pair = ?self.rs_runtime.tracked_benchmark(&candidate.symbol).map(|benchmark| (candidate.symbol.clone(), benchmark)),
                policy_generation = self.rs_policy_generation,
                "effective selected-symbol benchmark after commit"
            );
            self.rs_render_cache
                .borrow_mut()
                .clear_symbol(&moo::Security::new(
                    moo::Market::Us,
                    candidate.symbol.as_str().split_once('.').unwrap().1,
                ));
            true
        } else {
            let error = commit_result
                .err()
                .unwrap_or_else(|| "unknown runtime commit failure".into());
            tracing::warn!(
                target: "rs_benchmark_transaction",
                event = "RUNTIME_COMMIT_REJECTED",
                selected_symbol = %candidate.symbol,
                old_benchmark = %candidate.old_benchmark.as_str(),
                target_benchmark = %candidate.target_benchmark.as_str(),
                reason = commit_reason(&error),
                error = %error,
                "selected-symbol runtime commit rejected"
            );
            let path = moo::resolve_semantic_settings_path();
            let absolute_path = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
            let before_state = moo::load_semantic_settings(&path).unwrap_or_default();
            tracing::warn!(
                target: "rs_benchmark_transaction",
                event = "SEMANTIC_SETTINGS_ROLLBACK_BEGIN",
                path = %absolute_path.display(),
                before_symbol_benchmarks = ?before_state.relative_strength.as_ref().map(|rs| &rs.symbol_benchmarks),
                after_symbol_benchmarks = ?semantic_before.relative_strength.as_ref().map(|rs| &rs.symbol_benchmarks),
                "semantic settings rollback started"
            );
            let rollback_result = self.restore_semantic_settings(&semantic_before);
            let after_state = moo::load_semantic_settings(&path).unwrap_or_default();
            tracing::info!(
                target: "rs_benchmark_transaction",
                event = "SEMANTIC_SETTINGS_ROLLBACK_COMPLETE",
                path = %absolute_path.display(),
                before_symbol_benchmarks = ?before_state.relative_strength.as_ref().map(|rs| &rs.symbol_benchmarks),
                after_symbol_benchmarks = ?after_state.relative_strength.as_ref().map(|rs| &rs.symbol_benchmarks),
                success = rollback_result.is_ok(),
                "semantic settings rollback completed"
            );
            if let Err(error) = rollback_result {
                self.rs_policy_inconsistent = true;
                self.publish_status(
                    super::UiMessageSeverity::Error,
                    super::UiMessageSource::System,
                    format!("RS benchmark policy inconsistent; restart required ({error})"),
                );
            }
            false
        }
    }

    pub(super) fn semantic_settings_for_rebind(&self) -> moo::SemanticUserSettings {
        moo::load_semantic_settings(&moo::resolve_semantic_settings_path()).unwrap_or_default()
    }

    pub(super) fn restore_semantic_settings(
        &self,
        previous: &moo::SemanticUserSettings,
    ) -> Result<(), String> {
        #[cfg(test)]
        if self.rs_inject_rollback_failure {
            return Err("injected semantic rollback failure".into());
        }
        moo::save_semantic_settings(&moo::resolve_semantic_settings_path(), previous)
    }

    pub(super) fn persist_symbol_rebind_policy(
        &self,
        symbol: &moo_domain::Symbol,
        policy: &moo_domain::RsBenchmarkPolicy,
    ) -> Result<moo::SemanticUserSettings, String> {
        let path = moo::resolve_semantic_settings_path();
        tracing::info!(target: "rs_benchmark_transaction", event = "SEMANTIC_SETTINGS_PATH", path = %std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone()).display(), "semantic settings path");
        #[cfg(test)]
        if self.rs_inject_persistence_failure {
            return Err("injected semantic persistence failure".into());
        }
        let previous = moo::load_semantic_settings(&path)?;
        let mut next = previous.clone();
        next.version = moo::config::CURRENT_SEMANTIC_SETTINGS_VERSION;
        next.rs_benchmark = None;
        let rs = next.relative_strength.get_or_insert_with(Default::default);
        rs.default_benchmark = Some(policy.default.as_str().to_string());
        rs.symbol_benchmarks.remove(symbol.as_str());
        if let Some(benchmark) = policy.symbol_overrides.get(symbol) {
            if *benchmark != policy.default {
                rs.symbol_benchmarks
                    .insert(symbol.as_str().to_string(), benchmark.as_str().to_string());
            }
        }
        moo::save_semantic_settings(&path, &next)?;
        self.trace_benchmark_event(
            "SEMANTIC_SETTINGS_WRITE",
            symbol.as_str(),
            policy
                .symbol_overrides
                .get(symbol)
                .map(|id| id.as_str())
                .unwrap_or(policy.default.as_str()),
            policy.resolve_benchmark_for(symbol).as_str(),
            policy.symbol_overrides.get(symbol).map(|id| id.as_str()),
            Some("selected-symbol"),
        );
        Ok(previous)
    }

    pub(super) fn commit_symbol_benchmark_change(
        &mut self,
        symbol: moo_domain::Symbol,
        id: Option<moo_domain::BenchmarkId>,
    ) {
        if self.rs_policy_inconsistent {
            self.publish_status(
                super::UiMessageSeverity::Error,
                super::UiMessageSource::System,
                "RS benchmark changes blocked until restart/recovery".into(),
            );
            return;
        }
        let old = self.rs_policy.resolve_benchmark_for(&symbol);
        let new_effective = id.clone().unwrap_or_else(|| self.rs_policy.default.clone());
        self.trace_benchmark_event(
            "BENCHMARK_CONFIRM_HANDLER_ENTER",
            symbol.as_str(),
            new_effective.as_str(),
            old.as_str(),
            self.rs_policy
                .symbol_overrides
                .get(&symbol)
                .map(|id| id.as_str()),
            None,
        );
        if old == new_effective {
            let mut policy = self.rs_policy.clone();
            policy.symbol_overrides.remove(&symbol);
            if let Ok(previous) = self.persist_symbol_rebind_policy(&symbol, &policy) {
                let _ = previous;
            }
            return;
        }
        // Candidate-first: construct a proposed policy locally. Active state
        // and active generation remain unchanged until candidate success.
        let mut proposed_policy = self.rs_policy.clone();
        match id.clone() {
            Some(id) if id == proposed_policy.default => {
                proposed_policy.symbol_overrides.remove(&symbol);
            }
            Some(id) => {
                proposed_policy.symbol_overrides.insert(symbol.clone(), id);
            }
            None => {
                proposed_policy.symbol_overrides.remove(&symbol);
            }
        }
        let proposed_generation = self.rs_policy_generation.wrapping_add(1).max(1);
        let expected_store_revision = self.rs_runtime.store_revision();
        self.trace_benchmark_event(
            "PROPOSED_POLICY_CREATED",
            symbol.as_str(),
            new_effective.as_str(),
            proposed_policy.resolve_benchmark_for(&symbol).as_str(),
            proposed_policy
                .symbol_overrides
                .get(&symbol)
                .map(|id| id.as_str()),
            Some("selected-symbol"),
        );
        self.rs_hydration_generation = self.rs_hydration_generation.wrapping_add(1).max(1);
        self.startup_worker_is_rs_only = true;
        #[cfg(test)]
        {
            self.rs_static_counters.selected_computes += 1;
        }
        self.trace_benchmark_event(
            "SYMBOL_REBIND_WORKER_STARTED",
            symbol.as_str(),
            new_effective.as_str(),
            proposed_policy.resolve_benchmark_for(&symbol).as_str(),
            proposed_policy
                .symbol_overrides
                .get(&symbol)
                .map(|id| id.as_str()),
            Some("selected-symbol"),
        );
        self.startup_worker = Some(crate::tui::startup::StartupWorker::start_symbol_rs_only(
            self.rs_hydration_generation,
            self.client.clone(),
            moo::Security::new(moo::Market::Us, symbol.as_str().split_once('.').unwrap().1),
            self.request_timeout,
            proposed_policy,
            proposed_generation,
            old,
            expected_store_revision,
        ));
        self.publish_status(
            super::UiMessageSeverity::Info,
            super::UiMessageSource::System,
            format!(
                "RS benchmark for {} changed to {}",
                symbol.as_str(),
                new_effective.as_str()
            ),
        );
    }

    #[allow(dead_code)]
    pub(super) fn commit_benchmark_change(&mut self, id: moo_domain::BenchmarkId) {
        if id == self.rs_policy.default {
            return;
        }
        let mut semantic =
            moo::load_semantic_settings(&moo::resolve_semantic_settings_path()).unwrap_or_default();
        semantic.version = moo::config::CURRENT_SEMANTIC_SETTINGS_VERSION;
        semantic.rs_benchmark = None;
        semantic
            .relative_strength
            .get_or_insert_with(Default::default)
            .default_benchmark = Some(id.as_str().to_string());
        if moo::save_semantic_settings(&moo::resolve_semantic_settings_path(), &semantic).is_err() {
            return;
        }
        self.rs_policy.default = id;
        let securities = self
            .current_model()
            .map(|m| m.rows.iter().map(|r| r.security.clone()).collect())
            .unwrap_or_default();
        self.rs_policy_generation = self.rs_policy_generation.wrapping_add(1).max(1);
        self.rs_runtime =
            moo::app::runtime::pipeline::RSPipelineRuntime::with_policy(self.rs_policy.clone());
        self.rs_benchmark_symbols.clear();
        self.rs_benchmark_missing.clear();
        self.rs_render_cache.borrow_mut().clear();
        self.init_rs_pipeline();
        self.rs_hydration_generation = self.rs_hydration_generation.wrapping_add(1).max(1);
        self.startup_worker_is_rs_only = true;
        self.startup_worker = Some(crate::tui::startup::StartupWorker::start_rs_only(
            self.rs_hydration_generation,
            self.client.clone(),
            securities,
            self.request_timeout,
            self.rs_policy.clone(),
            self.rs_policy_generation,
        ));
    }

    pub fn picker_open(&self) -> bool {
        self.group_picker.as_ref().map(|p| p.open).unwrap_or(false)
    }

    pub fn benchmark_picker_open(&self) -> bool {
        self.benchmark_picker.as_ref().is_some_and(|p| p.open)
    }

    pub fn benchmark_picker_state(&self) -> Option<&crate::tui::model::BenchmarkPickerState> {
        self.benchmark_picker.as_ref()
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
            .and_then(|item| (!item.group_name.is_empty()).then(|| item.group_name.clone()))
    }

    pub(super) fn open_benchmark_picker(&mut self) {
        // P242: the benchmark picker targets the ACTIVE chart slot, mirroring
        // the proven symbol-picker pattern. The slot and its bound symbol are
        // captured here and remain immutable for the picker lifetime.
        let target_slot = self.chart_view.active();
        let Some(symbol) = self.chart_view.security(target_slot).cloned().or_else(|| {
            self.current_model()
                .and_then(|m| m.rows.get(self.selected()).map(|r| r.security.clone()))
        }) else {
            self.publish_status(
                super::UiMessageSeverity::Info,
                super::UiMessageSource::System,
                "No symbol bound to the active chart slot".into(),
            );
            return;
        };
        let subject =
            moo_domain::Symbol::parse_qualified(moo::api::helpers::format_symbol(&symbol))
                .expect("canonical selected symbol");
        let effective = self.rs_policy.resolve_benchmark_for(&subject);
        self.benchmark_picker = Some(crate::tui::model::build_benchmark_picker(
            subject.as_str(),
            effective.as_str(),
            self.rs_policy.default.as_str(),
            target_slot,
        ));
        self.trace_benchmark_event(
            "BENCHMARK_PICKER_OPEN",
            subject.as_str(),
            effective.as_str(),
            effective.as_str(),
            self.rs_policy
                .symbol_overrides
                .get(&subject)
                .map(|id| id.as_str()),
            None,
        );
        self.trace_benchmark_event(
            "PICKER_STATUS_REBUILD",
            subject.as_str(),
            effective.as_str(),
            effective.as_str(),
            self.rs_policy
                .symbol_overrides
                .get(&subject)
                .map(|id| id.as_str()),
            None,
        );
    }

    pub(super) fn close_benchmark_picker(&mut self) {
        let was_open = self.benchmark_picker_open();
        if let Some(picker) = &mut self.benchmark_picker {
            picker.open = false;
        }
        if was_open {
            tracing::info!(
                target: "tui_render_trace",
                event = "BENCHMARK_OVERLAY_CLOSED",
                close_path = "cancel",
                "benchmark overlay state closed"
            );
        }
    }

    pub(super) fn move_benchmark_picker(&mut self, delta: isize) {
        let selection = if let Some(picker) = &mut self.benchmark_picker {
            let len = picker.items.len();
            if len == 0 {
                None
            } else {
                picker.selected_index = if delta < 0 {
                    picker.selected_index.saturating_sub(delta.unsigned_abs())
                } else {
                    picker
                        .selected_index
                        .saturating_add(delta as usize)
                        .min(len - 1)
                };
                picker
                    .items
                    .get(picker.selected_index)
                    .map(|item| (picker.symbol.clone(), item.benchmark.clone()))
            }
        } else {
            None
        };
        if let Some((symbol, benchmark)) = selection {
            self.trace_benchmark_event(
                "BENCHMARK_PICKER_SELECTION",
                &symbol,
                &benchmark,
                &benchmark,
                None,
                None,
            );
        }
    }

    pub(super) fn apply_benchmark_picker(&mut self) {
        let Some(picker) = self.benchmark_picker.take() else {
            return;
        };
        let Some(item) = picker.items.get(picker.selected_index) else {
            return;
        };
        let Ok(id) = moo_domain::BenchmarkId::parse(&item.benchmark) else {
            return;
        };
        let Some(symbol) = moo_domain::Symbol::parse_qualified(&picker.symbol).ok() else {
            return;
        };
        let id = if item.label.starts_with("Use default") {
            None
        } else {
            Some(id)
        };
        tracing::info!(
            target: "tui_render_trace",
            event = "BENCHMARK_OVERLAY_CLOSED",
            close_path = "apply",
            "benchmark overlay state closed"
        );
        let requested = id
            .as_ref()
            .map(|value| value.as_str())
            .unwrap_or(self.rs_policy.default.as_str());
        self.trace_benchmark_event(
            "BENCHMARK_PICKER_CONFIRM",
            symbol.as_str(),
            requested,
            self.rs_policy.resolve_benchmark_for(&symbol).as_str(),
            self.rs_policy
                .symbol_overrides
                .get(&symbol)
                .map(|value| value.as_str()),
            None,
        );
        self.commit_symbol_benchmark_change(symbol, id);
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
                .position(|item| item.group_name == *current);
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
            self.visible_group_scroll_offset = 0;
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
        self.reconcile_group_scroll();
    }

    fn reconcile_group_scroll(&mut self) {
        let len = self.visible_group_items().len();
        if len == 0 {
            self.visible_group_scroll_offset = 0;
            return;
        }
        self.visible_group_scroll_offset = self.visible_group_scroll_offset.min(len - 1);
        if self.visible_group_index < self.visible_group_scroll_offset {
            self.visible_group_scroll_offset = self.visible_group_index;
        }
        let viewport = self.visible_group_viewport_width.get().max(1);
        while self.visible_group_scroll_offset < self.visible_group_index
            && self.tab_width_between(self.visible_group_scroll_offset, self.visible_group_index)
                > viewport
        {
            self.visible_group_scroll_offset += 1;
        }
    }

    fn tab_width_between(&self, start: usize, end: usize) -> usize {
        self.visible_group_items()[start..=end]
            .iter()
            .map(|item| item.label.chars().count().saturating_add(3))
            .sum()
    }

    pub(super) fn reconcile_group_list_after_refresh(&mut self) {
        let len = self.visible_group_items().len();
        if len == 0 {
            self.visible_group_index = 0;
            self.visible_group_scroll_offset = 0;
            return;
        }
        self.visible_group_index = self.visible_group_index.min(len - 1);
        self.reconcile_group_scroll();
    }

    pub(super) fn activate_visible_group(&mut self) {
        let group = self
            .visible_group_items()
            .get(self.visible_group_index)
            .map(|item| item.group_name.clone());
        self.group_activation_error = None;
        if let Some(generation) = self.group_activation_inflight.get(&group).copied() {
            self.group_activation_generation = generation;
            self.current_group = group.clone();
            self.group_activation_pending =
                Some(crate::tui::group_activation::PendingGroupActivation {
                    generation,
                    group_name: group,
                    started_at: std::time::Instant::now(),
                });
            return;
        }
        self.group_activation_generation = self.group_activation_generation.wrapping_add(1).max(1);
        let pending = crate::tui::group_activation::PendingGroupActivation {
            generation: self.group_activation_generation,
            group_name: group.clone(),
            started_at: std::time::Instant::now(),
        };
        if self
            .group_activation_worker
            .dispatch(self.client.socket_path().to_string(), pending.clone())
        {
            self.group_activation_inflight
                .insert(group.clone(), pending.generation);
            self.current_group = group.clone();
            self.group_activation_pending = Some(pending);
            tracing::debug!(
                group_activation_generation = self.group_activation_generation,
                group_name = ?group,
                "Watchlist group activation dispatched"
            );
        }
    }

    pub(super) fn drain_group_activation(&mut self) -> bool {
        let mut changed = false;
        while let Ok(response) = self.group_activation_worker.try_recv() {
            if self.group_activation_inflight.get(&response.group_name)
                == Some(&response.generation)
            {
                self.group_activation_inflight.remove(&response.group_name);
            }
            if !self.group_activation_response_is_current(
                response.generation,
                response.group_name.as_deref(),
            ) {
                tracing::debug!(
                    response_generation = response.generation,
                    current_generation = self.group_activation_generation,
                    group_name = ?response.group_name,
                    "discarded stale Watchlist group activation"
                );
                continue;
            }
            let pending = self
                .group_activation_pending
                .take()
                .expect("checked pending");
            let elapsed = pending.started_at.elapsed();
            match response.result {
                Ok(view) => self.apply_group_activation_view(view, response.group_name.clone()),
                Err(message) => {
                    self.group_activation_error = Some(message.clone());
                    self.apply_group_activation_error(message);
                }
            }
            tracing::debug!(
                group_activation_generation = response.generation,
                group_name = ?response.group_name,
                total_latency_ms = elapsed.as_millis(),
                "Watchlist group activation applied"
            );
            changed = true;
        }
        changed
    }

    pub(super) fn group_activation_response_is_current(
        &self,
        generation: u64,
        group_name: Option<&str>,
    ) -> bool {
        generation == self.group_activation_generation
            && self
                .group_activation_pending
                .as_ref()
                .is_some_and(|pending| pending.group_name.as_deref() == group_name)
    }

    pub fn group_activation_error(&self) -> Option<&str> {
        self.group_activation_error.as_deref()
    }

    pub fn group_activation_pending_label(&self) -> Option<&str> {
        self.group_activation_pending
            .as_ref()
            .and_then(|pending| pending.group_name.as_deref())
    }
}
