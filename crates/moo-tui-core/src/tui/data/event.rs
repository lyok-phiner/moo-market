use moo::{
    CanonicalCandleSnapshot, CanonicalCandleUpdate, CanonicalFormingBar, CanonicalMinuteSeriesMeta,
    Security, TimelineDatasetKey,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TimelineStatusInput {
    Loading,
    Ready,
    ReadyEmpty,
    Stale,
    Resyncing,
    Unavailable,
    Error,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TimelinePointInput {
    pub(crate) timestamp: String,
    pub(crate) price: f64,
    pub(crate) average_price: Option<f64>,
    pub(crate) volume: Option<i64>,
    pub(crate) turnover: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TimelineSnapshotInput {
    pub(crate) key: TimelineDatasetKey,
    pub(crate) canonical: Option<CanonicalMinuteSeriesMeta>,
    pub(crate) forming_bar: Option<CanonicalFormingBar>,
    pub(crate) completed_bars: Vec<moo::CanonicalOhlcvBar>,
    pub(crate) symbol: Security,
    pub(crate) display_name: String,
    pub(crate) trading_date: String,
    pub(crate) timezone: String,
    pub(crate) session_open: String,
    pub(crate) session_close: String,
    pub(crate) session_minutes: u16,
    pub(crate) previous_close: Option<f64>,
    pub(crate) points: Vec<TimelinePointInput>,
    pub(crate) status: TimelineStatusInput,
    pub(crate) generation: u64,
    pub(crate) revision: u64,
    pub(crate) completed_revision: u64,
    pub(crate) live_revision: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TimelineResetInput {
    pub(crate) generation: u64,
    pub(crate) revision: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TimelineKeySnapshotInput {
    pub(crate) key: TimelineDatasetKey,
    pub(crate) snapshot: TimelineSnapshotInput,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum TuiDataEvent {
    SelectSymbol(Security),
    TimelineKeySnapshot(TimelineKeySnapshotInput),
    TimelineKeyReplacement(TimelineKeySnapshotInput),
    TimelineKeyStatus {
        key: TimelineDatasetKey,
        status: TimelineStatusInput,
        generation: u64,
        revision: Option<u64>,
    },
    TimelineKeyResetRequired {
        key: TimelineDatasetKey,
        reset: TimelineResetInput,
    },
    CandleSnapshot(CanonicalCandleSnapshot),
    CandleUpdate(CanonicalCandleUpdate),
    CandleRelease {
        symbol: Security,
        generation: u64,
    },
    IpcConnected {
        client_generation: u64,
    },
    IpcDisconnected,
}
