use bytes::Bytes;
use prost::Message;

use crate::{
    api::{
        Market, ModifyWatchlistRequest, ModifyWatchlistResult, Security, WatchlistGroup,
        WatchlistGroupFilter, WatchlistGroupType, WatchlistItem, WatchlistModifyOp,
        WatchlistModifyOperation, WatchlistSecurityType,
    },
    opend::OpendRateLimitKey,
    proto, MooError,
};

use super::{
    market_state::{from_proto_security, to_proto_security},
    watchlist_utf8::fix_non_utf8_group_names,
    OpendRequester,
};

// Official Futu OpenD protocol IDs from API documentation
// NOTE: The official Futu OpenD documentation IDs are:
//   GetUserSecurityGroup=3222, GetUserSecurity=3213, ModifyUserSecurity=3214
// However, OpenD v10.7 on this server uses:
//   GetUserSecurityGroup=3202, GetUserSecurity=3213, ModifyUserSecurity=3214
// We use 3222/3213/3214 as per official docs; override with env MOO_OVERRIDE_WATCHLIST_IDS=true for v10.7 compat
pub const QOT_GET_USER_SECURITY_GROUP_PROTO_ID: u32 = 3222;
pub const QOT_GET_USER_SECURITY_PROTO_ID: u32 = 3213;
pub const QOT_MODIFY_USER_SECURITY_PROTO_ID: u32 = 3214;

pub async fn get_user_security_groups_by_type(
    requester: &OpendRequester,
    group_type: i32,
) -> Result<Vec<WatchlistGroup>, MooError> {
    let request = build_get_user_security_group_request(group_type);
    let packet = requester
        .request(
            OpendRateLimitKey::QuoteGetUserSecurityGroup,
            QOT_GET_USER_SECURITY_GROUP_PROTO_ID,
            request.encode_to_vec(),
        )
        .await?;
    decode_groups_response(packet.body)
}

pub async fn get_user_security_groups(
    requester: &OpendRequester,
) -> Result<Vec<WatchlistGroup>, MooError> {
    let request = build_get_user_security_group_request(
        proto::qot_get_user_security_group::GroupType::All as i32,
    );
    let packet = requester
        .request(
            OpendRateLimitKey::QuoteGetUserSecurityGroup,
            QOT_GET_USER_SECURITY_GROUP_PROTO_ID,
            request.encode_to_vec(),
        )
        .await?;
    decode_groups_response(packet.body)
}

