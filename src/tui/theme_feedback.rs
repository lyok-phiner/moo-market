use std::time::{Duration, Instant};

const THEME_FEEDBACK_TTL: Duration = Duration::from_secs(2);

#[derive(Debug, Clone)]
pub(super) struct ThemeFeedback {
    message: String,
    shown_at: Instant,
}

impl ThemeFeedback {
    pub(super) fn new(message: String) -> Self {
        Self {
            message,
            shown_at: Instant::now(),
        }
    }

    pub(super) fn visible_message(&self) -> Option<&str> {
        (self.shown_at.elapsed() < THEME_FEEDBACK_TTL).then_some(self.message.as_str())
    }
}
