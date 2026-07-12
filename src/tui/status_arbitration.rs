use std::time::{Duration, Instant};

// ── severity & source ────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum UiMessageSeverity {
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UiMessageSource {
    WatchlistMutation,
    LiveIpc,
    System,
}

// ── priority ─────────────────────────────────────────────────────────

/// Numeric priority (higher = more important).
/// Priority determines whether a new message can replace an active one.
fn message_priority(source: UiMessageSource, severity: UiMessageSeverity) -> u8 {
    match (source, severity) {
        // 1. Watchlist mutation unknown-state warning/error (highest)
        (UiMessageSource::WatchlistMutation, UiMessageSeverity::Error) => 80,
        (UiMessageSource::WatchlistMutation, UiMessageSeverity::Warning) => 70,
        // 2. Watchlist mutation success
        (UiMessageSource::WatchlistMutation, UiMessageSeverity::Success) => 60,
        // 3. Watchlist mutation info (pending)
        (UiMessageSource::WatchlistMutation, UiMessageSeverity::Info) => 50,
        // 4. System user-action result
        (UiMessageSource::System, UiMessageSeverity::Error) => 45,
        (UiMessageSource::System, UiMessageSeverity::Warning) => 42,
        (UiMessageSource::System, UiMessageSeverity::Success) => 40,
        (UiMessageSource::System, UiMessageSeverity::Info) => 35,
        // 5. Live IPC disconnected/reconnecting
        (UiMessageSource::LiveIpc, UiMessageSeverity::Error) => 30,
        (UiMessageSource::LiveIpc, UiMessageSeverity::Warning) => 25,
        // 6. Routine live IPC info
        (UiMessageSource::LiveIpc, UiMessageSeverity::Success) => 20,
        (UiMessageSource::LiveIpc, UiMessageSeverity::Info) => 10,
    }
}

// ── duration config ──────────────────────────────────────────────────

/// Centralized display durations for status messages.
#[derive(Debug, Clone)]
pub struct UiStatusDurations {
    pub info: Duration,
    pub success: Duration,
    pub warning: Duration,
    pub error: Duration,
}

impl Default for UiStatusDurations {
    fn default() -> Self {
        Self {
            info: Duration::from_secs(3),
            success: Duration::from_secs(3),
            warning: Duration::from_secs(8),
            error: Duration::from_secs(8),
        }
    }
}

impl UiStatusDurations {
    fn duration_for(&self, severity: UiMessageSeverity) -> Duration {
        match severity {
            UiMessageSeverity::Info => self.info,
            UiMessageSeverity::Success => self.success,
            UiMessageSeverity::Warning => self.warning,
            UiMessageSeverity::Error => self.error,
        }
    }
}

// ── message ──────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct UiStatusMessage {
    pub severity: UiMessageSeverity,
    pub source: UiMessageSource,
    pub text: String,
    pub created_at: Instant,
    pub expires_at: Instant,
    priority: u8,
}

impl UiStatusMessage {
    pub fn new(
        severity: UiMessageSeverity,
        source: UiMessageSource,
        text: String,
        now: Instant,
        durations: &UiStatusDurations,
    ) -> Self {
        let priority = message_priority(source, severity);
        let expires_at = now + durations.duration_for(severity);
        Self {
            severity,
            source,
            text,
            created_at: now,
            expires_at,
            priority,
        }
    }

    pub fn is_expired(&self, now: Instant) -> bool {
        now >= self.expires_at
    }
}

// ── arbitrator ───────────────────────────────────────────────────────

/// Priority single-slot status arbitrator.
///
/// Rules:
/// - Higher priority replaces lower priority (regardless of expiry).
/// - Same or lower priority replaces only if the current message has expired.
/// - Same source+severity+text is deduplicated (not re-published).
/// - Expired messages are cleared on query.
#[derive(Debug)]
pub struct StatusArbitrator {
    active: Option<UiStatusMessage>,
    durations: UiStatusDurations,
    /// Track last live IPC state to suppress repeated identical messages.
    last_live_ipc_text: Option<String>,
}

impl StatusArbitrator {
    pub fn new(durations: UiStatusDurations) -> Self {
        Self {
            active: None,
            durations,
            last_live_ipc_text: None,
        }
    }

    /// Publish a new status message. Returns `true` if the active message changed.
    pub fn publish(
        &mut self,
        severity: UiMessageSeverity,
        source: UiMessageSource,
        text: String,
        now: Instant,
    ) -> bool {
        // Live IPC deduplication: suppress identical repeated messages.
        if source == UiMessageSource::LiveIpc {
            if self.last_live_ipc_text.as_deref() == Some(&text) {
                // Same text — only publish if active has expired or is from
                // a different source (so we can reclaim the slot).
                if let Some(ref active) = self.active {
                    if active.source == UiMessageSource::LiveIpc && !active.is_expired(now) {
                        return false; // deduplicated
                    }
                }
            }
            self.last_live_ipc_text = Some(text.clone());
        }

        let msg = UiStatusMessage::new(severity, source, text, now, &self.durations);

        if let Some(ref active) = self.active {
            if !active.is_expired(now) && msg.priority < active.priority {
                return false; // suppressed: lower priority
            }
            // Same source+severity+text deduplication
            if active.source == msg.source
                && active.severity == msg.severity
                && active.text == msg.text
                && !active.is_expired(now)
            {
                return false; // deduplicated
            }
        }

        self.active = Some(msg);
        true
    }

    /// Get the currently active (non-expired) status message.
    pub fn active_status(&self, now: Instant) -> Option<&UiStatusMessage> {
        self.active.as_ref().filter(|m| !m.is_expired(now))
    }

    /// Get the active status text, or `None` if expired.
    pub fn active_text(&self, now: Instant) -> Option<&str> {
        self.active_status(now).map(|m| m.text.as_str())
    }

    /// Clear expired messages. Returns true if something was cleared.
    pub fn clear_expired(&mut self, now: Instant) -> bool {
        if self.active.as_ref().is_some_and(|m| m.is_expired(now)) {
            self.active = None;
            true
        } else {
            false
        }
    }

    /// Clear the live IPC dedup state (e.g., on reconnect state change).
    pub fn clear_live_ipc_dedup(&mut self) {
        self.last_live_ipc_text = None;
    }

    /// Clear the active message if it matches the given source.
    /// Higher-priority messages from other sources are preserved.
    pub fn clear_source(&mut self, source: UiMessageSource, _now: Instant) {
        if self.active.as_ref().is_some_and(|m| m.source == source) {
            self.active = None;
        }
    }

    /// Access durations config for external callers.
    pub fn durations(&self) -> &UiStatusDurations {
        &self.durations
    }
}

// ── tests ────────────────────────────────────────────────────────────

#[cfg(test)]
#[path = "status_arbitration_tests.rs"]
mod tests;
