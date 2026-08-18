//! 000R.3 — dual-run-only Canonical Product Registry equivalence.

use moo_domain::{
    CanonicalProductPayload, CanonicalProductRegistry, Market, ProductKind, Security,
    TimelineAcquisitionState, TimelineDataset, TimelineDatasetKey, TimelineDatasetSource,
    TimelineInterval, TimelineSessionScope,
};

#[test]
fn legacy_quote_timeline_kline_and_membership_map_to_exact_canonical_products() {
    let security = Security::new(Market::Us, "AAPL");
    let quote = moo_domain::BasicQuote {
        security: security.clone(),
        name: Some("Apple".into()),
        is_suspended: false,
        cur_price: 200.0,
        last_close_price: 199.0,
        open_price: 198.0,
        high_price: 201.0,
        low_price: 197.0,
        volume: 10,
        turnover: 20.0,
        turnover_rate: 1.0,
        amplitude: 2.0,
        update_time: Some("2026-08-03 10:00:00".into()),
        update_timestamp: Some(1.0),
    };
    let timeline = TimelineDataset {
        key: TimelineDatasetKey {
            symbol: security.clone(),
            requested_trading_date: "2026-08-03".into(),
            interval: TimelineInterval::OneMinute,
            session_scope: TimelineSessionScope::Regular,
        },
        bars: vec![],
        forming_bar: None,
        canonical: moo_domain::CanonicalMinuteSeriesMeta::for_timeline(
            &TimelineDatasetKey {
                symbol: security.clone(),
                requested_trading_date: "2026-08-03".into(),
                interval: TimelineInterval::OneMinute,
                session_scope: TimelineSessionScope::Regular,
            },
            moo_domain::CanonicalSessionState::Historical,
            9,
            None,
            "test",
            4,
        ),
        represented_trading_date: Some("2026-08-03".into()),
        session: None,
        generation: 4,
        revision: 9,
        completed_revision: 9,
        live_revision: 0,
        source: TimelineDatasetSource::MemoryCache,
        acquisition_state: TimelineAcquisitionState::Ready,
        points: vec![],
        first_timestamp: None,
        last_timestamp: None,
    };
    let candles = moo_domain::GetCandlesResult {
        security: security.clone(),
        period: moo_domain::KlinePeriod::Min1,
        candles: vec![],
        update_time: None,
        freshness: None,
    };
    let membership = moo_domain::WatchlistSnapshot::empty();

    let mut registry = CanonicalProductRegistry::default();
    let quote_product = registry.adapt_quote(&quote, 4, 7).unwrap();
    let timeline_product = registry.adapt_timeline(&timeline, 4).unwrap();
    let kline_product = registry.adapt_kline(&candles, "2026-08-03", 4, 2).unwrap();
    let membership_product = registry
        .adapt_membership("RustTest", &membership, 4, 1)
        .unwrap();

    assert_eq!(quote_product.product_id.kind, ProductKind::CanonicalQuote);
    assert_eq!(
        timeline_product.product_id.kind,
        ProductKind::CanonicalTimeline
    );
    assert_eq!(kline_product.product_id.kind, ProductKind::CanonicalKline);
    assert_eq!(
        membership_product.product_id.kind,
        ProductKind::CanonicalMembership
    );
    assert_eq!(
        registry.get(&quote_product.product_id).unwrap().payload,
        Some(CanonicalProductPayload::Quote(quote))
    );
    assert_eq!(
        registry.get(&timeline_product.product_id).unwrap().payload,
        Some(CanonicalProductPayload::Timeline(timeline))
    );
    assert_eq!(
        registry.get(&kline_product.product_id).unwrap().payload,
        Some(CanonicalProductPayload::Kline(candles))
    );
    assert_eq!(
        registry
            .get(&membership_product.product_id)
            .unwrap()
            .payload,
        Some(CanonicalProductPayload::Membership(membership))
    );
}

#[test]
fn repeated_legacy_mapping_is_a_dual_run_noop_and_legacy_value_is_never_mutated() {
    let security = Security::new(Market::Us, "MSFT");
    let quote = moo_domain::BasicQuote {
        security,
        name: None,
        is_suspended: false,
        cur_price: 1.0,
        last_close_price: 1.0,
        open_price: 1.0,
        high_price: 1.0,
        low_price: 1.0,
        volume: 0,
        turnover: 0.0,
        turnover_rate: 0.0,
        amplitude: 0.0,
        update_time: None,
        update_timestamp: None,
    };
    let mut registry = CanonicalProductRegistry::default();
    let first = registry.adapt_quote(&quote, 1, 1).unwrap();
    let second = registry.adapt_quote(&quote, 1, 1).unwrap();
    assert_eq!(first, second);
    assert_eq!(registry.len(), 1);
    assert_eq!(quote.cur_price, 1.0);
}
