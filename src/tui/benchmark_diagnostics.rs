use std::io::Write;
use std::sync::Mutex;

use serde::Serialize;

/// Diagnostic event kinds for benchmark cache lifecycle.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "event")]
pub enum BenchmarkDiagEvent {
    RequestPlanned {
        security: String,
        plan_generation: u64,
    },
    RequestIssued {
        security: String,
        request_generation: u64,
        batch_id: u64,
        ipc_request_id: u64,
    },
    ResponseReceived {
        security: String,
        status: String,
        bar_count: usize,
    },
    ResponseAccepted {
        security: String,
        generation: u64,
        bar_count: usize,
    },
    ResponseRejected {
        security: String,
        reason: String,
    },
    CacheTransition {
        security: String,
        from: String,
        to: String,
        generation: u64,
    },
    RetryScheduled {
        security: String,
        next_at_epoch_ms: u64,
    },
    RetryIssued {
        security: String,
        generation: u64,
    },
}

/// Simple JSONL diagnostic sink, enabled by env var.
pub struct BenchmarkDiagSink {
    path: Mutex<Option<String>>,
}

impl BenchmarkDiagSink {
    pub fn new() -> Self {
        let path = std::env::var("MOO_BENCHMARK_DIAGNOSTIC_PATH").ok();
        if let Some(ref p) = path {
            eprintln!("[diag] benchmark diagnostics enabled -> {p}");
        }
        Self {
            path: Mutex::new(path),
        }
    }

    pub fn emit(&self, event: &BenchmarkDiagEvent) {
        let guard = match self.path.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        let Some(ref path) = *guard else { return };
        let mut f = match std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(path)
        {
            Ok(f) => f,
            Err(_) => return,
        };
        if let Ok(line) = serde_json::to_string(event) {
            let _ = writeln!(f, "{line}");
            let _ = f.flush();
        }
    }
}

impl Default for BenchmarkDiagSink {
    fn default() -> Self {
        Self::new()
    }
}
