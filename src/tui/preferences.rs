//! Local TUI UI preferences persistence.
//!
//! This module manages a local JSON file that persists operator-convenience UI
//! preferences across `moo-tui` restarts.
//!
//! # Boundary
//!
//! - Preferences are local-only. They are never sent over IPC.
//! - Preferences never trigger daemon mutation.
//! - Preferences never contain market data, IPC responses, or OpenD data.
//! - This module does not import daemon, OpenD, IPC client, account, order,
//!   or trade modules.

use std::path::PathBuf;

/// Current version of the preferences schema.
pub const CURRENT_TUI_PREFS_VERSION: u32 = 1;

/// Default preferences file path relative to the working directory.
const DEFAULT_PREFS_PATH: &str = "data/tui_preferences.json";

/// Local UI preferences for moo-tui.
///
/// Only operator-convenience UI state is persisted. No daemon, market, or IPC
/// data is stored.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TuiUiPreferences {
    #[serde(default)]
    pub version: u32,
    pub show_status: bool,
    pub last_group: Option<String>,
    pub filter_query: Option<String>,
}

impl Default for TuiUiPreferences {
    fn default() -> Self {
        Self {
            version: CURRENT_TUI_PREFS_VERSION,
            show_status: false,
            last_group: None,
            filter_query: None,
        }
    }
}

/// Outcome of loading preferences.
#[derive(Debug, Clone)]
pub enum TuiPreferencesLoadOutcome {
    /// Preferences were loaded successfully.
    Loaded(TuiUiPreferences),
    /// File was missing; defaults used.
    Defaults,
    /// File existed but could not be read/parsed; warning + defaults.
    DefaultsWithWarning(String),
}

/// Outcome of saving preferences.
#[derive(Debug, Clone)]
pub enum TuiPreferencesSaveOutcome {
    /// Preferences were saved successfully.
    Saved,
    /// Preferences could not be saved.
    SkippedWithWarning(String),
}

/// Resolve the preferences file path.
/// `MOO_TUI_PREFS_PATH` env var overrides the default `data/tui_preferences.json`.
pub fn resolve_prefs_path() -> PathBuf {
    match std::env::var("MOO_TUI_PREFS_PATH") {
        Ok(path) if !path.is_empty() => PathBuf::from(path),
        _ => PathBuf::from(DEFAULT_PREFS_PATH),
    }
}

/// Load preferences from the resolved path.
///
/// Missing file → `Defaults`. Malformed or unreadable → `DefaultsWithWarning`.
pub fn load_preferences(path: &PathBuf) -> TuiPreferencesLoadOutcome {
    let content = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return TuiPreferencesLoadOutcome::Defaults;
        }
        Err(e) => {
            return TuiPreferencesLoadOutcome::DefaultsWithWarning(format!(
                "Cannot read preferences at {}: {e}",
                path.display()
            ));
        }
    };

    match serde_json::from_str::<TuiUiPreferences>(&content) {
        Ok(prefs) => {
            if prefs.version != CURRENT_TUI_PREFS_VERSION {
                return TuiPreferencesLoadOutcome::DefaultsWithWarning(format!(
                    "Preferences version mismatch (got {}, expected {}); using defaults",
                    prefs.version, CURRENT_TUI_PREFS_VERSION
                ));
            }
            TuiPreferencesLoadOutcome::Loaded(prefs)
        }
        Err(e) => TuiPreferencesLoadOutcome::DefaultsWithWarning(format!(
            "Cannot parse preferences at {}: {e}; using defaults",
            path.display()
        )),
    }
}

