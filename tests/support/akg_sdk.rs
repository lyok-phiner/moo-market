use super::akg_gateway::{GatewayEndpoint, GatewayResponse, PlatformApiGateway};

pub struct SdkClient<'a> {
    gateway: &'a PlatformApiGateway<'a>,
}

impl<'a> SdkClient<'a> {
    pub fn new(gateway: &'a PlatformApiGateway<'a>) -> Self {
        Self { gateway }
    }
    pub fn metrics(&self) -> super::akg_metrics::MetricsSnapshot {
        match self.gateway.request(GatewayEndpoint::Metrics) {
            GatewayResponse::Metrics(value) => value,
            _ => unreachable!(),
        }
    }
    pub fn trends(&self) -> super::akg_trends::TrendReport {
        match self.gateway.request(GatewayEndpoint::Trends) {
            GatewayResponse::Trends(value) => value,
            _ => unreachable!(),
        }
    }
    pub fn governance(&self) -> super::akg_autonomous::AutonomousGovernanceResult {
        match self.gateway.request(GatewayEndpoint::Governance) {
            GatewayResponse::Governance(value) => value,
            _ => unreachable!(),
        }
    }
    pub fn reports(&self) -> super::akg_reporting::IntelligenceReports {
        match self.gateway.request(GatewayEndpoint::Reports) {
            GatewayResponse::Reports(value) => value,
            _ => unreachable!(),
        }
    }
    pub fn publications(&self) -> super::akg_publishing::PublicationBundle {
        match self.gateway.request(GatewayEndpoint::Publications) {
            GatewayResponse::Publications(value) => value,
            _ => unreachable!(),
        }
    }
    pub fn continuous(&self) -> super::akg_continuous::ContinuousIntelligenceState {
        match self.gateway.request(GatewayEndpoint::Continuous) {
            GatewayResponse::Continuous(value) => value,
            _ => unreachable!(),
        }
    }
}
