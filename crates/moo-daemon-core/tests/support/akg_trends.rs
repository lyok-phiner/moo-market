use std::collections::BTreeSet;

use super::akg_metrics::{CanonicalMetric, MetricBand, MetricsSnapshot};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum TrendDirection {
    Improving,
    Stable,
    Degrading,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct MetricTrend {
    pub metric_id: String,
    pub previous: u64,
    pub current: u64,
    pub delta: i128,
    pub direction: TrendDirection,
    pub evidence: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrendReport {
    pub previous_health_score: u8,
    pub current_health_score: u8,
    pub health_delta: i16,
    pub direction: TrendDirection,
    pub metrics: BTreeSet<MetricTrend>,
    pub evidence_revision: String,
}

pub struct TrendAnalyzer;

impl TrendAnalyzer {
    pub fn compare(previous: &MetricsSnapshot, current: &MetricsSnapshot) -> TrendReport {
        let mut metrics = BTreeSet::new();
        let previous_map: std::collections::BTreeMap<_, _> =
            previous.metrics.iter().map(|m| (&m.id, m)).collect();
        for metric in &current.metrics {
            let prior = previous_map.get(&metric.id).copied().unwrap_or(metric);
            metrics.insert(MetricTrend {
                metric_id: metric.id.clone(),
                previous: prior.value,
                current: metric.value,
                delta: i128::from(metric.value) - i128::from(prior.value),
                direction: direction(prior.value, metric.value),
                evidence: metric.evidence.clone(),
            });
        }
        let health_delta = i16::from(current.health_score) - i16::from(previous.health_score);
        TrendReport {
            previous_health_score: previous.health_score,
            current_health_score: current.health_score,
            health_delta,
            direction: direction(previous.health_score.into(), current.health_score.into()),
            metrics,
            evidence_revision: current.evidence_revision.clone(),
        }
    }
}

fn direction(previous: u64, current: u64) -> TrendDirection {
    match current.cmp(&previous) {
        std::cmp::Ordering::Greater => TrendDirection::Improving,
        std::cmp::Ordering::Less => TrendDirection::Degrading,
        std::cmp::Ordering::Equal => TrendDirection::Stable,
    }
}

#[allow(dead_code)]
fn _metric_shape(metric: &CanonicalMetric) -> (&str, &MetricBand) {
    (&metric.id, &metric.band)
}
