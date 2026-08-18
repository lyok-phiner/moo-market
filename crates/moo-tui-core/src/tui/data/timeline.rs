use super::event::{TimelinePointInput, TimelineSnapshotInput, TimelineStatusInput};
use moo::{CanonicalMinuteSeriesMeta, Security, TimelineDatasetKey};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TimelineClientStatus {
    Idle,
    Loading,
    Ready,
    ReadyEmpty,
    Stale,
    Resyncing,
    Unavailable,
    Error,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TimelinePoint {
    pub(crate) timestamp: String,
    pub(crate) price: f64,
    pub(crate) average_price: Option<f64>,
    pub(crate) volume: Option<i64>,
    pub(crate) turnover: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TimelineSnapshot {
    pub(crate) symbol: Security,
    pub(crate) canonical: Option<CanonicalMinuteSeriesMeta>,
    pub(crate) forming_bar: Option<moo::CanonicalFormingBar>,
    pub(crate) display_name: String,
    pub(crate) trading_date: String,
    pub(crate) timezone: String,
    pub(crate) session_open: String,
    pub(crate) session_close: String,
    pub(crate) session_minutes: u16,
    pub(crate) previous_close: Option<f64>,
    pub(crate) points: Vec<TimelinePoint>,
    pub(crate) completed_bars: Vec<moo::CanonicalOhlcvBar>,
    pub(crate) status: TimelineClientStatus,
    pub(crate) generation: u64,
    pub(crate) revision: u64,
    pub(crate) completed_revision: u64,
    pub(crate) live_revision: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TimelineClientState {
    pub(crate) active_key: Option<TimelineDatasetKey>,
    pub(crate) canonical: Option<CanonicalMinuteSeriesMeta>,
    pub(crate) forming_bar: Option<moo::CanonicalFormingBar>,
    pub(crate) observed_symbol: Option<Security>,
    pub(crate) client_generation: u64,
    pub(crate) status: TimelineClientStatus,
    pub(crate) snapshot: Option<TimelineSnapshot>,
    pub(crate) last_generation: Option<u64>,
    pub(crate) last_revision: Option<u64>,
}

impl Default for TimelineClientState {
    fn default() -> Self {
        Self {
            active_key: None,
            canonical: None,
            forming_bar: None,
            observed_symbol: None,
            client_generation: 0,
            status: TimelineClientStatus::Idle,
            snapshot: None,
            last_generation: None,
            last_revision: None,
        }
    }
}

impl TimelineClientState {
    pub(crate) fn select_symbol(&mut self, symbol: Security) {
        if self.observed_symbol.as_ref() == Some(&symbol) {
            return;
        }
        self.observed_symbol = Some(symbol);
        self.status = TimelineClientStatus::Loading;
        self.snapshot = None;
        self.canonical = None;
        self.forming_bar = None;
        self.last_generation = None;
        self.last_revision = None;
    }

    pub(crate) fn apply_snapshot(&mut self, input: TimelineSnapshotInput) -> bool {
        let key = input.key.clone();
        let canonical = input.canonical.clone();
        let forming_bar = input.forming_bar.clone();
        let completed_bars = input.completed_bars.clone();
        let generation_before = self.last_generation;
        let revision_before = self.last_revision;
        if self.last_generation == Some(input.generation)
            && self.snapshot.as_ref().is_some_and(|snapshot| {
                input.completed_revision < snapshot.completed_revision
                    || (input.completed_revision == snapshot.completed_revision
                        && input.live_revision < snapshot.live_revision)
            })
        {
            return false;
        }
        let point_count_before = self
            .snapshot
            .as_ref()
            .map_or(0, |snapshot| snapshot.points.len());
        if self.observed_symbol.as_ref() != Some(&input.symbol) {
            tracing::warn!(
                target: "timeline_pipeline",
                stage = "snapshot_rejected",
                expected_symbol = ?self.observed_symbol,
                received_symbol = %moo::api::helpers::format_symbol(&input.symbol),
                reason = "symbol_mismatch",
                "TIMELINE_PIPELINE_STAGE"
            );
            moo::timeline_handoff_trace::refresh(
                "STORE_TIMELINE_APPLY",
                "snapshot",
                &key,
                input.generation,
                Some(input.revision),
                input.points.len(),
                input.points.last().map(|point| point.timestamp.as_str()),
                None,
                &[
                    ("outcome", "RejectedSymbolMismatch".into()),
                    ("accepted", "false".into()),
                ],
            );
            return false;
        }
        if self.last_generation.is_some_and(|g| input.generation < g) {
            moo::timeline_handoff_trace::refresh(
                "STORE_TIMELINE_APPLY",
                "snapshot",
                &key,
                input.generation,
                Some(input.revision),
                input.points.len(),
                input.points.last().map(|point| point.timestamp.as_str()),
                None,
                &[
                    ("outcome", "RejectedStaleGeneration".into()),
                    ("accepted", "false".into()),
                ],
            );
            return false;
        }
        if self.last_generation == Some(input.generation) {
            let live_ordering_is_newer = self.snapshot.as_ref().is_some_and(|snapshot| {
                input.completed_revision > snapshot.completed_revision
                    || (input.completed_revision == snapshot.completed_revision
                        && input.live_revision > snapshot.live_revision)
            });
            if !live_ordering_is_newer {
                moo::timeline_handoff_trace::refresh(
                    "STORE_TIMELINE_APPLY",
                    "snapshot",
                    &key,
                    input.generation,
                    Some(input.revision),
                    input.points.len(),
                    input.points.last().map(|point| point.timestamp.as_str()),
                    None,
                    &[
                        ("outcome", "RejectedDuplicateRevision".into()),
                        ("accepted", "false".into()),
                    ],
                );
                return false;
            }
        }
        if self.last_generation.is_some_and(|g| input.generation > g) {
            self.snapshot = None;
        }
        let input_symbol = input.symbol.clone();
        let snapshot = snapshot_from_input(input);
        self.status = snapshot.status;
        let generation_after = snapshot.generation;
        let revision_after = snapshot.revision;
        let point_count_after = snapshot.points.len();
        let latest_timestamp = snapshot.points.last().map(|point| point.timestamp.clone());
        self.last_generation = Some(generation_after);
        self.last_revision = Some(revision_after);
        self.canonical = canonical;
        self.forming_bar = forming_bar;
        if let Some(snapshot) = self.snapshot.as_mut() {
            snapshot.completed_bars = completed_bars;
        }
        self.snapshot = Some(snapshot);
        if moo::timeline_handoff_trace::refresh_enabled() {
            tracing::info!(target: "p077_acceptance", symbol = %moo::api::helpers::format_symbol(&input_symbol), session = %key.requested_trading_date, forming_minute = ?self.forming_bar.as_ref().map(|bar| bar.minute_identity.clone()), completed_revision = self.snapshot.as_ref().map(|snapshot| snapshot.completed_revision), live_revision = self.snapshot.as_ref().map(|snapshot| snapshot.live_revision), "P077_TIMELINESTORE_LIVE");
        }
        moo::timeline_handoff_trace::refresh(
            "STORE_TIMELINE_APPLY",
            "snapshot",
            &key,
            generation_after,
            Some(revision_after),
            point_count_after,
            latest_timestamp.as_deref(),
            None,
            &[
                ("outcome", "AppliedNewRevision".into()),
                ("accepted", "true".into()),
                ("generation_before", format!("{:?}", generation_before)),
                ("revision_before", format!("{:?}", revision_before)),
                ("point_count_before", point_count_before.to_string()),
                ("point_count_after", point_count_after.to_string()),
            ],
        );
        tracing::info!(
            target: "timeline_pipeline",
            stage = "store_snapshot_applied",
            symbol = %moo::api::helpers::format_symbol(&input_symbol),
            points = point_count_after,
            status = ?self.status,
            "TIMELINE_PIPELINE_STAGE"
        );
        true
    }

    pub(crate) fn apply_replacement(&mut self, input: TimelineSnapshotInput) -> bool {
        self.apply_snapshot(input)
    }

    pub(crate) fn apply_status(
        &mut self,
        symbol: Security,
        status: TimelineStatusInput,
        generation: u64,
        revision: Option<u64>,
    ) -> bool {
        if self.observed_symbol.as_ref() != Some(&symbol)
            || self.last_generation.is_some_and(|g| generation < g)
            || (self.last_generation == Some(generation)
                && revision
                    .zip(self.last_revision)
                    .is_some_and(|(r, last)| r <= last))
        {
            return false;
        }
        if self.last_generation.is_some_and(|g| generation > g) {
            self.snapshot = None;
            self.last_revision = None;
        }
        self.last_generation = Some(generation);
        if let Some(revision) = revision {
            self.last_revision = Some(revision);
        }
        self.status = status.into();
        true
    }

    pub(crate) fn reset_required(
        &mut self,
        symbol: Security,
        generation: u64,
        revision: Option<u64>,
    ) {
        if self.observed_symbol.as_ref() != Some(&symbol)
            || self.last_generation.is_some_and(|g| generation < g)
        {
            return;
        }
        self.last_generation = Some(generation);
        if revision.is_some() {
            self.last_revision = revision;
        }
        self.status = TimelineClientStatus::Resyncing;
    }

    pub(crate) fn disconnected(&mut self) {
        self.status = if self.snapshot.is_some() {
            TimelineClientStatus::Stale
        } else {
            TimelineClientStatus::Unavailable
        };
    }

    pub(crate) fn connected(&mut self, generation: u64) {
        self.client_generation = generation;
        if self.snapshot.is_none() && self.observed_symbol.is_some() {
            self.status = TimelineClientStatus::Loading;
        }
    }

    pub(crate) fn select_key(&mut self, key: TimelineDatasetKey) {
        self.active_key = Some(key.clone());
        self.select_symbol(key.symbol.clone());
    }
}

fn snapshot_from_input(input: TimelineSnapshotInput) -> TimelineSnapshot {
    TimelineSnapshot {
        symbol: input.symbol,
        canonical: input.canonical,
        forming_bar: input.forming_bar,
        completed_bars: input.completed_bars,
        display_name: input.display_name,
        trading_date: input.trading_date,
        timezone: input.timezone,
        session_open: input.session_open,
        session_close: input.session_close,
        session_minutes: input.session_minutes,
        previous_close: input.previous_close,
        points: input
            .points
            .into_iter()
            .map(|point: TimelinePointInput| TimelinePoint {
                timestamp: point.timestamp,
                price: point.price,
                average_price: point.average_price,
                volume: point.volume,
                turnover: point.turnover,
            })
            .collect(),
        status: input.status.into(),
        generation: input.generation,
        revision: input.revision,
        completed_revision: input.completed_revision,
        live_revision: input.live_revision,
    }
}

impl From<TimelineStatusInput> for TimelineClientStatus {
    fn from(value: TimelineStatusInput) -> Self {
        match value {
            TimelineStatusInput::Loading => Self::Loading,
            TimelineStatusInput::Ready => Self::Ready,
            TimelineStatusInput::ReadyEmpty => Self::ReadyEmpty,
            TimelineStatusInput::Stale => Self::Stale,
            TimelineStatusInput::Resyncing => Self::Resyncing,
            TimelineStatusInput::Unavailable => Self::Unavailable,
            TimelineStatusInput::Error => Self::Error,
        }
    }
}
