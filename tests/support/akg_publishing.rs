use super::akg_reporting::IntelligenceReports;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishedArtifact {
    pub format: String,
    pub audience: String,
    pub content: String,
    pub evidence_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicationBundle {
    pub artifacts: Vec<PublishedArtifact>,
}

pub struct PublishingEngine;

impl PublishingEngine {
    pub fn publish(reports: &IntelligenceReports) -> PublicationBundle {
        let executive_evidence = reports.executive.evidence.len();
        let engineering_evidence = reports.engineering.evidence.len();
        let executive = format!(
            "# {}\n\n{}\n\nHealth score: {}\nCompliance: {}\nEvidence groups: {}\n",
            reports.executive.title,
            reports.executive.summary,
            reports.executive.health_score,
            reports.executive.compliance,
            executive_evidence
        );
        let engineering = format!(
            "# {}\n\nMetrics:\n{}\n\nTrends:\n{}\n\nEvidence groups: {}\n",
            reports.engineering.title,
            reports
                .engineering
                .metrics
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join("\n"),
            reports
                .engineering
                .trends
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join("\n"),
            engineering_evidence
        );
        PublicationBundle {
            artifacts: vec![
                PublishedArtifact {
                    format: "markdown".into(),
                    audience: "executive".into(),
                    content: executive,
                    evidence_count: executive_evidence,
                },
                PublishedArtifact {
                    format: "markdown".into(),
                    audience: "engineering".into(),
                    content: engineering,
                    evidence_count: engineering_evidence,
                },
            ],
        }
    }
}
