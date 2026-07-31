mod support;

use std::collections::BTreeSet;
use support::{
    akg_metrics::{CanonicalMetric, MetricBand, MetricsSnapshot},
    akg_trends::{TrendAnalyzer, TrendDirection},
};

fn snapshot(score: u8, value: u64) -> MetricsSnapshot {
    MetricsSnapshot {
        metrics: [CanonicalMetric {
            id: "metric.example".into(),
            value,
            unit: "count".into(),
            band: MetricBand::Healthy,
            score,
            evidence: ["aos.example".into()].into_iter().collect(),
        }]
        .into_iter()
        .collect::<BTreeSet<_>>(),
        health_score: score,
        evidence_revision: "revision.example".into(),
    }
}

#[test]
fn improving_trend_is_detected_with_evidence() {
    let report = TrendAnalyzer::compare(&snapshot(50, 1), &snapshot(75, 2));
    assert_eq!(report.direction, TrendDirection::Improving);
    assert_eq!(report.health_delta, 25);
    assert!(report
        .metrics
        .iter()
        .all(|metric| !metric.evidence.is_empty()));
}

#[test]
fn stable_and_degrading_trends_are_deterministic() {
    let stable = TrendAnalyzer::compare(&snapshot(75, 2), &snapshot(75, 2));
    let degrading = TrendAnalyzer::compare(&snapshot(75, 2), &snapshot(50, 1));
    assert_eq!(stable.direction, TrendDirection::Stable);
    assert_eq!(degrading.direction, TrendDirection::Degrading);
    assert_eq!(
        degrading,
        TrendAnalyzer::compare(&snapshot(75, 2), &snapshot(50, 1))
    );
}
