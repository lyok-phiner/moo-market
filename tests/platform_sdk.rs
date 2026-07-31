mod support;

use support::{
    akg::ArchitectureKnowledgeGraph,
    akg_gateway::PlatformApiGateway,
    akg_sdk::SdkClient,
    akg_services::PlatformServices,
    aos_kernel::{load_aos_kernel, repo_root},
};

fn sdk() -> SdkClient<'static> {
    let kernel = Box::leak(Box::new(load_aos_kernel(&repo_root()).unwrap()));
    let graph = Box::leak(Box::new(ArchitectureKnowledgeGraph::project(kernel)));
    let services = Box::leak(Box::new(PlatformServices::build(kernel, graph)));
    let gateway = Box::leak(Box::new(PlatformApiGateway::new(services)));
    SdkClient::new(gateway)
}

#[test]
fn sdk_exposes_typed_bindings_for_all_endpoints() {
    let sdk = sdk();
    assert!(!sdk.metrics().metrics.is_empty());
    assert!(!sdk.trends().metrics.is_empty());
    assert!(sdk.governance().evolution_plan.governance_consistent);
    assert!(!sdk.reports().executive.summary.is_empty());
    assert_eq!(sdk.publications().artifacts.len(), 2);
    assert_eq!(sdk.continuous().refreshes.len(), 2);
}

#[test]
fn sdk_operations_are_deterministic_and_evidence_backed() {
    let sdk = sdk();
    assert_eq!(sdk.metrics(), sdk.metrics());
    assert!(sdk
        .metrics()
        .metrics
        .iter()
        .all(|metric| !metric.evidence.is_empty()));
    assert!(sdk
        .publications()
        .artifacts
        .iter()
        .all(|artifact| artifact.evidence_count > 0));
}
