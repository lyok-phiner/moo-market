use std::collections::BTreeMap;

use moo::{CandleDataStatus, CanonicalCandle, CanonicalCandleSnapshot, Security};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CandleClientStatus {
    Loading,
    Ready,
    Stale,
    Error,
}

impl From<CandleDataStatus> for CandleClientStatus {
    fn from(value: CandleDataStatus) -> Self {
        match value {
            CandleDataStatus::Loading => Self::Loading,
            CandleDataStatus::Ready => Self::Ready,
            CandleDataStatus::Stale => Self::Stale,
            CandleDataStatus::Error => Self::Error,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CandleClientState {
    pub(crate) symbol: Security,
    pub(crate) session: String,
    pub(crate) generation: u64,
    pub(crate) revision: u64,
    pub(crate) status: CandleClientStatus,
    pub(crate) candles: BTreeMap<u16, CanonicalCandle>,
    pub(crate) blank_minutes: BTreeMap<u16, ()>,
}

impl CandleClientState {
    pub(crate) fn from_snapshot(snapshot: CanonicalCandleSnapshot) -> Self {
        Self {
            symbol: snapshot.symbol,
            session: snapshot.session,
            generation: snapshot.generation,
            revision: snapshot.revision,
            status: snapshot.status.into(),
            candles: snapshot
                .candles
                .into_iter()
                .map(|candle| (candle.minute.value(), candle))
                .collect(),
            blank_minutes: snapshot
                .blank_minutes
                .into_iter()
                .map(|minute| (minute, ()))
                .collect(),
        }
    }

    pub(crate) fn replace_snapshot(&mut self, snapshot: CanonicalCandleSnapshot) -> bool {
        if snapshot.generation == 0
            || snapshot.symbol != self.symbol
            || snapshot.generation < self.generation
            || (snapshot.generation == self.generation && snapshot.session < self.session)
            || (snapshot.generation == self.generation
                && snapshot.session == self.session
                && snapshot.revision <= self.revision)
        {
            return false;
        }
        *self = Self::from_snapshot(snapshot);
        true
    }

    pub(crate) fn upsert_snapshot(&mut self, snapshot: CanonicalCandleSnapshot) -> bool {
        if snapshot.generation == 0
            || snapshot.symbol != self.symbol
            || snapshot.session != self.session
            || snapshot.generation != self.generation
            || snapshot.revision <= self.revision
        {
            return false;
        }
        self.candles = snapshot
            .candles
            .into_iter()
            .map(|candle| (candle.minute.value(), candle))
            .collect();
        self.blank_minutes = snapshot
            .blank_minutes
            .into_iter()
            .map(|minute| (minute, ()))
            .collect();
        self.revision = snapshot.revision;
        self.status = snapshot.status.into();
        true
    }

    pub(crate) fn native_candles(&self) -> Vec<CanonicalCandle> {
        self.candles.values().cloned().collect()
    }
}
