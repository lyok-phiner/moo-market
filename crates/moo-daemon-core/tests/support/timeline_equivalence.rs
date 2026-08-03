use chrono::NaiveDate;
use moo::{
    timeline_normalization::{map_slot, parse_timestamp, TimelineSessionSpec},
    TimelineAggregate, TimelinePointView, TimelineSnapshot, TimelineStatus,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EquivalenceClassification {
    StrictEqual,
    IntendedSemanticCorrection,
    Violation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimelineMismatchKind {
    PointCount,
    Order,
    Slot,
    Timestamp,
    Price,
    Volume,
    Status,
    Generation,
    Revision,
    IpcSnapshot,
    UnexpectedAcceptance,
    UnexpectedRejection,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComparableTimelinePoint {
    pub index: usize,
    pub slot: Option<u16>,
    pub timestamp: String,
    pub price: String,
    pub volume: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimelineMismatch {
    pub kind: TimelineMismatchKind,
    pub index: Option<usize>,
    pub legacy: Option<String>,
    pub migrated: Option<String>,
    pub specification_rule: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimelineEquivalenceResult {
    pub classification: EquivalenceClassification,
    pub mismatches: Vec<TimelineMismatch>,
}

impl TimelineEquivalenceResult {
    pub fn is_strict_equal(&self) -> bool {
        self.classification == EquivalenceClassification::StrictEqual
    }

    pub fn first_mismatch(&self) -> Option<&TimelineMismatch> {
        self.mismatches.first()
    }

    pub fn mismatch_count(&self, kind: TimelineMismatchKind) -> usize {
        self.mismatches.iter().filter(|m| m.kind == kind).count()
    }
}

pub fn derive_slot(timestamp: &str, session: &TimelineSessionSpec) -> Option<u16> {
    let parsed = parse_timestamp(timestamp).ok()?;
    map_slot(&parsed, session).ok().map(|slot| slot.index)
}

pub fn comparable_points(
    points: &[TimelinePointView],
    session: &TimelineSessionSpec,
) -> Vec<ComparableTimelinePoint> {
    points
        .iter()
        .enumerate()
        .map(|(index, point)| ComparableTimelinePoint {
            index,
            slot: derive_slot(&point.time, session),
            timestamp: point.time.clone(),
            price: point.price.clone(),
            volume: point.volume.unwrap_or_default(),
        })
        .collect()
}

pub fn compare_strict_points(
    legacy: &[TimelinePointView],
    migrated: &[TimelinePointView],
    session: &TimelineSessionSpec,
) -> TimelineEquivalenceResult {
    let left = comparable_points(legacy, session);
    let right = comparable_points(migrated, session);
    let mut mismatches = Vec::new();
    if left.len() != right.len() {
        mismatches.push(TimelineMismatch {
            kind: TimelineMismatchKind::PointCount,
            index: None,
            legacy: Some(left.len().to_string()),
            migrated: Some(right.len().to_string()),
            specification_rule: "valid inputs preserve point count",
        });
    }
    for index in 0..left.len().max(right.len()) {
        match (left.get(index), right.get(index)) {
            (Some(a), Some(b)) => {
                if a.slot != b.slot {
                    mismatches.push(mismatch(
                        TimelineMismatchKind::Slot,
                        index,
                        &format!("{:?}", a.slot),
                        &format!("{:?}", b.slot),
                    ));
                }
                if a.timestamp != b.timestamp {
                    mismatches.push(mismatch(
                        TimelineMismatchKind::Timestamp,
                        index,
                        &a.timestamp,
                        &b.timestamp,
                    ));
                }
                if a.price != b.price {
                    mismatches.push(mismatch(
                        TimelineMismatchKind::Price,
                        index,
                        &a.price,
                        &b.price,
                    ));
                }
                if a.volume != b.volume {
                    mismatches.push(mismatch(
                        TimelineMismatchKind::Volume,
                        index,
                        &a.volume,
                        &b.volume,
                    ));
                }
            }
            (Some(a), None) => mismatches.push(TimelineMismatch {
                kind: TimelineMismatchKind::UnexpectedAcceptance,
                index: Some(index),
                legacy: Some(format!("{} {}", a.timestamp, a.price)),
                migrated: None,
                specification_rule: "valid inputs preserve point sequence",
            }),
            (None, Some(b)) => mismatches.push(TimelineMismatch {
                kind: TimelineMismatchKind::UnexpectedRejection,
                index: Some(index),
                legacy: None,
                migrated: Some(format!("{} {}", b.timestamp, b.price)),
                specification_rule: "valid inputs preserve point sequence",
            }),
            (None, None) => unreachable!(),
        }
    }
    TimelineEquivalenceResult {
        classification: if mismatches.is_empty() {
            EquivalenceClassification::StrictEqual
        } else {
            EquivalenceClassification::Violation
        },
        mismatches,
    }
}

fn mismatch<T: ToString>(
    kind: TimelineMismatchKind,
    index: usize,
    legacy: &T,
    migrated: &T,
) -> TimelineMismatch {
    TimelineMismatch {
        kind,
        index: Some(index),
        legacy: Some(legacy.to_string()),
        migrated: Some(migrated.to_string()),
        specification_rule: "valid inputs require exact field equality",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntendedCorrection {
    WrongDateRejected,
    OutsideRthRejected,
    InvalidCloseRejected,
    NonFiniteCloseRejected,
    DuplicateLastValidWins,
    LatestFallback,
}

pub fn compare_intended_correction(
    _correction: IntendedCorrection,
    legacy: &[TimelinePointView],
    migrated: &[TimelinePointView],
    expected: &[TimelinePointView],
    session: &TimelineSessionSpec,
) -> TimelineEquivalenceResult {
    let result = compare_strict_points(expected, migrated, session);
    if result.mismatches.is_empty() && legacy != migrated {
        TimelineEquivalenceResult {
            classification: EquivalenceClassification::IntendedSemanticCorrection,
            mismatches: Vec::new(),
        }
    } else {
        TimelineEquivalenceResult {
            classification: EquivalenceClassification::Violation,
            mismatches: result.mismatches,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComparableAggregateSnapshot {
    pub symbol: String,
    pub generation: u64,
    pub revision: u64,
    pub status: TimelineStatus,
    pub points: Vec<ComparableTimelinePoint>,
}

pub fn snapshot_aggregate(
    aggregate: &TimelineAggregate,
    session: &TimelineSessionSpec,
) -> ComparableAggregateSnapshot {
    let snapshot = aggregate.snapshot();
    comparable_snapshot(&snapshot, session)
}

pub fn comparable_snapshot(
    snapshot: &TimelineSnapshot,
    session: &TimelineSessionSpec,
) -> ComparableAggregateSnapshot {
    ComparableAggregateSnapshot {
        symbol: format!("{:?}", snapshot.symbol),
        generation: snapshot.generation,
        revision: snapshot.revision,
        status: snapshot.status,
        points: comparable_points(&snapshot.points, session),
    }
}

pub fn compare_ipc_snapshot(
    aggregate: &ComparableAggregateSnapshot,
    ipc: &TimelineSnapshot,
    session: &TimelineSessionSpec,
) -> TimelineEquivalenceResult {
    let projected = comparable_snapshot(ipc, session);
    let mut mismatches = Vec::new();
    if aggregate.symbol != projected.symbol {
        mismatches.push(TimelineMismatch {
            kind: TimelineMismatchKind::IpcSnapshot,
            index: None,
            legacy: Some(aggregate.symbol.clone()),
            migrated: Some(projected.symbol.clone()),
            specification_rule: "IPC symbol equals aggregate symbol",
        });
    }
    if aggregate.generation != projected.generation {
        mismatches.push(mismatch(
            TimelineMismatchKind::Generation,
            0,
            &aggregate.generation,
            &projected.generation,
        ));
    }
    if aggregate.revision != projected.revision {
        mismatches.push(mismatch(
            TimelineMismatchKind::Revision,
            0,
            &aggregate.revision,
            &projected.revision,
        ));
    }
    if aggregate.status != projected.status {
        mismatches.push(TimelineMismatch {
            kind: TimelineMismatchKind::Status,
            index: None,
            legacy: Some(format!("{:?}", aggregate.status)),
            migrated: Some(format!("{:?}", projected.status)),
            specification_rule: "IPC status equals aggregate status",
        });
    }
    let points = compare_strict_points(
        &aggregate
            .points
            .iter()
            .map(|point| TimelinePointView {
                time: point.timestamp.clone(),
                price: point.price.clone(),
                volume: Some(point.volume),
                avg_price: None,
                previous_close: None,
            })
            .collect::<Vec<_>>(),
        &ipc.points,
        session,
    );
    mismatches.extend(points.mismatches);
    TimelineEquivalenceResult {
        classification: if mismatches.is_empty() {
            EquivalenceClassification::StrictEqual
        } else {
            EquivalenceClassification::Violation
        },
        mismatches,
    }
}

#[allow(dead_code)]
fn _date(_: NaiveDate) {}
