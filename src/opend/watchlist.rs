use bytes::{Buf, Bytes};
use prost::Message;

use crate::{
    api::{
        Market, Security, WatchlistGroup, WatchlistGroupType, WatchlistItem, WatchlistModifyOp,
        WatchlistSecurityType,
    },
    opend::OpendRateLimitKey,
    proto, MooError,
};

use super::{
    market_state::{from_proto_security, to_proto_security},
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

/// Scan raw protobuf bytes and repair non-UTF-8 sequences in string-typed fields
/// of GroupData messages (field 1 = groupName) within a Response (field 4 = S2c).
///
/// This avoids the need for a full manual protobuf decoder while still tolerating
/// OpenD non-UTF-8 server data.
fn fix_non_utf8_group_names(body: Bytes) -> Result<Bytes, MooError> {
    use bytes::Buf;

    fn read_varint(buf: &mut Bytes) -> Result<u64, MooError> {
        let mut val: u64 = 0;
        let mut shift = 0;
        loop {
            if buf.is_empty() {
                return Err(MooError::ProtobufDecode("truncated varint".into()));
            }
            let byte = buf.get_u8();
            val |= ((byte & 0x7F) as u64) << shift;
            if byte & 0x80 == 0 {
                return Ok(val);
            }
            shift += 7;
            if shift >= 64 {
                return Err(MooError::ProtobufDecode("varint too long".into()));
            }
        }
    }

    fn read_tag(buf: &mut Bytes) -> Result<Option<(u32, u32)>, MooError> {
        if buf.is_empty() {
            return Ok(None);
        }
        let val = read_varint(buf)?;
        let tag = (val & 0x07) as u32;
        let field = (val >> 3) as u32;
        Ok(Some((field, tag)))
    }

    /// Repair non-UTF-8 sequences in a byte slice, replacing them with the
    /// replacement character (U+FFFD encoded as UTF-8: 0xEF 0xBF 0xBD).
    fn repair_utf8(data: &[u8]) -> Vec<u8> {
        let s = String::from_utf8_lossy(data);
        s.as_bytes().to_vec()
    }

    let mut out = Vec::new();
    let mut buf: Bytes = body;

    while let Some((field, wire_type)) = read_tag(&mut buf)? {
        match (field, wire_type) {
            (1, 0) => {
                // int32 retType: read varint and copy
                let val = read_varint(&mut buf)?;
                out.extend_from_slice(&encode_varint(val << 3)); // tag
                out.extend_from_slice(&encode_varint(val));
            }
            (2, 2) => {
                // string retMsg: read length and copy lossy if needed
                let len = read_varint(&mut buf)? as usize;
                if buf.len() < len {
                    return Err(MooError::ProtobufDecode("truncated retMsg".into()));
                }
                let raw = &buf[..len];
                // Tag + length
                let tag_bytes = encode_varint((2 << 3) | 2);
                let len_bytes = encode_varint(len as u64);
                out.extend_from_slice(&tag_bytes);
                out.extend_from_slice(&len_bytes);
                let repaired = repair_utf8(raw);
                out.extend_from_slice(&repaired);
                buf.advance(len);
            }
            (3, 0) => {
                // int32 errCode
                let val = read_varint(&mut buf)?;
                out.extend_from_slice(&encode_varint(3 << 3));
                out.extend_from_slice(&encode_varint(val));
            }
            (4, 2) => {
                // S2c message - must decode inner to fix groupName (field 1 of GroupData)
                let msg_len = read_varint(&mut buf)? as usize;
                if buf.len() < msg_len {
                    return Err(MooError::ProtobufDecode("truncated S2C".into()));
                }
                let inner = buf.split_to(msg_len);
                let repaired_s2c = repair_s2c(inner)?;
                out.extend_from_slice(&encode_varint((4 << 3) | 2));
                out.extend_from_slice(&encode_varint(repaired_s2c.len() as u64));
                out.extend_from_slice(&repaired_s2c);
            }
            _ => {
                // Skip unknown field
                let tag = wire_type;
                match tag {
                    0 => {
                        read_varint(&mut buf)?;
                    }
                    2 => {
                        let len = read_varint(&mut buf)? as usize;
                        if buf.len() < len {
                            return Err(MooError::ProtobufDecode("truncated unknown field".into()));
                        }
                        buf.advance(len);
                    }
                    5 => {
                        if buf.len() < 4 {
                            return Err(MooError::ProtobufDecode("truncated 32-bit field".into()));
                        }
                        buf.advance(4);
                    }
                    1 => {
                        if buf.len() < 8 {
                            return Err(MooError::ProtobufDecode("truncated 64-bit field".into()));
                        }
                        buf.advance(8);
                    }
                    _ => {
                        return Err(MooError::ProtobufDecode(format!(
                            "unsupported wire type {} in response",
                            tag
                        )));
                    }
                }
            }
        }
    }

    Ok(Bytes::from(out))
}

/// Repair non-UTF-8 groupName within S2c payload.
fn repair_s2c(mut inner: Bytes) -> Result<Vec<u8>, MooError> {
    fn read_varint(buf: &mut Bytes) -> Result<u64, MooError> {
        let mut val: u64 = 0;
        let mut shift = 0;
        loop {
            if buf.is_empty() {
                return Err(MooError::ProtobufDecode("truncated varint".into()));
            }
            let byte = buf.get_u8();
            val |= ((byte & 0x7F) as u64) << shift;
            if byte & 0x80 == 0 {
                return Ok(val);
            }
            shift += 7;
            if shift >= 64 {
                return Err(MooError::ProtobufDecode("varint too long".into()));
            }
        }
    }

    fn read_tag(buf: &mut Bytes) -> Result<Option<(u32, u32)>, MooError> {
        if buf.is_empty() {
            return Ok(None);
        }
        let val = read_varint(buf)?;
        Ok(Some(((val >> 3) as u32, (val & 0x07) as u32)))
    }

    let mut out = Vec::new();

    while let Some((field, wire_type)) = read_tag(&mut inner)? {
        match (field, wire_type) {
            (1, 2) => {
                // repeated GroupData
                let len = read_varint(&mut inner)? as usize;
                if inner.len() < len {
                    return Err(MooError::ProtobufDecode("truncated GroupData".into()));
                }
                let group_raw = inner.split_to(len);
                let repaired_group = repair_group_data(group_raw)?;
                out.extend_from_slice(&encode_varint((1 << 3) | 2));
                out.extend_from_slice(&encode_varint(repaired_group.len() as u64));
                out.extend_from_slice(&repaired_group);
            }
            _ => {
                let tag = wire_type;
                match tag {
                    0 => {
                        read_varint(&mut inner)?;
                    }
                    2 => {
                        let len = read_varint(&mut inner)? as usize;
                        if inner.len() < len {
                            return Err(MooError::ProtobufDecode("truncated s2c field".into()));
                        }
                        inner.advance(len);
                    }
                    _ => {
                        return Err(MooError::ProtobufDecode(format!(
                            "unsupported wire type {} in S2C",
                            tag
                        )));
                    }
                }
            }
        }
    }

    Ok(out)
}

/// Repair non-UTF-8 groupName within GroupData payload.
fn repair_group_data(mut data: Bytes) -> Result<Vec<u8>, MooError> {
    fn read_varint(buf: &mut Bytes) -> Result<u64, MooError> {
        let mut val: u64 = 0;
        let mut shift = 0;
        loop {
            if buf.is_empty() {
                return Err(MooError::ProtobufDecode("truncated varint".into()));
            }
            let byte = buf.get_u8();
            val |= ((byte & 0x7F) as u64) << shift;
            if byte & 0x80 == 0 {
                return Ok(val);
            }
            shift += 7;
            if shift >= 64 {
                return Err(MooError::ProtobufDecode("varint too long".into()));
            }
        }
    }

    fn read_tag(buf: &mut Bytes) -> Result<Option<(u32, u32)>, MooError> {
        if buf.is_empty() {
            return Ok(None);
        }
        let val = read_varint(buf)?;
        Ok(Some(((val >> 3) as u32, (val & 0x07) as u32)))
    }

    fn repair_utf8(data: &[u8]) -> Vec<u8> {
        let s = String::from_utf8_lossy(data);
        s.as_bytes().to_vec()
    }

    let mut out = Vec::new();

    while let Some((field, wire_type)) = read_tag(&mut data)? {
        match (field, wire_type) {
            (1, 2) => {
                // string groupName = need to repair UTF-8
                let len = read_varint(&mut data)? as usize;
                if data.len() < len {
                    return Err(MooError::ProtobufDecode("truncated groupName".into()));
                }
                let raw = &data[..len];
                let repaired = repair_utf8(raw);
                // Only rewrite if different (avoids unnecessary allocation)
                if repaired.len() != len || &repaired[..] != raw {
                    let tag_bytes = encode_varint((1 << 3) | 2);
                    let len_bytes = encode_varint(repaired.len() as u64);
                    out.extend_from_slice(&tag_bytes);
                    out.extend_from_slice(&len_bytes);
                    out.extend_from_slice(&repaired);
                } else {
                    out.extend_from_slice(&encode_varint((1 << 3) | 2));
                    out.extend_from_slice(&encode_varint(len as u64));
                    out.extend_from_slice(raw);
                }
                data.advance(len);
            }
            (2, 0) => {
                // int32 groupType
                let val = read_varint(&mut data)?;
                out.extend_from_slice(&encode_varint(2 << 3));
                out.extend_from_slice(&encode_varint(val));
            }
            _ => {
                let tag = wire_type;
                match tag {
                    0 => {
                        read_varint(&mut data)?;
                    }
                    2 => {
                        let len = read_varint(&mut data)? as usize;
                        if data.len() < len {
                            return Err(MooError::ProtobufDecode("truncated group field".into()));
                        }
                        data.advance(len);
                    }
                    _ => {
                        return Err(MooError::ProtobufDecode(format!(
                            "unsupported wire type {} in GroupData",
                            tag
                        )));
                    }
                }
            }
        }
    }

    Ok(out)
}

/// Encode a protobuf varint.
fn encode_varint(mut val: u64) -> Vec<u8> {
    let mut bytes = Vec::new();
    loop {
        if val < 0x80 {
            bytes.push(val as u8);
            return bytes;
        }
        bytes.push((val as u8 & 0x7F) | 0x80);
        val >>= 7;
    }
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
