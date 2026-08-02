//! Legacy-authoritative timeline view with R8/R9 Product diagnostics.
//!
//! The Product cache can be selected only under the explicit R9 pilot gate and
//! only after exact equivalence; all other cases return the legacy snapshot.

use crate::{api::TimelineView, MarketDataFeed, Security};

use super::DaemonService;

impl DaemonService {
    pub async fn timeline_view(&self, security: Security) -> TimelineView {
        let mut inner = self.inner.lock().await;
        let requested = inner
            .feed_leases
            .has_active_lease(&security, &MarketDataFeed::Timeline);
        let legacy_snapshot = inner
            .timeline_repository
            .iter()
            .find(|(key, _)| key.symbol == security)
            .and_then(|(key, _)| inner.timeline_repository.snapshot(key));
        let legacy_key = inner
            .timeline_repository
            .iter()
            .find(|(key, _)| key.symbol == security)
            .map(|(key, _)| key.clone());
        let product_snapshot = legacy_key.as_ref().and_then(|key| {
            super::service_product_cache_mirror::read_owner_timeline_if_enabled(
                &mut inner,
                key,
                legacy_snapshot.as_ref(),
            )
        });
        drop(inner);
        super::service_product_cache_mirror::shadow_compare_legacy_timeline_view(self, &security)
            .await;
        let snapshot = product_snapshot.or(legacy_snapshot);
        let timeline = snapshot.as_ref().map(|s| crate::GetTimelineResult {
            security: s.symbol.clone(),
            points: s.points.clone(),
            update_time: None,
            freshness: None,
            session: s.session.clone(),
        });
        crate::daemon::view::timeline_view(security, timeline.as_ref(), requested)
    }
}
