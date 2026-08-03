//! Resident Product cache dual-run mirrors and bounded snapshot replay journal.

use super::{service_core::Inner, DaemonService};

pub(super) fn mirror_membership(
    inner: &mut Inner,
    group_name: &str,
    membership: &crate::WatchlistSnapshot,
    revision: u64,
) {
    let date = crate::daemon::runtime_policy::today_date_string();
    let Ok(envelope) = inner
        .market_data
        .product_registry
        .adapt_membership_for_date(group_name, membership, &date, 1, revision)
    else {
        return;
    };
    write_current(inner, &date, envelope);
}

pub(super) fn mirror_quote(inner: &mut Inner, quote: &crate::BasicQuote) {
    let date = crate::daemon::runtime_policy::today_date_string();
    let revision = quote.update_timestamp.unwrap_or_default() as u64;
    let Ok(envelope) = inner
        .market_data
        .product_registry
        .adapt_quote_for_date(quote, &date, 1, revision)
    else {
        return;
    };
    write_current(inner, &date, envelope);
}

pub(super) fn mirror_timeline(inner: &mut Inner, dataset: &moo_domain::TimelineDataset) {
    let date = dataset.key.requested_trading_date.clone();
    let Ok(envelope) = inner
        .market_data
        .product_registry
        .adapt_timeline(dataset, 1)
    else {
        return;
    };
    write_current(inner, &date, envelope);
}

pub(super) fn mirror_k1m(inner: &mut Inner, result: &crate::GetCandlesResult) {
    if result.period != crate::KlinePeriod::Min1 {
        return;
    }
    super::service_resident_minutebar::mirror_completed_k1m(inner, result);
    let Some(first) = result.candles.first() else {
        return;
    };
    let Some(date) = first.time.get(..10) else {
        return;
    };
    let revision = result.candles.len() as u64;
    let Ok(envelope) = inner
        .market_data
        .product_registry
        .adapt_kline(result, date, 1, revision)
    else {
        return;
    };
    write_current(inner, date, envelope);
}

impl DaemonService {
    /// Captures manifest and fence under one lock, then replays updates strictly
    /// after the snapshot fence from the bounded resident journal.
    pub async fn resident_manifest_snapshot(
        &self,
        after_sequence: Option<u64>,
    ) -> (
        moo_domain::ResidentManifest<moo_domain::CanonicalProductPayload>,
        u64,
        moo_domain::ResidentReplay<moo_domain::CanonicalProductPayload>,
    ) {
        let inner = self.inner.lock().await;
        let manifest = inner.market_data.resident_session_cache.manifest();
        let fence = inner.market_data.resident_replay.fence();
        let replay = inner
            .market_data
            .resident_replay
            .replay_after(after_sequence.unwrap_or(fence), 4_096);
        (manifest, fence, replay)
    }
}

pub(super) fn write_current(
    inner: &mut Inner,
    date: &str,
    envelope: moo_domain::ProductEnvelope<moo_domain::CanonicalProductPayload>,
) {
    if let Some(previous_date) = inner
        .market_data
        .resident_session_cache
        .current_date()
        .filter(|previous| *previous != date)
        .map(str::to_owned)
    {
        let _ = inner
            .market_data
            .resident_session_cache
            .promote_current(&previous_date);
    }
    let outcome = inner
        .market_data
        .resident_session_cache
        .write_current(date, envelope.clone());
    if matches!(
        outcome,
        moo_domain::ResidentCacheWrite::Applied | moo_domain::ResidentCacheWrite::Correction
    ) {
        inner.market_data.resident_replay.append(date, envelope);
    }
}
