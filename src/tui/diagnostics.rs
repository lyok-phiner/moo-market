//! Bounded opt-in runtime diagnostics for interactive TUI investigations.

use serde::Serialize;
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{Mutex, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};

pub const SCHEMA_VERSION: u16 = 1;

#[derive(Debug, Clone, Serialize)]
pub struct RuntimeIdentity {
    pub schema_version: u16,
    pub executable: String,
    pub pid: u32,
    pub commit: &'static str,
    pub build_timestamp: &'static str,
    pub target: &'static str,
    pub cwd: Option<String>,
    pub diagnostics_path: Option<String>,
}
impl RuntimeIdentity {
    pub fn current() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            executable: std::env::current_exe()
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
            pid: std::process::id(),
            commit: crate::release::BUILD_IDENTITY.build_commit,
            build_timestamp: crate::release::BUILD_IDENTITY.build_timestamp,
            target: crate::release::BUILD_IDENTITY.target_triple,
            cwd: std::env::current_dir()
                .ok()
                .map(|p| p.display().to_string()),
            diagnostics_path: std::env::var("MOO_TUI_DIAGNOSTICS_PATH").ok(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct TraceEvent {
    pub schema_version: u16,
    pub sequence: u64,
    pub timestamp_ms: u128,
    pub event_type: String,
    pub trace_id: Option<String>,
    pub subject: Option<String>,
    pub benchmark: Option<String>,
    pub assignment_generation: u64,
    pub frame: u64,
    pub app_id: u64,
    pub feature_state_id: u64,
    pub engine_id: u64,
    pub detail: Option<String>,
    pub current: Option<f64>,
    pub rs_5m: Option<f64>,
    pub rs_15m: Option<f64>,
    pub rs_30m: Option<f64>,
    pub rs_60m: Option<f64>,
    pub subject_current_price: Option<f64>,
    pub benchmark_current_price: Option<f64>,
    pub subject_history_count: Option<usize>,
    pub benchmark_history_count: Option<usize>,
    pub publish_generation: u64,
    pub publication_key: Option<String>,
    pub plan_generation: u64,
    pub session_generation: u64,
    pub engine_generation: u64,
    pub subject_return_current: Option<f64>,
    pub benchmark_return_current: Option<f64>,
    pub subject_return_5m: Option<f64>,
    pub benchmark_return_5m: Option<f64>,
    pub subject_return_15m: Option<f64>,
    pub benchmark_return_15m: Option<f64>,
    pub subject_return_30m: Option<f64>,
    pub benchmark_return_30m: Option<f64>,
    pub subject_return_60m: Option<f64>,
    pub benchmark_return_60m: Option<f64>,
    pub subject_last_timestamp: Option<String>,
    pub benchmark_last_timestamp: Option<String>,
    pub replaced_existing_value: Option<bool>,
    pub previous_publish_generation: u64,
    pub warning: Option<String>,
}

#[derive(Debug)]
struct TraceState {
    enabled: bool,
    next: u64,
    dropped: u64,
    events: VecDeque<TraceEvent>,
    capacity: usize,
    path: Option<PathBuf>,
}
static STATE: OnceLock<Mutex<TraceState>> = OnceLock::new();
fn state() -> &'static Mutex<TraceState> {
    STATE.get_or_init(|| {
        Mutex::new(TraceState {
            enabled: std::env::var_os("MOO_TUI_DIAGNOSTICS").is_some(),
            next: 0,
            dropped: 0,
            events: VecDeque::new(),
            capacity: 512,
            path: std::env::var_os("MOO_TUI_DIAGNOSTICS_PATH").map(PathBuf::from),
        })
    })
}
pub fn enabled() -> bool {
    state().lock().map(|s| s.enabled).unwrap_or(false)
}
pub fn dropped_events() -> u64 {
    state().lock().map(|s| s.dropped).unwrap_or(0)
}
pub fn identity() -> RuntimeIdentity {
    RuntimeIdentity::current()
}

pub fn trace_id(subject: &str, benchmark: &str, generation: u64) -> String {
    format!("rs-{generation}-{subject}-{benchmark}")
}

pub fn object_id<T>(object: &T) -> u64 {
    object as *const T as usize as u64
}

fn store(s: &mut TraceState, mut e: TraceEvent) {
    s.next += 1;
    e.sequence = s.next;
    if s.events.len() >= s.capacity {
        s.events.pop_front();
        s.dropped += 1;
    }
    s.events.push_back(e.clone());
    if let Some(path) = s.path.clone() {
        if let Ok(line) = serde_json::to_string(&e) {
            let _ = crate::security::append_private_bounded(path, &line, 8 * 1024 * 1024, 4096);
        }
    }
}
fn blank(event_type: String) -> TraceEvent {
    TraceEvent {
        schema_version: SCHEMA_VERSION,
        sequence: 0,
        timestamp_ms: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis(),
        event_type,
        trace_id: None,
        subject: None,
        benchmark: None,
        assignment_generation: 0,
        frame: 0,
        app_id: 0,
        feature_state_id: 0,
        engine_id: 0,
        detail: None,
        current: None,
        rs_5m: None,
        rs_15m: None,
        rs_30m: None,
        rs_60m: None,
        subject_current_price: None,
        benchmark_current_price: None,
        subject_history_count: None,
        benchmark_history_count: None,
        publish_generation: 0,
        publication_key: None,
        plan_generation: 0,
        session_generation: 0,
        engine_generation: 0,
        subject_return_current: None,
        benchmark_return_current: None,
        subject_return_5m: None,
        benchmark_return_5m: None,
        subject_return_15m: None,
        benchmark_return_15m: None,
        subject_return_30m: None,
        benchmark_return_30m: None,
        subject_return_60m: None,
        benchmark_return_60m: None,
        subject_last_timestamp: None,
        benchmark_last_timestamp: None,
        replaced_existing_value: None,
        previous_publish_generation: 0,
        warning: None,
    }
}
pub fn emit(event_type: impl Into<String>, detail: Option<String>) {
    let Ok(mut s) = state().lock() else { return };
    if !s.enabled {
        return;
    };
    let mut e = blank(event_type.into());
    e.detail = detail;
    store(&mut s, e);
}

#[allow(clippy::too_many_arguments)]
pub fn emit_rs(
    event_type: impl Into<String>,
    trace_id: Option<String>,
    subject: Option<String>,
    benchmark: Option<String>,
    generation: u64,
    app_id: u64,
    feature_state_id: u64,
    engine_id: u64,
    windows: crate::tui::relative_strength::RelativeStrengthWindows,
    detail: Option<String>,
) {
    let Ok(mut s) = state().lock() else { return };
    if !s.enabled {
        return;
    }
    let mut e = blank(event_type.into());
    e.trace_id = trace_id;
    e.subject = subject;
    e.benchmark = benchmark;
    e.assignment_generation = generation;
    e.app_id = app_id;
    e.feature_state_id = feature_state_id;
    e.engine_id = engine_id;
    e.detail = detail;
    e.current = windows.current_pp;
    e.rs_5m = windows.rs_5m_pp;
    e.rs_15m = windows.rs_15m_pp;
    e.rs_30m = windows.rs_30m_pp;
    e.rs_60m = windows.rs_60m_pp;
    store(&mut s, e);
}
pub fn emit_rs_stage(
    event_type: impl Into<String>,
    trace_id: Option<String>,
    subject: Option<String>,
    benchmark: Option<String>,
    generation: u64,
    windows: crate::tui::relative_strength::RelativeStrengthWindows,
    detail: Option<String>,
) {
    emit_rs(
        event_type, trace_id, subject, benchmark, generation, 0, 0, 0, windows, detail,
    );
}
pub fn recent_events_for(subject: &str) -> Vec<TraceEvent> {
    state()
        .lock()
        .map(|s| {
            s.events
                .iter()
                .filter(|event| event.subject.as_deref() == Some(subject))
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

pub fn toggle() -> bool {
    let Ok(mut s) = state().lock() else {
        return false;
    };
    s.enabled = !s.enabled;
    s.enabled
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn identity_has_process_metadata() {
        assert_eq!(identity().pid, std::process::id());
    }
    #[test]
    fn schema_is_versioned() {
        assert_eq!(SCHEMA_VERSION, 1);
    }
}
