use std::sync::Arc;

use crate::{
    api::RawOpendResponse,
    opend::rate_limit::{OpendRateLimitKey, OpendRateLimitManager},
    transport::OpendTransport,
    MooError,
};

#[derive(Clone)]
pub struct OpendRequester {
    transport: Arc<OpendTransport>,
    rate_limits: Arc<OpendRateLimitManager>,
}

impl OpendRequester {
    pub fn new(transport: Arc<OpendTransport>, rate_limits: Arc<OpendRateLimitManager>) -> Self {
        Self {
            transport,
            rate_limits,
        }
    }

    pub fn transport(&self) -> &OpendTransport {
        self.transport.as_ref()
    }

    pub fn rate_limits(&self) -> &OpendRateLimitManager {
        self.rate_limits.as_ref()
    }

    pub async fn request(
        &self,
        key: OpendRateLimitKey,
        proto_id: u32,
        body: Vec<u8>,
    ) -> Result<crate::transport::codec::OpendPacket, MooError> {
        let decision = self.rate_limits.wait_for(key.clone()).await?;
        if matches!(key, OpendRateLimitKey::RawUnknownProtocol(_)) {
            tracing::warn!(
                proto_id,
                policy = decision.policy.kind,
                waited_ms = decision.waited.as_millis() as u64,
                "OpenD request uses unknown protocol rate-limit policy"
            );
        } else {
            tracing::debug!(
                proto_id,
                key = ?key,
                policy = decision.policy.kind,
                waited_ms = decision.waited.as_millis() as u64,
                "OpenD request rate-limit decision"
            );
        }
        self.transport.request(proto_id, body).await
    }

    pub async fn raw_request_limited(
        &self,
        key: OpendRateLimitKey,
        proto_id: u32,
        body: Vec<u8>,
    ) -> Result<RawOpendResponse, MooError> {
        let packet = self.request(key, proto_id, body).await?;
        Ok(RawOpendResponse {
            proto_id: packet.proto_id,
            serial_no: packet.serial_no,
            body: packet.body,
        })
    }
}
