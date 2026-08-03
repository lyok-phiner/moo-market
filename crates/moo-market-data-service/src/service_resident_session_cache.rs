//! S4/S7 resident Product cache dual-run mirrors and bounded snapshot/replay.

use moo_domain::{
    BasicQuote, CanonicalProductPayload, GetCandlesResult, KlinePeriod, ProductEnvelope,
    ResidentCacheWrite, ResidentManifest, ResidentReplay, TimelineDataset, WatchlistSnapshot,
};

use crate::MarketDataService;

pub(crate) fn today_date_string() -> String {
    chrono::Utc::now().format("%Y-%m-%d").to_string()
}

impl MarketDataService {
    pub fn mirror_membership(
        &mut self,
        group_name: &str,
        membership: &WatchlistSnapshot,
        revision: u64,
    ) {
        let date = today_date_string();
        let Ok(envelope) = self
            .product_registry
            .adapt_membership_for_date(group_name, membership, &date, 1, revision)
        else {
            return;
        };
        write_current(self, &date, envelope);
    }

    pub fn mirror_quote(&mut self, quote: &BasicQuote) {
        let date = today_date_string();
        let revision = quote.update_timestamp.unwrap_or_default() as u64;
        let Ok(envelope) = self
            .product_registry
            .adapt_quote_for_date(quote, &date, 1, revision)
        else {
            return;
        };
        write_current(self, &date, envelope);
    }

    pub fn mirror_timeline(&mut self, dataset: &TimelineDataset) {
        let date = dataset.key.requested_trading_date.clone();
        let Ok(envelope) = self.product_registry.adapt_timeline(dataset, 1) else {
            return;
        };
        write_current(self, &date, envelope);
    }

    pub fn mirror_k1m(&mut self, result: &GetCandlesResult) {
        if result.period != KlinePeriod::Min1 {
            return;
        }
        self.mirror_completed_k1m(result);
        let Some(first) = result.candles.first() else {
            return;
        };
        let Some(date) = first.time.get(..10) else {
            return;
        };
        let revision = result.candles.len() as u64;
        let Ok(envelope) = self.product_registry.adapt_kline(result, date, 1, revision) else {
            return;
        };
        write_current(self, date, envelope);
    }

    /// Captures manifest and fence, then replays updates strictly after the
    /// snapshot fence from the bounded resident journal.
    pub fn resident_manifest_snapshot(
        &self,
        after_sequence: Option<u64>,
    ) -> (
        ResidentManifest<CanonicalProductPayload>,
        u64,
        ResidentReplay<CanonicalProductPayload>,
    ) {
        let manifest = self.resident_session_cache.manifest();
        let fence = self.resident_replay.fence();
        let replay = self
            .resident_replay
            .replay_after(after_sequence.unwrap_or(fence), 4_096);
        (manifest, fence, replay)
    }
}

pub(crate) fn write_current(
    service: &mut MarketDataService,
    date: &str,
    envelope: ProductEnvelope<CanonicalProductPayload>,
) {
    if let Some(previous_date) = service
        .resident_session_cache
        .current_date()
        .filter(|previous| *previous != date)
        .map(str::to_owned)
    {
        let _ = service
            .resident_session_cache
            .promote_current(&previous_date);
    }
    let outcome = service
        .resident_session_cache
        .write_current(date, envelope.clone());
    if matches!(
        outcome,
        ResidentCacheWrite::Applied | ResidentCacheWrite::Correction
    ) {
        service.resident_replay.append(date, envelope);
    }
}
