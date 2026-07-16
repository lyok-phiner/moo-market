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
    writer: Mutex<Option<Box<dyn Write + Send>>>,
}

impl BenchmarkDiagSink {
    pub fn new() -> Self {
        let path = std::env::var("MOO_BENCHMARK_DIAGNOSTIC_PATH").ok();
        let writer: Option<Box<dyn Write + Send>> = match path {
            Some(p) => match std::fs::File::create(&p) {
                Ok(f) => {
                    eprintln!("[diag] benchmark diagnostics enabled -> {p}");
                    Some(Box::new(f))
                }
                Err(e) => {
                    eprintln!("[diag] WARNING: cannot open {p}: {e}");
                    None
                }
            },
            None => None,
        };
        Self {
            writer: Mutex::new(writer),
        }
    }

    pub fn emit(&self, event: &BenchmarkDiagEvent) {
        let mut guard = match self.writer.lock() {
            Ok(g) => g,
            Err(_) => return,
        };
        let Some(ref mut w) = *guard else { return };
        if let Ok(line) = serde_json::to_string(event) {
            let _ = writeln!(w, "{line}");
            let _ = w.flush();
        }
    }
}

impl Default for BenchmarkDiagSink {
    fn default() -> Self {
        Self::new()
    }
}
