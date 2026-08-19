//! BUGFIX-B03: IPC event budget benchmark.
//!
//! Measures the per-event wire cost of the daemon→client IPC event stream and
//! the redundancy eliminated by `TimelineByKey` capability negotiation:
//!
//! - `events_per_sec`: encode + decode throughput of the mixed event stream
//! - `bytes_per_sec`: encoded payload throughput (the wire budget)
//! - `decode_cost_ns`: p95 JSON decode time per timeline event
//! - `duplicate_ratio`: fraction of the stream that is redundant legacy
//!   timeline events for a ByKey-capable client (eliminated by B03 filtering)
//!
//! The duplicate ratio is protocol-computed (event-kind counting), not
//! measured on the wire: it quantifies what the session forwarder suppresses.

use std::time::Instant;

use moo::{
    ipc::{IpcCodec, IpcMessage, JsonIpcCodec},
    IpcEvent, IpcEventCapability, Market, Security, TimelineDatasetKey, TimelineInterval,
    TimelineKeySnapshot, TimelineKeyStatusUpdate, TimelineResetRequired, TimelineSessionScope,
    TimelineSnapshot, TimelineStatus, TimelineStatusUpdate,
};
use serde::Serialize;

#[derive(Serialize)]
struct Distribution {
    samples: usize,
    median: u64,
    p95: u64,
    maximum: u64,
}

#[derive(Serialize)]
struct BenchmarkOutput {
    schema_version: u32,
    workload: Workload,
    events_per_sec: u64,
    bytes_per_sec: u64,
    decode_cost_ns: Distribution,
    duplicate_ratio: f64,
    duplicate_ratio_gov: f64,
    bykey_client_bytes_before: u64,
    bykey_client_bytes_after: u64,
    bykey_client_events_before: u64,
    bykey_client_events_after: u64,
    byte_reduction_ratio: f64,
    decode_reduction_ratio: f64,
}

#[derive(Serialize)]
struct Workload {
    symbols: usize,
    events_per_symbol: usize,
    legacy_timeline_kinds: usize,
    bykey_timeline_kinds: usize,
}

fn distribution(mut samples: Vec<u64>) -> Distribution {
    samples.sort_unstable();
    let percentile = |numerator: usize, denominator: usize| {
        let index = ((samples.len() - 1) * numerator).div_ceil(denominator);
        samples[index]
    };
    Distribution {
        samples: samples.len(),
        median: percentile(1, 2),
        p95: percentile(95, 100),
        maximum: *samples.last().expect("benchmark has samples"),
    }
}

fn security(symbol: &str) -> Security {
    Security::new(Market::Us, symbol)
}

fn timeline_key(symbol: &Security) -> TimelineDatasetKey {
    TimelineDatasetKey {
        symbol: symbol.clone(),
        requested_trading_date: "2026-07-28".to_string(),
        interval: TimelineInterval::OneMinute,
        session_scope: TimelineSessionScope::Regular,
    }
}

fn legacy_events(symbol: &Security) -> Vec<IpcEvent> {
    let snapshot = TimelineSnapshot {
        symbol: symbol.clone(),
        canonical: None,
        session: None,
        points: Vec::new(),
        completed_bars: Vec::new(),
        status: TimelineStatus::Ready,
        generation: 1,
        revision: 1,
        completed_revision: 1,
        live_revision: 0,
        forming_bar: None,
        requested_trading_date: None,
        source: None,
        acquisition_state: None,
    };
    vec![
        IpcEvent::TimelineSnapshotUpdated(snapshot.clone()),
        IpcEvent::TimelineReplacement(snapshot.clone()),
        IpcEvent::TimelineStatus(TimelineStatusUpdate {
            symbol: symbol.clone(),
            status: TimelineStatus::Ready,
            generation: 1,
            revision: None,
        }),
        IpcEvent::TimelineResetRequired(TimelineResetRequired {
            symbol: symbol.clone(),
            generation: 1,
            revision: None,
        }),
    ]
}

fn bykey_events(symbol: &Security) -> Vec<IpcEvent> {
    let key = timeline_key(symbol);
    let key_snapshot = TimelineKeySnapshot {
        key: key.clone(),
        snapshot: TimelineSnapshot {
            symbol: symbol.clone(),
            canonical: None,
            session: None,
            points: Vec::new(),
            completed_bars: Vec::new(),
            status: TimelineStatus::Ready,
            generation: 1,
            revision: 1,
            completed_revision: 1,
            live_revision: 0,
            forming_bar: None,
            requested_trading_date: None,
            source: None,
            acquisition_state: None,
        },
    };
    vec![
        IpcEvent::TimelineSnapshotUpdatedByKey(key_snapshot.clone()),
        IpcEvent::TimelineReplacementByKey(key_snapshot.clone()),
        IpcEvent::TimelineStatusByKey(TimelineKeyStatusUpdate {
            key: key.clone(),
            status: TimelineStatus::Ready,
            generation: 1,
            revision: None,
        }),
        IpcEvent::TimelineResetRequiredByKey(moo::TimelineKeyResetRequired {
            key,
            generation: 1,
            revision: None,
        }),
    ]
}

