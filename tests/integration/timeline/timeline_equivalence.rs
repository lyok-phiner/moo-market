#[path = "../../support/mod.rs"]
mod support;

use moo::timeline_normalization::{
    normalize_timeline_bars, TimelineNormalizationRequest, TimelineSessionSpec,
};
use support::{
    timeline_equivalence::compare_strict_points, timeline_fixtures,
    timeline_legacy_reference::legacy_convert_candles,
};

#[test]
fn valid_inputs_are_strictly_equal_to_frozen_legacy_reference() {
    let session = TimelineSessionSpec::us_rth();
    for candles in [
        timeline_fixtures::valid_single_bar(),
        timeline_fixtures::valid_multiple_bars(),
    ] {
        let legacy = legacy_convert_candles(&candles).unwrap();
        let symbol = timeline_fixtures::security();
        let migrated = normalize_timeline_bars(&TimelineNormalizationRequest {
            symbol: &symbol,
            selected_date: chrono::NaiveDate::from_ymd_opt(2026, 7, 28).unwrap(),
            session: session.clone(),
            bars: &candles,
        })
        .unwrap();
        let migrated_points = migrated
            .points
            .into_iter()
            .map(|point| point.timeline_point)
            .collect::<Vec<_>>();
        let result = compare_strict_points(&legacy.points, &migrated_points, &session);
        assert!(result.is_strict_equal(), "{result:?}");
    }
}

#[test]
fn normalizer_preserves_duplicate_last_valid_source_occurrence() {
    let symbol = timeline_fixtures::security();
    let result = normalize_timeline_bars(&TimelineNormalizationRequest {
        symbol: &symbol,
        selected_date: chrono::NaiveDate::from_ymd_opt(2026, 7, 28).unwrap(),
        session: TimelineSessionSpec::us_rth(),
        bars: &timeline_fixtures::duplicate_different_value(),
    })
    .unwrap();
    assert_eq!(result.points[0].timeline_point.price, "101");
    assert_eq!(result.evidence.duplicate_count, 1);
}