/// Save preferences using an atomic write (write to temp file, then rename).
///
/// If the parent directory does not exist, it is created.
/// Write failure returns a `SkippedWithWarning`.
pub fn save_preferences(path: &PathBuf, prefs: &TuiUiPreferences) -> TuiPreferencesSaveOutcome {
    // Ensure parent directory exists
    if let Some(parent) = path.parent() {
        if !parent.exists() {
            if let Err(e) = std::fs::create_dir_all(parent) {
                return TuiPreferencesSaveOutcome::SkippedWithWarning(format!(
                    "Cannot create preferences directory {}: {e}",
                    parent.display()
                ));
            }
        }
    }

    // Write to a temp file beside the target
    let tmp_path = path.with_extension("tmp");
    match serde_json::to_string_pretty(prefs) {
        Ok(json) => {
            if let Err(e) = std::fs::write(&tmp_path, &json) {
                return TuiPreferencesSaveOutcome::SkippedWithWarning(format!(
                    "Cannot write preferences to {}: {e}",
                    tmp_path.display()
                ));
            }
        }
        Err(e) => {
            return TuiPreferencesSaveOutcome::SkippedWithWarning(format!(
                "Cannot serialize preferences: {e}"
            ));
        }
    }

    // Rename temp file to target (atomic on most filesystems)
    if let Err(e) = std::fs::rename(&tmp_path, path) {
        let _ = std::fs::remove_file(&tmp_path); // clean up temp file
        return TuiPreferencesSaveOutcome::SkippedWithWarning(format!(
            "Cannot rename preferences file to {}: {e}",
            path.display()
        ));
    }

    TuiPreferencesSaveOutcome::Saved
}

/// Normalize a value for use as a filter query.
/// Returns `None` for empty/whitespace-only values.
pub fn normalize_filter_query(query: Option<String>) -> Option<String> {
    match query {
        Some(q) => {
            let trimmed = q.trim().to_string();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            }
        }
        None => None,
    }
}

