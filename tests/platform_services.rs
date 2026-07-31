mod support;

use support::{
    akg::ArchitectureKnowledgeGraph,
    akg_services::{
        ContinuousService, GovernanceService, MetricsService, PlatformServices, PublishingService,
        ReportingService, TrendService,
    },
    aos_kernel::{load_aos_kernel, repo_root},
};

fn services() -> PlatformServices<'static> {
    let kernel = Box::leak(Box::new(load_aos_kernel(&repo_root()).unwrap()));
    let graph = Box::leak(Box::new(ArchitectureKnowledgeGraph::project(kernel)));
    PlatformServices::build(kernel, graph)
}

#[test]
fn service_interfaces_expose_all_platform_capabilities() {
    let services = services();
    assert!(!services.metrics().metrics.is_empty());
    assert!(!services.trends().metrics.is_empty());
    assert!(services.governance().evolution_plan.governance_consistent);
    assert!(!services.reports().executive.summary.is_empty());
    assert_eq!(services.publications().artifacts.len(), 2);
    assert_eq!(services.continuous().refreshes.len(), 2);
}

#[test]
fn service_layer_is_deterministic_and_read_only() {
    let first = services();
    let second = services();
    assert_eq!(first.snapshot(), second.snapshot());
}
