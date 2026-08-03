use std::collections::BTreeSet;

use super::akg_unified_services::{UnifiedService, UnifiedServicesReport};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnifiedServiceRegistry {
    pub entries: BTreeSet<UnifiedService>,
    pub deterministic: bool,
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnifiedRegistryReport {
    pub registry: UnifiedServiceRegistry,
    pub discovered: usize,
    pub evidence_continuous: bool,
    pub authority_preserved: bool,
    pub summary: String,
}

impl UnifiedServiceRegistry {
    pub fn build(services: &UnifiedServicesReport) -> UnifiedRegistryReport {
        let entries = services.services.iter().cloned().collect::<BTreeSet<_>>();
        let evidence_continuous =
            services.evidence_continuous && entries.iter().all(|entry| !entry.evidence.is_empty());
        let authority_preserved = entries.iter().all(|entry| entry.authority == "AOS Kernel");
        let registry = UnifiedServiceRegistry {
            entries,
            deterministic: true,
            read_only: true,
        };
        UnifiedRegistryReport {
            discovered: registry.entries.len(),
            evidence_continuous,
            authority_preserved,
            summary: if evidence_continuous && authority_preserved {
                "Unified service registry is complete and evidence-backed.".into()
            } else {
                "Unified service registry requires review.".into()
            },
            registry,
        }
    }

    pub fn discover(&self, domain: &str) -> BTreeSet<UnifiedService> {
        self.entries
            .iter()
            .filter(|entry| entry.domain == domain)
            .cloned()
            .collect()
    }
}
