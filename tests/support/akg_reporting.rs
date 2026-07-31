use std::collections::BTreeSet;

use super::{
    akg_dashboard::ArchitectureDashboard, akg_metrics::MetricsSnapshot, akg_trends::TrendReport,
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ReportEvidence {
    pub source: String,
    pub references: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutiveReport {
    pub title: String,
    pub summary: String,
    pub health_score: u8,
    pub compliance: String,
    pub evidence: BTreeSet<ReportEvidence>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineeringReport {
    pub title: String,
    pub metrics: BTreeSet<String>,
    pub trends: BTreeSet<String>,
    pub evidence: BTreeSet<ReportEvidence>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntelligenceReports {
    pub executive: ExecutiveReport,
    pub engineering: EngineeringReport,
}

pub struct ReportingEngine;

impl ReportingEngine {
    pub fn generate(
        dashboard: &ArchitectureDashboard,
        metrics: &MetricsSnapshot,
        trends: &TrendReport,
    ) -> IntelligenceReports {
        let metric_refs: BTreeSet<_> = dashboard
            .kpis
            .iter()
            .flat_map(|kpi| kpi.evidence.iter().cloned())
            .collect();
        let trend_refs: BTreeSet<_> = trends
            .metrics
            .iter()
            .flat_map(|trend| trend.evidence.iter().cloned())
            .collect();
        let mut evidence = BTreeSet::new();
        evidence.insert(ReportEvidence {
            source: "aoi.dashboard".into(),
            references: metric_refs.clone(),
        });
        evidence.insert(ReportEvidence {
            source: "aoi.metrics".into(),
            references: metrics
                .metrics
                .iter()
                .flat_map(|metric| metric.evidence.iter().cloned())
                .collect(),
        });
        evidence.insert(ReportEvidence {
            source: "aoi.trends".into(),
            references: trend_refs.clone(),
        });
        IntelligenceReports {
            executive: ExecutiveReport {
                title: "Architecture Intelligence Executive Report".into(),
                summary: dashboard.executive_summary.clone(),
                health_score: dashboard.health_score,
                compliance: format!("{:?}", dashboard.compliance),
                evidence: evidence.clone(),
            },
            engineering: EngineeringReport {
                title: "Architecture Intelligence Engineering Report".into(),
                metrics: dashboard
                    .kpis
                    .iter()
                    .map(|kpi| format!("{}={}", kpi.id, kpi.value))
                    .collect(),
                trends: trends
                    .metrics
                    .iter()
                    .map(|trend| {
                        format!("{}:{:?}:{}", trend.metric_id, trend.direction, trend.delta)
                    })
                    .collect(),
                evidence,
            },
        }
    }
}
