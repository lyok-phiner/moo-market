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
            .and_then(|item| item.group_name.clone());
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
            .map(|pending| pending.group_name.as_deref().unwrap_or("All"))
    }
}
