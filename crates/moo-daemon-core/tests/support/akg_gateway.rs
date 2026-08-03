use super::{akg_platform::PlatformSnapshot, akg_services::PlatformServices};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GatewayEndpoint {
    Metrics,
    Trends,
    Governance,
    Reports,
    Publications,
    Continuous,
    Snapshot,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GatewayResponse {
    Metrics(super::akg_metrics::MetricsSnapshot),
    Trends(super::akg_trends::TrendReport),
    Governance(super::akg_autonomous::AutonomousGovernanceResult),
    Reports(super::akg_reporting::IntelligenceReports),
    Publications(super::akg_publishing::PublicationBundle),
    Continuous(super::akg_continuous::ContinuousIntelligenceState),
    Snapshot(Box<PlatformSnapshot>),
}

pub struct PlatformApiGateway<'a> {
    services: &'a PlatformServices<'a>,
}

impl<'a> PlatformApiGateway<'a> {
    pub fn new(services: &'a PlatformServices<'a>) -> Self {
        Self { services }
    }

    pub fn request(&self, endpoint: GatewayEndpoint) -> GatewayResponse {
        let snapshot = self.services.snapshot();
        match endpoint {
            GatewayEndpoint::Metrics => GatewayResponse::Metrics(snapshot.metrics.clone()),
            GatewayEndpoint::Trends => GatewayResponse::Trends(snapshot.trends.clone()),
            GatewayEndpoint::Governance => GatewayResponse::Governance(snapshot.autonomous.clone()),
            GatewayEndpoint::Reports => GatewayResponse::Reports(snapshot.reports.clone()),
            GatewayEndpoint::Publications => {
                GatewayResponse::Publications(snapshot.publications.clone())
            }
            GatewayEndpoint::Continuous => GatewayResponse::Continuous(snapshot.continuous.clone()),
            GatewayEndpoint::Snapshot => GatewayResponse::Snapshot(Box::new(snapshot.clone())),
        }
    }
}
