use std::collections::BTreeSet;

use super::akg_unified_services::UnifiedServicesReport;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct KnowledgeRecord {
    pub id: String,
    pub domain: String,
    pub statement: String,
    pub evidence: BTreeSet<String>,
    pub authority: String,
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnowledgeReport {
    pub records: Vec<KnowledgeRecord>,
    pub complete: bool,
    pub evidence_continuous: bool,
    pub deterministic: bool,
    pub read_only: bool,
    pub summary: String,
}

pub struct ArchitectureIntelligenceKnowledge;

impl ArchitectureIntelligenceKnowledge {
    pub fn build(services: &UnifiedServicesReport) -> KnowledgeReport {
        let mut records = services
            .services
            .iter()
            .map(|service| KnowledgeRecord {
                id: format!("knowledge.{}", service.id),
                domain: service.domain.clone(),
                statement: format!(
                    "{} is an accepted unified Architecture Intelligence service",
                    service.id
                ),
                evidence: service.evidence.clone(),
                authority: "AOS Kernel".into(),
                read_only: true,
            })
            .collect::<Vec<_>>();
        records.sort_by(|left, right| left.id.cmp(&right.id));
        let evidence_continuous = services.evidence_continuous
            && records.iter().all(|record| !record.evidence.is_empty());
        let complete = services.unified
            && evidence_continuous
            && records
                .iter()
                .all(|record| record.read_only && record.authority == "AOS Kernel");
        KnowledgeReport {
            records,
            complete,
            evidence_continuous,
            deterministic: true,
            read_only: true,
            summary: if complete {
                "Architecture Intelligence knowledge is complete and evidence-backed.".into()
            } else {
                "Architecture Intelligence knowledge requires review.".into()
            },
        }
    }
}
