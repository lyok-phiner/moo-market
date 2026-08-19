use crate::tui::data::{
    TimelineKeySnapshotInput, TimelinePointInput, TimelineResetInput, TimelineSnapshotInput,
    TimelineStatusInput, TuiDataEvent,
};
use moo::{IpcEvent, TimelineSnapshot, TimelineStatus};

/// Convert only exact-key Timeline events into TUI data events. Legacy
/// symbol-oriented events are intentionally rejected after the compatibility
/// removal phase; callers must use the keyed IPC contract.
pub(crate) fn event_to_data_event(event: &IpcEvent) -> Option<TuiDataEvent> {
    moo::timeline_handoff_trace::event(event, "adapter_input");
    let result = match event {
        IpcEvent::TimelineSnapshotUpdatedByKey(envelope) => snapshot_to_input(&envelope.snapshot)
            .map(|snapshot| {
                TuiDataEvent::TimelineKeySnapshot(TimelineKeySnapshotInput {
                    key: envelope.key.clone(),
                    snapshot,
                })
            }),
        IpcEvent::TimelineReplacementByKey(envelope) => {
            moo::timeline_handoff_trace::refresh(
                "IPC_TIMELINE_ENCODE",
                "replacement",
                &envelope.key,
                envelope.snapshot.generation,
                Some(envelope.snapshot.revision),
                envelope.snapshot.points.len(),
                envelope
                    .snapshot
                    .points
                    .last()
                    .map(|point| point.time.as_str()),
                envelope
                    .snapshot
                    .points
                    .last()
                    .map(|point| point.price.as_str()),
                &[],
            );
            snapshot_to_input(&envelope.snapshot).map(|snapshot| {
                TuiDataEvent::TimelineKeyReplacement(TimelineKeySnapshotInput {
                    key: envelope.key.clone(),
                    snapshot,
                })
            })
        }
        IpcEvent::TimelineStatusByKey(status) => Some(TuiDataEvent::TimelineKeyStatus {
            key: status.key.clone(),
            status: status_from_domain(status.status),
            generation: status.generation,
            revision: status.revision,
        }),
        IpcEvent::TimelineResetRequiredByKey(reset) => {
            Some(TuiDataEvent::TimelineKeyResetRequired {
                key: reset.key.clone(),
                reset: TimelineResetInput {
                    generation: reset.generation,
                    revision: reset.revision,
                },
            })
        }
        IpcEvent::CanonicalCandleSnapshot(snapshot) => {
            Some(TuiDataEvent::CandleSnapshot(snapshot.clone()))
        }
        IpcEvent::CanonicalCandleUpdate(update) => Some(TuiDataEvent::CandleUpdate(update.clone())),
        _ => None,
    };
    if result.is_none() {
        tracing::info!(target: "timeline_handoff", conversion = false, "TIMELINE_HANDOFF_ADAPTER");
    } else {
        tracing::info!(target: "timeline_handoff", conversion = true, "TIMELINE_HANDOFF_ADAPTER");
    }
    result
}

fn snapshot_to_input(snapshot: &TimelineSnapshot) -> Option<TimelineSnapshotInput> {
    let session = snapshot.session.as_ref();
    let points = snapshot
        .points
        .iter()
        .map(|point| {
            Some(TimelinePointInput {
                timestamp: point.time.clone(),
                price: point
                    .price
                    .parse::<f64>()
                    .ok()?
                    .is_finite()
                    .then(|| point.price.parse().ok())??,
                average_price: parse_optional(point.avg_price.as_deref()),
                volume: point.volume,
                turnover: None,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(TimelineSnapshotInput {
        key: moo::TimelineDatasetKey {
            symbol: snapshot.symbol.clone(),
            requested_trading_date: session
                .map_or_else(String::new, |value| value.market_date.clone()),
            interval: moo::TimelineInterval::OneMinute,
            session_scope: moo::TimelineSessionScope::Regular,
        },
        symbol: snapshot.symbol.clone(),
        canonical: snapshot.canonical.clone(),
        forming_bar: snapshot.forming_bar.clone(),
        completed_bars: snapshot.completed_bars.clone(),
        display_name: snapshot.symbol.code.clone(),
        trading_date: session.map_or_else(String::new, |value| value.market_date.clone()),
        timezone: session.map_or_else(String::new, |value| value.timezone.clone()),
        session_open: session.map_or_else(String::new, |value| value.session_open.clone()),
        session_close: session.map_or_else(String::new, |value| value.session_close.clone()),
        session_minutes: session.map_or(390, |value| value.session_minutes),
        previous_close: session.and_then(|value| parse_optional(value.previous_close.as_deref())),
        points,
        status: status_from_domain(snapshot.status),
        generation: snapshot.generation,
        revision: snapshot.revision,
        completed_revision: snapshot.completed_revision,
        live_revision: snapshot.live_revision,
    })
}

fn parse_optional(value: Option<&str>) -> Option<f64> {
    value.and_then(|value| value.parse().ok())
}
fn status_from_domain(status: TimelineStatus) -> TimelineStatusInput {
    match status {
        TimelineStatus::Loading => TimelineStatusInput::Loading,
        TimelineStatus::Ready => TimelineStatusInput::Ready,
        TimelineStatus::ReadyEmpty => TimelineStatusInput::ReadyEmpty,
        TimelineStatus::Stale => TimelineStatusInput::Stale,
        TimelineStatus::Resyncing => TimelineStatusInput::Resyncing,
        TimelineStatus::Unavailable => TimelineStatusInput::Unavailable,
        TimelineStatus::Error => TimelineStatusInput::Error,
    }
}