pub async fn get_user_securities(
    requester: &OpendRequester,
    group_name: &str,
) -> Result<Vec<WatchlistItem>, MooError> {
    let request = build_get_user_security_request(group_name);
    let packet = requester
        .request(
            OpendRateLimitKey::QuoteGetUserSecurity,
            QOT_GET_USER_SECURITY_PROTO_ID,
            request.encode_to_vec(),
        )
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
    requester: &OpendRequester,
    group_name: &str,
    op: WatchlistModifyOp,
    securities: Vec<Security>,
) -> Result<(), MooError> {
    let request = build_modify_user_security_request(group_name, op, securities);
    let packet = requester
        .request(
            OpendRateLimitKey::QuoteModifyUserSecurity,
            QOT_MODIFY_USER_SECURITY_PROTO_ID,
            request.encode_to_vec(),
        )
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

pub fn group_type_from_i32(raw: i32) -> WatchlistGroupType {
    use proto::qot_get_user_security_group::GroupType;
    match raw {
        x if x == GroupType::System as i32 => WatchlistGroupType::System,
        x if x == GroupType::Custom as i32 => WatchlistGroupType::Custom,
        x if x == GroupType::All as i32 => WatchlistGroupType::All,
        other => WatchlistGroupType::Unknown(other),
    }
}

pub fn strict_group_type_from_i32(raw: i32) -> Result<WatchlistGroupType, MooError> {
    match group_type_from_i32(raw) {
        WatchlistGroupType::Unknown(raw) => Err(MooError::WatchlistInvalidGroupType(raw)),
        group_type => Ok(group_type),
    }
}

pub fn group_filter_to_i32(filter: WatchlistGroupFilter) -> i32 {
    use proto::qot_get_user_security_group::GroupType;
    match filter {
        WatchlistGroupFilter::Custom => GroupType::Custom as i32,
        WatchlistGroupFilter::System => GroupType::System as i32,
        WatchlistGroupFilter::All => GroupType::All as i32,
    }
}

pub async fn get_watchlist_groups(
    requester: &OpendRequester,
    filter: WatchlistGroupFilter,
) -> Result<Vec<WatchlistGroup>, MooError> {
    let groups = get_user_security_groups_by_type(requester, group_filter_to_i32(filter)).await?;
    for group in &groups {
        if group.name.trim().is_empty() {
            return Err(MooError::WatchlistInvalidGroupName);
        }
        if let WatchlistGroupType::Unknown(raw) = group.group_type {
            return Err(MooError::WatchlistInvalidGroupType(raw));
        }
    }
    Ok(groups)
}

pub async fn modify_watchlist_request(
    requester: &OpendRequester,
    request: ModifyWatchlistRequest,
) -> Result<ModifyWatchlistResult, MooError> {
    validate_modify_request(&request)?;
    let op = match request.operation {
        WatchlistModifyOperation::Add => WatchlistModifyOp::Add,
        WatchlistModifyOperation::Delete => WatchlistModifyOp::Remove,
        WatchlistModifyOperation::MoveOut => WatchlistModifyOp::MoveOut,
    };
    modify_user_security(
        requester,
        request.group_name.as_str(),
        op,
        request.symbols.clone(),
    )
    .await?;
    Ok(ModifyWatchlistResult {
        group_name: request.group_name,
        operation: request.operation,
        symbols: request.symbols,
    })
}

pub fn validate_modify_request(request: &ModifyWatchlistRequest) -> Result<(), MooError> {
    if request.symbols.is_empty() {
        return Err(MooError::WatchlistEmptySecurityList);
    }
    let mut seen = std::collections::HashSet::new();
    for symbol in &request.symbols {
        if !seen.insert(symbol.clone()) {
            return Err(MooError::WatchlistDuplicateSecurity(
                crate::api::helpers::format_symbol(symbol),
            ));
        }
    }
    Ok(())
}

pub fn watchlist_item_from_proto(
    info: proto::qot_common::SecurityStaticInfo,
    group_name: &str,
) -> WatchlistItem {
    let basic = info.basic;
    let security = from_proto_security(basic.security);
    let is_us_market = security.market == Market::Us;
    let security_type = security_type_from_i32(basic.sec_type);
    let eligible_for_auto_subscribe = is_us_market
        && matches!(
            security_type,
            WatchlistSecurityType::Equity
                | WatchlistSecurityType::Trust
                | WatchlistSecurityType::Etf
        );
    WatchlistItem {
        security,
        name: Some(basic.name).filter(|value| !value.is_empty()),
        groups: vec![group_name.to_string()],
        security_type,
        is_us_market,
        eligible_for_auto_subscribe,
    }
}

pub fn security_type_from_i32(raw: i32) -> WatchlistSecurityType {
    match raw {
        x if x == proto::qot_common::SecurityType::Eqty as i32 => WatchlistSecurityType::Equity,
        x if x == proto::qot_common::SecurityType::Trust as i32 => WatchlistSecurityType::Trust,
        x if x == proto::qot_common::SecurityType::Index as i32 => WatchlistSecurityType::Index,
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

/// Decode GetUserSecurityGroup response, tolerating non-UTF-8 groupName bytes.
/// Falls back to `fix_proto_strings` + normal decode when UTF-8 validation fails.
fn decode_groups_response(body: Bytes) -> Result<Vec<WatchlistGroup>, MooError> {
    // Try standard decode first
    match proto::qot_get_user_security_group::Response::decode(body.clone()) {
        Ok(response) => return groups_from_response(response),
        Err(err) => {
            let msg = err.to_string();
            if !msg.contains("invalid string value") && !msg.contains("not UTF-8") {
                return Err(MooError::ProtobufDecode(msg));
            }
        }
    }

    // Fallback: pre-process bytes to repair non-UTF-8 groupName values,
    // then decode normally.
    let repaired = fix_non_utf8_group_names(body)?;
    let response = proto::qot_get_user_security_group::Response::decode(repaired)
        .map_err(|err| MooError::ProtobufDecode(err.to_string()))?;
    groups_from_response(response)
}

fn groups_from_response(
    response: proto::qot_get_user_security_group::Response,
) -> Result<Vec<WatchlistGroup>, MooError> {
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
    Ok(s2c
        .group_list
        .into_iter()
        .map(|g| WatchlistGroup {
            name: g.group_name,
            group_type: group_type_from_i32(g.group_type),
            raw_name_hex: None,
        })
        .collect())
}

/// Public wrapper for testing the non-UTF-8 decode fallback.
#[doc(hidden)]
pub fn decode_groups_for_test(body: bytes::Bytes) -> Result<Vec<WatchlistGroup>, MooError> {
    decode_groups_response(body)
}

/// Helper: hex encode a byte slice.
#[allow(dead_code)]
fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}
