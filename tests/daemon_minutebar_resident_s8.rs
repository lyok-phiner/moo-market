//! S8 daemon-owned Canonical MinuteBar resident-production contracts.

use std::{fs, path::PathBuf};

fn source(path: &str) -> String {
    fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(path)).unwrap()
}

#[test]
fn daemon_produces_completed_k1m_bars_into_resident_cache_and_replay() {
    let producer = source("crates/moo-market-data-service/src/service_resident_minutebar.rs");
    let mirror = source("crates/moo-market-data-service/src/service_resident_session_cache.rs");
    assert!(producer.contains("adapt_minute_bar"));
    assert!(
        producer.contains("write_current(self, &date, envelope)")
            || producer.contains("write_current(service, &date, envelope)")
    );
    assert!(
        producer.contains("candles.pop()"),
        "latest K1M remains mutable"
    );
    assert!(mirror.contains("mirror_completed_k1m"));
    assert!(mirror.contains("resident_replay.append"));
}

#[test]
fn daemon_minutebars_do_not_take_rs1m_or_rendering_ownership() {
    let producer = source("crates/moo-market-data-service/src/service_resident_minutebar.rs");
    assert!(!producer.contains("SessionCache"));
    assert!(!producer.contains("RSStore"));
    assert!(!producer.contains("renderer"));
}

#[test]
fn bounded_ledger_is_explicit_for_correction_and_reconnect_idempotence() {
    let producer = source("crates/moo-market-data-service/src/service_resident_minutebar.rs");
    let core = source("crates/moo-market-data-service/src/market_data_service.rs");
    assert!(producer.contains("previous == bar"));
    assert!(producer.contains("MAX_MINUTE_BAR_LEDGER"));
    assert!(core.contains("minute_bar_ledger"));
}
