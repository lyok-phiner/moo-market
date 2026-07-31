use std::collections::BTreeSet;

use super::{
    akg_autonomous::{ComplianceState, GovernanceAction},
    akg_metrics::MetricsSnapshot,
    akg_operating::ArchitectureMetric,
    akg_planning::EvolutionPlan,
    akg_trends::{MetricTrend, TrendDirection, TrendReport},
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct DashboardKpi {
    pub id: String,
    pub value: u64,
    pub trend: Option<TrendDirection>,
    pub evidence: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchitectureDashboard {
    pub kpis: BTreeSet<DashboardKpi>,
    pub health_score: u8,
    pub health_trend: TrendDirection,
    pub compliance: ComplianceState,
    pub action_count: usize,
    pub evolution_initiative_count: usize,
    pub executive_summary: String,
}

pub struct DashboardBuilder;

impl DashboardBuilder {
    pub fn build(
        metrics: &MetricsSnapshot,
        trends: &TrendReport,
        compliance: ComplianceState,
        actions: &BTreeSet<GovernanceAction>,
        evolution: &EvolutionPlan,
    ) -> ArchitectureDashboard {
        let trend_map: std::collections::BTreeMap<_, _> = trends
            .metrics
            .iter()
            .map(|trend| (&trend.metric_id, trend))
            .collect();
        let kpis = metrics
            .metrics
            .iter()
            .map(|metric| DashboardKpi {
                id: metric.id.clone(),
                value: metric.value,
                trend: trend_map
                    .get(&metric.id)
                    .map(|trend| trend.direction.clone()),
                evidence: metric.evidence.clone(),
            })
            .collect();
        ArchitectureDashboard {
            kpis,
            health_score: metrics.health_score,
            health_trend: trends.direction.clone(),
            compliance: compliance.clone(),
            action_count: actions.len(),
            evolution_initiative_count: evolution.initiatives.len(),
            executive_summary: format!(
                "Architecture health score {} with {:?} compliance and {:?} trend.",
                metrics.health_score, compliance, trends.direction
            ),
        }
    }
}

#[allow(dead_code)]
fn _metric_trend_shape<'a>(
    metric: &'a ArchitectureMetric,
    trend: &'a MetricTrend,
) -> (&'a str, &'a str) {
    (&metric.id, &trend.metric_id)
}
