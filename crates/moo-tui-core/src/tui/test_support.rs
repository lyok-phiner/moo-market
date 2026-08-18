//! Narrow production-boundary facade for root integration tests.
#[cfg(any(test, feature = "integration-test-support"))]
use crate::tui::app::App;
use crate::tui::{
    data::TuiStore, ipc_adapter::timeline::event_to_data_event,
    presentation::timeline::select_timeline_widget,
};
use moo::{IpcEvent, Security, TimelineDatasetKey};

#[cfg(any(test, feature = "integration-test-support"))]
impl App {
    pub fn install_daemon_event_receiver_for_test(
        &mut self,
        generation: u64,
        events: tokio::sync::broadcast::Receiver<IpcEvent>,
    ) {
        self.install_live_updates_from_event_receiver(generation, events);
    }
}

pub struct TuiLiveTimelineHarness {
    store: TuiStore,
}
impl Default for TuiLiveTimelineHarness {
    fn default() -> Self {
        Self::new()
    }
}
impl TuiLiveTimelineHarness {
    pub fn new() -> Self {
        Self {
            store: TuiStore::default(),
        }
    }
    pub fn consume_ipc_event(&mut self, event: IpcEvent) -> bool {
        event_to_data_event(&event).is_some_and(|event| self.store.dispatch(event))
    }
    pub fn snapshot_summary(
        &self,
        key: &TimelineDatasetKey,
    ) -> Option<(Option<moo::CanonicalFormingBar>, u64, u64)> {
        self.store.timeline_snapshot_by_key(key).map(|snapshot| {
            (
                snapshot.forming_bar.clone(),
                snapshot.completed_revision,
                snapshot.live_revision,
            )
        })
    }
    pub fn intraday_summary(&self, symbol: &Security) -> (usize, Option<String>, Option<f64>) {
        let model = select_timeline_widget(&self.store, symbol);
        (
            model.ordered_points.len(),
            model.forming_minute.clone(),
            model.tail_value,
        )
    }
}
