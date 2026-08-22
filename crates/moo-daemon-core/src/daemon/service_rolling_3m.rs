//! R3M-006 — Rolling 3-Minute lifecycle policy on `DaemonService`.
//!
//! Continuity rule: any confirmed OpenD connection-generation change
//! invalidates ALL rolling history exactly once, before the new-generation
//! client is installed (so no new-generation Basic Quote can be processed
//! against pre-gap history). Per-symbol timestamp gaps are handled inside
//! [`crate::daemon::rolling_3m::Rolling3mStore::update`].

use super::{DaemonService, Inner};

impl DaemonService {
    /// Called by the supervisor the moment a new OpenD connection generation
    /// is confirmed and before that generation's client is installed.
    ///
    /// Returns whether history was invalidated (exactly once per distinct
    /// generation; repeated callbacks for the same generation are no-ops so
    /// freshly warmed state is never destroyed by duplicate callbacks).
    pub async fn invalidate_rolling_3m_for_generation(&self, generation: u64) -> bool {
        let mut inner = self.inner.lock().await;
        let Inner {
            rolling_3m: store,
            rolling_3m_last_generation,
            ..
        } = &mut *inner;
        crate::daemon::rolling_3m::apply_generation_policy(
            store,
            rolling_3m_last_generation,
            generation,
        )
    }
}
