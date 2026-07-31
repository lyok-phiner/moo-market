use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;

use super::exit::DiagnosticExitCode;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum DiagnosticStatus {
    Pass,
    Fail,
    Blocked,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DiagnosticError {
    pub category: String,
    pub code: i32,
    pub message: String,
    pub source_layer: String,
    pub retryable: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DiagnosticResult<T: Serialize> {
    pub schema_version: u32,
    pub command: String,
    pub status: DiagnosticStatus,
    pub exit_code: i32,
    pub started_at: String,
    pub finished_at: String,
    pub duration_ms: u64,
    pub evidence: T,
    pub errors: Vec<DiagnosticError>,
}

pub fn now() -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    format!("epoch_ms:{millis}")
}

pub fn result<T: Serialize>(
    command: impl Into<String>,
    status: DiagnosticStatus,
    code: DiagnosticExitCode,
    evidence: T,
    errors: Vec<DiagnosticError>,
) -> DiagnosticResult<T> {
    let timestamp = now();
    DiagnosticResult {
        schema_version: 1,
        command: command.into(),
        status,
        exit_code: code.code(),
        started_at: timestamp.clone(),
        finished_at: timestamp,
        duration_ms: 0,
        evidence,
        errors,
    }
}
