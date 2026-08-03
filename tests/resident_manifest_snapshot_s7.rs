//! S7 resident manifest and snapshot/replay protocol contracts.

use std::collections::BTreeMap;

use moo::{
    ProductEnvelope, ProductId, ProductKind, ProductLayer, ProductQuality, ProductState,
    ResourceRevision,
};
use moo_domain::{
    CanonicalProductPayload, ResidentReplay, ResidentReplayJournal, ResidentSessionCache,
};

fn product(subject: &str, date: &str, revision: u64) -> ProductEnvelope<CanonicalProductPayload> {
    ProductEnvelope {
        product_id: ProductId::new(
            "canonical",
            ProductKind::CanonicalQuote,
            ProductLayer::Canonical,
            Some("US".into()),
            subject,
            Some(date.into()),
            None,
            BTreeMap::new(),
            1,
            None,
        )
        .unwrap(),
        revision: ResourceRevision::new(1, 1, 0, revision, None, 1, None),
        state: ProductState::Ready,
        quality: ProductQuality::default(),
        freshness_label: None,
        provenance: BTreeMap::new(),
        payload: None,
    }
}

#[test]
fn manifest_has_explicit_current_and_latest_completed_session_identities() {
    let mut cache = ResidentSessionCache::new(4);
    let current = product("US.AAPL", "2026-08-03", 1);
    cache.write_current("2026-08-03", current);
    assert!(cache.promote_current("2026-08-03"));
    cache.write_current("2026-08-04", product("US.QQQ", "2026-08-04", 1));
    let manifest = cache.manifest();
    assert_eq!(manifest.current_date.as_deref(), Some("2026-08-04"));
    assert_eq!(
        manifest.latest_completed_date.as_deref(),
        Some("2026-08-03")
    );
    assert_eq!(manifest.current.len(), 1);
    assert_eq!(manifest.latest_completed.len(), 1);
}

#[test]
fn replay_is_strictly_after_fence_and_eviction_requires_resync() {
    let mut journal = ResidentReplayJournal::new(2);
    assert_eq!(
        journal.append("2026-08-03", product("US.AAPL", "2026-08-03", 1)),
        1
    );
    assert_eq!(
        journal.append("2026-08-03", product("US.QQQ", "2026-08-03", 1)),
        2
    );
    assert_eq!(
        journal.append("2026-08-03", product("US.MSFT", "2026-08-03", 1)),
        3
    );
    match journal.replay_after(2, 8) {
        ResidentReplay::Complete { entries } => assert_eq!(
            entries.iter().map(|e| e.sequence).collect::<Vec<_>>(),
            vec![3]
        ),
        other => panic!("unexpected replay: {other:?}"),
    }
    assert!(matches!(
        journal.replay_after(0, 8),
        ResidentReplay::ResyncRequired {
            oldest_available_sequence: 2
        }
    ));
    assert!(matches!(
        journal.replay_after(4, 8),
        ResidentReplay::ResyncRequired { .. }
    ));
}
