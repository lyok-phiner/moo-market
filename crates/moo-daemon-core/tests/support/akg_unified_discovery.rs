use super::{akg_unified_catalog::UnifiedCatalogReport, akg_unified_services::UnifiedService};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnifiedDiscoveryReport {
    pub matches: Vec<UnifiedService>,
    pub query: String,
    pub deterministic: bool,
    pub read_only: bool,
    pub evidence_continuous: bool,
    pub authority_preserved: bool,
    pub summary: String,
}

pub struct UnifiedServiceDiscovery;

impl UnifiedServiceDiscovery {
    pub fn discover(catalog: &UnifiedCatalogReport, query: &str) -> UnifiedDiscoveryReport {
        let mut matches = catalog
            .catalog
            .by_domain
            .values()
            .flatten()
            .filter(|service| service.id == query || service.domain == query)
            .cloned()
            .collect::<Vec<_>>();
        matches.sort_by(|left, right| left.id.cmp(&right.id));
        let evidence_continuous = catalog.evidence_continuous
            && matches.iter().all(|service| !service.evidence.is_empty());
        let authority_preserved = catalog.authority_preserved
            && matches
                .iter()
                .all(|service| service.authority == "AOS Kernel");
        UnifiedDiscoveryReport {
            matches,
            query: query.into(),
            deterministic: true,
            read_only: true,
            evidence_continuous,
            authority_preserved,
            summary: if evidence_continuous && authority_preserved {
                "Unified service discovery is deterministic and evidence-backed.".into()
            } else {
                "Unified service discovery requires review.".into()
            },
        }
    }

    pub fn all(catalog: &UnifiedCatalogReport) -> UnifiedDiscoveryReport {
        let mut matches = catalog
            .catalog
            .by_domain
            .values()
            .flatten()
            .cloned()
            .collect::<Vec<_>>();
        matches.sort_by(|left, right| left.id.cmp(&right.id));
        UnifiedDiscoveryReport {
            matches,
            query: "*".into(),
            deterministic: true,
            read_only: true,
            evidence_continuous: catalog.evidence_continuous,
            authority_preserved: catalog.authority_preserved,
            summary: "Unified service discovery returned the complete deterministic catalog."
                .into(),
        }
    }
}
