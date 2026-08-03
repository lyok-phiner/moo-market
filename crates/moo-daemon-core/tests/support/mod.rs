#![allow(dead_code)]

pub mod akg;
pub mod akg_assurance;
pub mod akg_autonomous;
pub mod akg_collaboration;
pub mod akg_compliance;
pub mod akg_continuous;
pub mod akg_coordination;
pub mod akg_dashboard;
pub mod akg_distribution;
pub mod akg_ecosystem;
pub mod akg_ecosystem_governance;
pub mod akg_ecosystem_model;
pub mod akg_excellence;
pub mod akg_execution;
pub mod akg_extensions;
pub mod akg_federation;
pub mod akg_gateway;
pub mod akg_governance;
pub mod akg_governance_compliance;
pub mod akg_governance_excellence;
pub mod akg_governance_lifecycle;
pub mod akg_governance_observability;
pub mod akg_governance_optimization;
pub mod akg_governance_policy;
pub mod akg_insights;
pub mod akg_intelligence_governance;
pub mod akg_knowledge;
pub mod akg_lifecycle;
pub mod akg_lifecycle_assurance;
pub mod akg_lifecycle_coordination;
pub mod akg_lifecycle_observability;
pub mod akg_lifecycle_optimization;
pub mod akg_lifecycle_planning;
pub mod akg_lifecycle_scheduling;
pub mod akg_metrics;
pub mod akg_observability;
pub mod akg_operating;
pub mod akg_operations;
pub mod akg_optimization;
pub mod akg_planning;
pub mod akg_platform;
pub mod akg_platform_assurance;
pub mod akg_platform_coordination;
pub mod akg_platform_excellence;
pub mod akg_platform_integration;
pub mod akg_platform_lifecycle;
pub mod akg_platform_orchestration;
pub mod akg_platform_services_integration;
pub mod akg_publishing;
pub mod akg_query;
pub mod akg_reporting;
pub mod akg_scheduling;
pub mod akg_sdk;
pub mod akg_services;
pub mod akg_trends;
pub mod akg_trust;
pub mod akg_unified_assurance;
pub mod akg_unified_catalog;
pub mod akg_unified_discovery;
pub mod akg_unified_excellence;
pub mod akg_unified_orchestration;
pub mod akg_unified_registry;
pub mod akg_unified_services;
pub mod aos_kernel;
pub mod repository_metadata;
pub mod timeline_equivalence;
pub mod timeline_fixtures;
pub mod timeline_legacy_reference;

use std::{
    fs,
    path::{Component, Path, PathBuf},
};

pub const FIXTURE_ROOT: &str = "tests/fixtures";

#[derive(Debug, Clone)]
pub struct FixtureLoader {
    root: PathBuf,
}

impl FixtureLoader {
    pub fn new() -> Self {
        Self {
            root: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(FIXTURE_ROOT),
        }
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn path(&self, relative: impl AsRef<Path>) -> PathBuf {
        let relative = relative.as_ref();
        assert!(!relative.is_absolute());
        assert!(
            relative
                .components()
                .all(|c| !matches!(c, Component::ParentDir)),
            "fixture path must not escape the fixture root"
        );
        self.root.join(relative)
    }
    pub fn require(&self, relative: impl AsRef<Path>) -> PathBuf {
        let path = self.path(relative);
        assert!(
            path.is_file(),
            "required fixture is missing: {}",
            path.display()
        );
        path
    }
    pub fn read_to_string(&self, relative: impl AsRef<Path>) -> String {
        let path = self.require(relative);
        fs::read_to_string(&path).unwrap_or_else(|error| panic!("failed to read fixture: {error}"))
    }
}