/// Normalize a value for use as a group name.
/// Returns `None` for empty/whitespace-only values (same as All).
pub fn normalize_last_group(group: Option<String>) -> Option<String> {
    match group {
        Some(g) => {
            let trimmed = g.trim().to_string();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            }
        }
        None => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_preferences_uses_expected_values() {
        let prefs = TuiUiPreferences::default();
        assert_eq!(prefs.version, CURRENT_TUI_PREFS_VERSION);
        assert!(!prefs.show_status);
        assert_eq!(prefs.last_group, None);
        assert_eq!(prefs.filter_query, None);
    }

    #[test]
    fn serde_roundtrip() {
        let prefs = TuiUiPreferences {
            version: 1,
            show_status: false,
            last_group: Some("Tech".to_string()),
            filter_query: Some("nv".to_string()),
        };
        let json = serde_json::to_string(&prefs).unwrap();
        let decoded: TuiUiPreferences = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, prefs);
    }

    #[test]
    fn serde_roundtrip_all_none() {
        let prefs = TuiUiPreferences {
            version: 1,
            show_status: true,
            last_group: None,
            filter_query: None,
        };
        let json = serde_json::to_string(&prefs).unwrap();
        let decoded: TuiUiPreferences = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, prefs);
    }

    #[test]
    fn serde_unknown_fields_ignored() {
        let json = r#"{"version":1,"show_status":true,"last_group":null,"filter_query":null,"unknown_field":"ignored"}"#;
        let decoded: TuiUiPreferences = serde_json::from_str(json).unwrap();
        assert!(decoded.show_status);
        assert_eq!(decoded.last_group, None);
    }

    #[test]
    fn serde_missing_version_defaults_to_zero() {
        // version defaults to 0 in serde when missing (u32 default)
        let json = r#"{"show_status":true,"last_group":null,"filter_query":null}"#;
        let decoded: TuiUiPreferences = serde_json::from_str(json).unwrap();
        assert_eq!(decoded.version, 0); // serde default for u32
    }

    #[test]
    fn load_missing_version_triggers_version_check() {
        let path = PathBuf::from("/tmp/moo-test-missing-version.json");
        let json = r#"{"show_status":true,"last_group":null,"filter_query":null}"#;
        std::fs::write(&path, json).unwrap();
        let outcome = load_preferences(&path);
        match outcome {
            TuiPreferencesLoadOutcome::DefaultsWithWarning(msg) => {
                assert!(msg.contains("version mismatch"));
            }
            other => panic!("expected DefaultsWithWarning, got {other:?}"),
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn resolve_prefs_path_default() {
        let key = "MOO_TUI_PREFS_PATH";
        let original = std::env::var(key).ok();
        std::env::remove_var(key);
        let path = resolve_prefs_path();
        assert_eq!(path, PathBuf::from("data/tui_preferences.json"));
        if let Some(value) = original {
            std::env::set_var(key, value);
        }
    }

    #[test]
    fn resolve_prefs_path_env_override() {
        // Test the function logic directly: env var set should affect path
        // Note: this test may be flaky if run in parallel with other env tests
        let key = "MOO_TUI_PREFS_PATH";
        let _original = std::env::var(key).ok();
        std::env::set_var(key, "/tmp/moo-test-prefs.json");
        let path = resolve_prefs_path();
        std::env::remove_var(key);
        if let Some(val) = _original {
            std::env::set_var(key, val);
        }
        assert_eq!(path, PathBuf::from("/tmp/moo-test-prefs.json"));
    }

    #[test]
    fn load_missing_file_returns_defaults() {
        let path = PathBuf::from("/tmp/moo-test-missing-prefs.json");
        let _ = std::fs::remove_file(&path);
        let outcome = load_preferences(&path);
        match outcome {
            TuiPreferencesLoadOutcome::Defaults => {}
            other => panic!("expected Defaults, got {other:?}"),
        }
    }

    #[test]
    fn load_malformed_file_returns_warning() {
        let path = PathBuf::from("/tmp/moo-test-malformed-prefs.json");
        std::fs::write(&path, "not valid json").unwrap();
        let outcome = load_preferences(&path);
        match outcome {
            TuiPreferencesLoadOutcome::DefaultsWithWarning(msg) => {
                assert!(msg.contains("Cannot parse"));
            }
            other => panic!("expected DefaultsWithWarning, got {other:?}"),
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn save_and_load_roundtrip() {
        let path = PathBuf::from("/tmp/moo-test-prefs-roundtrip.json");
        let _ = std::fs::remove_file(&path);
        let prefs = TuiUiPreferences {
            version: 1,
            show_status: false,
            last_group: Some("Growth".to_string()),
            filter_query: Some("aapl".to_string()),
        };
        let save_result = save_preferences(&path, &prefs);
        match save_result {
            TuiPreferencesSaveOutcome::Saved => {}
            other => panic!("expected Saved, got {other:?}"),
        }
        let load_result = load_preferences(&path);
        match load_result {
            TuiPreferencesLoadOutcome::Loaded(loaded) => {
                assert_eq!(loaded, prefs);
            }
            other => panic!("expected Loaded, got {other:?}"),
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn version_mismatch_warns() {
        let path = PathBuf::from("/tmp/moo-test-version-mismatch.json");
        let prefs = TuiUiPreferences {
            version: 999,
            show_status: true,
            last_group: None,
            filter_query: None,
        };
        save_preferences(&path, &prefs);
        let outcome = load_preferences(&path);
        match outcome {
            TuiPreferencesLoadOutcome::DefaultsWithWarning(msg) => {
                assert!(msg.contains("version mismatch"));
            }
            other => panic!("expected DefaultsWithWarning, got {other:?}"),
        }
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn normalize_filter_query_empty_returns_none() {
        assert_eq!(normalize_filter_query(Some("".to_string())), None);
        assert_eq!(normalize_filter_query(Some("   ".to_string())), None);
        assert_eq!(normalize_filter_query(None), None);
        assert_eq!(
            normalize_filter_query(Some("nvda".to_string())),
            Some("nvda".to_string())
        );
    }

    #[test]
    fn normalize_last_group_empty_returns_none() {
        assert_eq!(normalize_last_group(Some("".to_string())), None);
        assert_eq!(normalize_last_group(Some("   ".to_string())), None);
        assert_eq!(normalize_last_group(None), None);
        assert_eq!(
            normalize_last_group(Some("Tech".to_string())),
            Some("Tech".to_string())
        );
    }

    #[test]
    fn resolve_prefs_path_empty_env_falls_back() {
        let key = "MOO_TUI_PREFS_PATH";
        let _original = std::env::var(key).ok();
        std::env::set_var(key, "");
        let path = resolve_prefs_path();
        std::env::remove_var(key);
        if let Some(val) = _original {
            std::env::set_var(key, val);
        }
        assert_eq!(path, PathBuf::from("data/tui_preferences.json"));
    }
}
