use prost::Message;

use crate::{api::Security, proto, MooError};

use super::{market_state::from_proto_security, OpendRateLimitKey, OpendRequester};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubscriptionEntry {
    pub sub_type: i32,
    pub securities: Vec<Security>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubscriptionStatus {
    pub total_used_quota: i32,
    pub remain_quota: i32,
    pub current_connection_used_quota: i32,
    pub current_connection: Vec<SubscriptionEntry>,
}

pub async fn get_subscription_status(
    requester: &OpendRequester,
) -> Result<SubscriptionStatus, MooError> {
    let request = proto::qot_get_sub_info::Request {
        c2s: proto::qot_get_sub_info::C2s {
            is_req_all_conn: Some(false),
            header: None,
        },
    };
    let packet = requester
        .request(
            OpendRateLimitKey::QuoteSub,
            super::protocol_ids::QOT_GET_SUB_INFO,
            request.encode_to_vec(),
        )
        .await?;
    let response = proto::qot_get_sub_info::Response::decode(packet.body)
        .map_err(|error| MooError::ProtobufDecode(error.to_string()))?;
    if response.ret_type != proto::common::RetType::Succeed as i32 {
        return Err(MooError::opend_rejected(
            "Qot_GetSubInfo",
            response.ret_type,
            response.ret_msg,
        ));
    }
    let s2c = response
        .s2c
        .ok_or_else(|| MooError::UnexpectedResponse("Qot_GetSubInfo missing s2c".into()))?;
    let own = s2c
        .conn_sub_info_list
        .into_iter()
        .find(|connection| connection.is_own_conn_data);
    let current_connection_used_quota = own.as_ref().map_or(0, |value| value.used_quota);
    let current_connection = own
        .map(|connection| {
            connection
                .sub_info_list
                .into_iter()
                .map(|entry| SubscriptionEntry {
                    sub_type: entry.sub_type,
                    securities: entry
                        .security_list
                        .into_iter()
                        .map(from_proto_security)
                        .collect(),
                })
                .collect()
        })
        .unwrap_or_default();
    tracing::info!(
        total_used_quota = s2c.total_used_quota,
        remain_quota = s2c.remain_quota,
        current_connection_used_quota,
        "PHASE016 stage=SUBSCRIPTION_STATE"
    );
    Ok(SubscriptionStatus {
        total_used_quota: s2c.total_used_quota,
        remain_quota: s2c.remain_quota,
        current_connection_used_quota,
        current_connection,
    })
}
