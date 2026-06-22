use prost::Message;

use crate::{
    api::{
        Market, Security, WatchlistGroup, WatchlistGroupType, WatchlistItem, WatchlistModifyOp,
        WatchlistSecurityType,
    },
    proto,
    transport::OpendTransport,
    MooError,
};

use super::market_state::{from_proto_security, to_proto_security};

pub const QOT_GET_USER_SECURITY_GROUP_PROTO_ID: u32 = 3202;
pub const QOT_GET_USER_SECURITY_PROTO_ID: u32 = 3201;
pub const QOT_MODIFY_USER_SECURITY_PROTO_ID: u32 = 3203;

pub async fn get_user_security_groups(
    transport: &OpendTransport,
) -> Result<Vec<WatchlistGroup>, MooError> {
    let request = build_get_user_security_group_request(
        proto::qot_get_user_security_group::GroupType::Custom as i32,
    );
    let packet = transport
        .request(
            QOT_GET_USER_SECURITY_GROUP_PROTO_ID,
            request.encode_to_vec(),
        )
        .await?;
    let response = proto::qot_get_user_security_group::Response::decode(packet.body)
        .map_err(|err| MooError::ProtobufDecode(err.to_string()))?;
    if response.ret_type != proto::common::RetType::Succeed as i32 {
        return Err(MooError::UnexpectedResponse(
            response.ret_msg.unwrap_or_else(|| {
                format!("Qot_GetUserSecurityGroup retType={}", response.ret_type)
            }),
        ));
    }
    let s2c = response.s2c.ok_or_else(|| {
        MooError::UnexpectedResponse("Qot_GetUserSecurityGroup missing s2c".into())
    })?;
    Ok(s2c.group_list.into_iter().map(group_from_proto).collect())
}

pub async fn get_user_securities(
    transport: &OpendTransport,
    group_name: &str,
) -> Result<Vec<WatchlistItem>, MooError> {
    let request = build_get_user_security_request(group_name);
    let packet = transport
        .request(QOT_GET_USER_SECURITY_PROTO_ID, request.encode_to_vec())
        .await?;
    let response = proto::qot_get_user_security::Response::decode(packet.body)
        .map_err(|err| MooError::ProtobufDecode(err.to_string()))?;
    if response.ret_type != proto::common::RetType::Succeed as i32 {
        return Err(MooError::UnexpectedResponse(
            response
                .ret_msg
                .unwrap_or_else(|| format!("Qot_GetUserSecurity retType={}", response.ret_type)),
        ));
    }
    let s2c = response
        .s2c
        .ok_or_else(|| MooError::UnexpectedResponse("Qot_GetUserSecurity missing s2c".into()))?;
    Ok(s2c
        .static_info_list
        .into_iter()
        .map(|info| watchlist_item_from_proto(info, group_name))
        .collect())
}

pub async fn modify_user_security(
    transport: &OpendTransport,
    group_name: &str,
    op: WatchlistModifyOp,
    securities: Vec<Security>,
) -> Result<(), MooError> {
    let request = build_modify_user_security_request(group_name, op, securities);
    let packet = transport
        .request(QOT_MODIFY_USER_SECURITY_PROTO_ID, request.encode_to_vec())
        .await?;
    let response = proto::qot_modify_user_security::Response::decode(packet.body)
        .map_err(|err| MooError::ProtobufDecode(err.to_string()))?;
    if response.ret_type != proto::common::RetType::Succeed as i32 {
        return Err(MooError::UnexpectedResponse(
            response
                .ret_msg
                .unwrap_or_else(|| format!("Qot_ModifyUserSecurity retType={}", response.ret_type)),
        ));
    }
    Ok(())
}

pub fn build_get_user_security_group_request(
    group_type: i32,
) -> proto::qot_get_user_security_group::Request {
    proto::qot_get_user_security_group::Request {
        c2s: proto::qot_get_user_security_group::C2s {
            group_type,
            header: None,
        },
    }
}

pub fn build_get_user_security_request(group_name: &str) -> proto::qot_get_user_security::Request {
    proto::qot_get_user_security::Request {
        c2s: proto::qot_get_user_security::C2s {
            group_name: group_name.to_string(),
            header: None,
        },
    }
}

pub fn build_modify_user_security_request(
    group_name: &str,
    op: WatchlistModifyOp,
    securities: Vec<Security>,
) -> proto::qot_modify_user_security::Request {
    proto::qot_modify_user_security::Request {
        c2s: proto::qot_modify_user_security::C2s {
            group_name: group_name.to_string(),
            op: modify_op_to_i32(op),
            security_list: securities.iter().map(to_proto_security).collect(),
            header: None,
        },
    }
}

pub fn group_from_proto(group: proto::qot_get_user_security_group::GroupData) -> WatchlistGroup {
    WatchlistGroup {
        name: group.group_name,
        group_type: group_type_from_i32(group.group_type),
    }
}

pub fn watchlist_item_from_proto(
    info: proto::qot_common::SecurityStaticInfo,
    group_name: &str,
) -> WatchlistItem {
    let basic = info.basic;
    let security = from_proto_security(basic.security);
    let is_us_market = security.market == Market::Us;
    let security_type = security_type_from_i32(basic.sec_type);
    let eligible_for_auto_subscribe =
        is_us_market && matches!(security_type, WatchlistSecurityType::Equity);
    WatchlistItem {
        security,
        name: Some(basic.name).filter(|value| !value.is_empty()),
        groups: vec![group_name.to_string()],
        security_type,
        is_us_market,
        eligible_for_auto_subscribe,
    }
}

pub fn group_type_from_i32(raw: i32) -> WatchlistGroupType {
    use proto::qot_get_user_security_group::GroupType;
    match raw {
        x if x == GroupType::System as i32 => WatchlistGroupType::System,
        x if x == GroupType::Custom as i32 => WatchlistGroupType::Custom,
        x if x == GroupType::All as i32 => WatchlistGroupType::All,
        other => WatchlistGroupType::Unknown(other),
    }
}

pub fn security_type_from_i32(raw: i32) -> WatchlistSecurityType {
    match raw {
        x if x == proto::qot_common::SecurityType::Eqty as i32 => WatchlistSecurityType::Equity,
        other => WatchlistSecurityType::Unknown(other),
    }
}

pub fn modify_op_to_i32(op: WatchlistModifyOp) -> i32 {
    use proto::qot_modify_user_security::ModifyUserSecurityOp;
    match op {
        WatchlistModifyOp::Add => ModifyUserSecurityOp::Add as i32,
        WatchlistModifyOp::Remove => ModifyUserSecurityOp::Del as i32,
        WatchlistModifyOp::MoveOut => ModifyUserSecurityOp::MoveOut as i32,
    }
}
