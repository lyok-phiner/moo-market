use std::collections::BTreeMap;

use super::akg_unified_registry::{UnifiedRegistryReport, UnifiedServiceRegistry};
use super::akg_unified_services::UnifiedService;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnifiedServiceCatalog {
    pub by_domain: BTreeMap<String, Vec<UnifiedService>>,
    pub deterministic: bool,
    pub read_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnifiedCatalogReport {
    pub catalog: UnifiedServiceCatalog,
    pub services: usize,
    pub domains: usize,
    pub evidence_continuous: bool,
    pub authority_preserved: bool,
    pub summary: String,
}

impl UnifiedServiceCatalog {
    pub fn build(registry: &UnifiedRegistryReport) -> UnifiedCatalogReport {
        let mut by_domain = BTreeMap::new();
        for entry in &registry.registry.entries {
            by_domain
                .entry(entry.domain.clone())
                .or_insert_with(Vec::new)
                .push(entry.clone());
        }
        let evidence_continuous = registry.evidence_continuous
            && by_domain
                .values()
                .flatten()
                .all(|entry| !entry.evidence.is_empty());
        let authority_preserved = registry.authority_preserved
            && by_domain
                .values()
                .flatten()
                .all(|entry| entry.authority == "AOS Kernel");
        let catalog = UnifiedServiceCatalog {
            by_domain,
            deterministic: true,
            read_only: true,
        };
        UnifiedCatalogReport {
            services: catalog.by_domain.values().map(Vec::len).sum(),
            domains: catalog.by_domain.len(),
            evidence_continuous,
            authority_preserved,
            summary: if evidence_continuous && authority_preserved {
                "Unified service catalog is complete and evidence-backed.".into()
            } else {
                "Unified service catalog requires review.".into()
            },
            catalog,
        }
    }

    pub fn domain(&self, domain: &str) -> &[UnifiedService] {
        self.by_domain.get(domain).map(Vec::as_slice).unwrap_or(&[])
    }
}

#[allow(dead_code)]
fn _registry(registry: &UnifiedRegistryReport) -> &UnifiedServiceRegistry {
    &registry.registry
}
