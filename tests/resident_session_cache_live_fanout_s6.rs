//! S6 regression: live OpenD fanout must preserve the S4 resident dual-run mirror.

use std::{fs, path::PathBuf};

#[test]
fn live_quote_and_k1m_fanout_mirror_after_legacy_cache_write() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let source =
        fs::read_to_string(root.join("crates/moo-daemon-core/src/daemon/service_fanout.rs"))
            .unwrap();
    let quote_write = source.find("self.snapshots.update(quote.clone())").unwrap();
    let quote_mirror = source
        .find("market_data.mirror_quote(&quote)")
        .expect("live quote fanout must mirror resident session cache");
    let candle_write = source
        .find("self.candles_cache.insert(key.clone(), result.clone())")
        .unwrap();
    let candle_mirror = source
        .find("market_data.mirror_k1m(&result)")
        .expect("live K1M fanout must mirror resident session cache");
    assert!(
        quote_write < quote_mirror,
        "legacy quote write remains authority"
    );
    assert!(
        candle_write < candle_mirror,
        "legacy candle write remains authority"
    );
}