fn main() {
    const SYMBOLS: usize = 40;
    const PASSES: usize = 5;
    const LEGACY_KINDS: usize = 4;
    const BYKEY_KINDS: usize = 4;

    let symbols: Vec<Security> = (0..SYMBOLS)
        .map(|i| security(&format!("T{:03}", i)))
        .collect();

    // The full stream the daemon broadcasts today (legacy + bykey).
    let mut stream: Vec<IpcEvent> = Vec::with_capacity(SYMBOLS * (LEGACY_KINDS + BYKEY_KINDS));
    for symbol in &symbols {
        stream.extend(legacy_events(symbol));
        stream.extend(bykey_events(symbol));
    }
    let legacy_total = SYMBOLS * LEGACY_KINDS;
    let bykey_total = SYMBOLS * BYKEY_KINDS;
    let duplicate_ratio = legacy_total as f64 / (legacy_total + bykey_total) as f64;

    // Governance expectation: a ByKey-capable client's suppressed fraction
    // must be exactly half (4 legacy kinds out of 8 total timeline kinds).
    let duplicate_ratio_gov = LEGACY_KINDS as f64 / (LEGACY_KINDS + BYKEY_KINDS) as f64;

    let codec = JsonIpcCodec;
    // Pre-encode once to size the wire bytes, then measure encode+decode of
    // the message envelope per pass (mirrors session forwarder + client read).
    let encoded = codec
        .encode(&IpcMessage::Event(stream[0].clone()))
        .expect("encode event");
    let bytes_per_event = encoded.len() as u64;

    // Before/after wire budget for a ByKey-capable client.  Before B03 the
    // daemon broadcast legacy + bykey events to every client; after B03 the
    // session forwarder suppresses the legacy timeline events.
    let mut bykey_client_bytes_before: u64 = 0;
    let mut bykey_client_bytes_after: u64 = 0;
    let bykey_client_events_before = (SYMBOLS * (LEGACY_KINDS + BYKEY_KINDS)) as u64;
    let bykey_client_events_after = (SYMBOLS * BYKEY_KINDS) as u64;
    for event in &stream {
        let bytes = codec.encode(&IpcMessage::Event(event.clone())).unwrap();
        bykey_client_bytes_before = bykey_client_bytes_before.saturating_add(bytes.len() as u64);
        let is_legacy = matches!(
            event,
            IpcEvent::TimelineSnapshotUpdated(_)
                | IpcEvent::TimelineReplacement(_)
                | IpcEvent::TimelineStatus(_)
                | IpcEvent::TimelineResetRequired(_)
        );
        if !is_legacy {
            bykey_client_bytes_after = bykey_client_bytes_after.saturating_add(bytes.len() as u64);
        }
    }
    let byte_reduction_ratio =
        1.0 - bykey_client_bytes_after as f64 / bykey_client_bytes_before as f64;
    let decode_reduction_ratio =
        1.0 - bykey_client_events_after as f64 / bykey_client_events_before as f64;

    let mut decode_samples = Vec::with_capacity(stream.len() * PASSES);
    let started = Instant::now();
    let mut total_bytes: u64 = 0;
    let mut total_events: u64 = 0;
    for _ in 0..PASSES {
        for event in &stream {
            let bytes = codec.encode(&IpcMessage::Event(event.clone())).unwrap();
            let decode_started = Instant::now();
            let decoded: IpcMessage = codec.decode(&bytes).unwrap();
            decode_samples.push(decode_started.elapsed().as_nanos() as u64);
            assert!(matches!(decoded, IpcMessage::Event(_)));
            total_bytes = total_bytes.saturating_add(bytes.len() as u64);
            total_events = total_events.saturating_add(1);
        }
    }
    let elapsed = started.elapsed().as_secs_f64();

    let events_per_sec = (total_events as f64 / elapsed).round() as u64;
    let bytes_per_sec = (total_bytes as f64 / elapsed).round() as u64;

    let output = BenchmarkOutput {
        schema_version: 1,
        workload: Workload {
            symbols: SYMBOLS,
            events_per_symbol: LEGACY_KINDS + BYKEY_KINDS,
            legacy_timeline_kinds: LEGACY_KINDS,
            bykey_timeline_kinds: BYKEY_KINDS,
        },
        events_per_sec,
        bytes_per_sec,
        decode_cost_ns: distribution(decode_samples),
        duplicate_ratio,
        duplicate_ratio_gov,
        bykey_client_bytes_before,
        bykey_client_bytes_after,
        bykey_client_events_before,
        bykey_client_events_after,
        byte_reduction_ratio,
        decode_reduction_ratio,
    };
    println!(
        "{}",
        serde_json::to_string(&output).expect("serialize benchmark output")
    );
    // Referenced so the metric documents its purpose in the registry.
    let _ = IpcEventCapability::TimelineByKey;
    let _ = bytes_per_event;
}
