//! S8 daemon-owned Canonical MinuteBar resident mirror.
//!
//! K_1M remains legacy-authoritative. This module converts only completed
//! regular-session K_1M candles after their legacy cache write and never feeds
//! any TUI cache or the RS1m pipeline.

use chrono::Datelike;
use moo_domain::{MarketDate, OneMinuteBar, ProductId, SessionId};

use super::{service_core::Inner, service_resident_session_cache::write_current};

const MAX_MINUTE_BAR_LEDGER: usize = 4_096;

pub(super) fn mirror_completed_k1m(inner: &mut Inner, result: &crate::GetCandlesResult) {
    if result.period != crate::KlinePeriod::Min1 {
        return;
    }
    let mut candles = result.candles.to_vec();
    candles.sort_by(|left, right| left.time.cmp(&right.time));
    if candles.len() == 1 {
        // UpdateKL commonly carries one mutable candle. The next minute makes
        // the previous pending candle completed; a same-minute update replaces
        // pending state; an older candle corrects an already-completed minute.
        let incoming = candles.pop().expect("one candle");
        let previous = inner
            .market_data
            .minute_bar_pending
            .remove(&result.security);
        match previous {
            Some(previous) if previous.time < incoming.time => {
                if let Some(bar) = completed_bar(&result.security, &previous) {
                    mirror_bar(inner, bar);
                }
                inner
                    .market_data
                    .minute_bar_pending
                    .insert(result.security.clone(), incoming);
            }
            Some(previous) if previous.time == incoming.time => {
                inner
                    .market_data
                    .minute_bar_pending
                    .insert(result.security.clone(), incoming);
            }
            Some(previous) => {
                if let Some(bar) = completed_bar(&result.security, &incoming) {
                    mirror_bar(inner, bar);
                }
                inner
                    .market_data
                    .minute_bar_pending
                    .insert(result.security.clone(), previous);
            }
            None => {
                inner
                    .market_data
                    .minute_bar_pending
                    .insert(result.security.clone(), incoming);
            }
        }
        return;
    }
    // Historical batches publish every completed candle except their last
    // mutable minute. The last candle becomes pending for later live rollover.
    let pending = candles.pop();
    for candle in candles {
        if let Some(bar) = completed_bar(&result.security, &candle) {
            mirror_bar(inner, bar);
        }
    }
    if let Some(pending) = pending {
        inner
            .market_data
            .minute_bar_pending
            .insert(result.security.clone(), pending);
    }
}

fn mirror_bar(inner: &mut Inner, bar: OneMinuteBar) {
    let date = bar.session_id.clone();
    // Derive the stable identity without mutating the persistent registry;
    // the ledger must assign a newer revision before a correction is adapted.
    let Ok(candidate) =
        moo_domain::CanonicalProductRegistry::default().adapt_minute_bar(&bar, &date, 1, 0)
    else {
        return;
    };
    let revision = inner
        .market_data
        .minute_bar_revision(&candidate.product_id, &bar);
    let Ok(envelope) = inner
        .market_data
        .product_registry
        .adapt_minute_bar(&bar, &date, 1, revision)
    else {
        return;
    };
    write_current(inner, &date, envelope);
}

fn completed_bar(security: &crate::Security, candle: &crate::CandleView) -> Option<OneMinuteBar> {
    let parsed = crate::timeline_normalization::parse_timestamp(&candle.time).ok()?;
    let session = SessionId::new(MarketDate::new(
        parsed.exchange_date.year(),
        parsed.exchange_date.month() as u8,
        parsed.exchange_date.day() as u8,
    ));
    crate::app::runtime::hydration::candle_to_one_minute_bar(security, candle, session)
        .ok()
        .map(|(bar, _)| bar)
}

impl super::market_data_service::MarketDataService {
    pub(super) fn minute_bar_revision(&mut self, id: &ProductId, bar: &OneMinuteBar) -> u64 {
        if let Some((previous, revision)) = self.minute_bar_ledger.get(id) {
            if previous == bar {
                return *revision;
            }
        }
        self.minute_bar_revision = self.minute_bar_revision.wrapping_add(1).max(1);
        let revision = self.minute_bar_revision;
        self.minute_bar_ledger
            .insert(id.clone(), (bar.clone(), revision));
        while self.minute_bar_ledger.len() > MAX_MINUTE_BAR_LEDGER {
            let key = self
                .minute_bar_ledger
                .keys()
                .next()
                .cloned()
                .expect("nonempty");
            self.minute_bar_ledger.remove(&key);
        }
        revision
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candle(time: &str, close: &str) -> crate::CandleView {
        crate::CandleView {
            time: time.into(),
            open: "100".into(),
            high: "101".into(),
            low: "99".into(),
            close: close.into(),
            volume: 10,
            turnover: None,
        }
    }

    #[test]
    fn converts_only_valid_regular_session_k1m_candles() {
        let security = crate::Security::new(crate::Market::Us, "AAPL");
        assert!(completed_bar(&security, &candle("2026-08-03 09:30:00", "100.5")).is_some());
        assert!(completed_bar(&security, &candle("2026-08-03 16:00:00", "100.5")).is_none());
        assert!(completed_bar(&security, &candle("invalid", "100.5")).is_none());
    }
}
