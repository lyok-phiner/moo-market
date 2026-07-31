mod support;

use support::{
    akg::ArchitectureKnowledgeGraph,
    akg_gateway::{GatewayEndpoint, GatewayResponse, PlatformApiGateway},
    akg_services::PlatformServices,
    aos_kernel::{load_aos_kernel, repo_root},
};

fn gateway() -> PlatformApiGateway<'static> {
    let kernel = Box::leak(Box::new(load_aos_kernel(&repo_root()).unwrap()));
    let graph = Box::leak(Box::new(ArchitectureKnowledgeGraph::project(kernel)));
    let services = Box::leak(Box::new(PlatformServices::build(kernel, graph)));
    PlatformApiGateway::new(services)
}

#[test]
fn gateway_routes_all_platform_endpoints() {
    let gateway = gateway();
    assert!(matches!(
        gateway.request(GatewayEndpoint::Metrics),
        GatewayResponse::Metrics(_)
    ));
    assert!(matches!(
        gateway.request(GatewayEndpoint::Trends),
        GatewayResponse::Trends(_)
    ));
    assert!(matches!(
        gateway.request(GatewayEndpoint::Governance),
        GatewayResponse::Governance(_)
    ));
    assert!(matches!(
        gateway.request(GatewayEndpoint::Reports),
        GatewayResponse::Reports(_)
    ));
    assert!(matches!(
        gateway.request(GatewayEndpoint::Publications),
        GatewayResponse::Publications(_)
    ));
    assert!(matches!(
        gateway.request(GatewayEndpoint::Continuous),
        GatewayResponse::Continuous(_)
    ));
    assert!(matches!(
        gateway.request(GatewayEndpoint::Snapshot),
        GatewayResponse::Snapshot(_)
    ));
}

#[test]
fn gateway_responses_are_deterministic_and_read_only() {
    let gateway = gateway();
    assert_eq!(
        gateway.request(GatewayEndpoint::Snapshot),
        gateway.request(GatewayEndpoint::Snapshot)
    );
    match gateway.request(GatewayEndpoint::Metrics) {
        GatewayResponse::Metrics(metrics) => assert!(metrics
            .metrics
            .iter()
            .all(|metric| !metric.evidence.is_empty())),
        _ => unreachable!(),
    }
}
