use prost::Message;

use crate::{
    api::{BasicQuote, KlinePeriod, SubType},
    opend::OpendRateLimitKey,
    proto,
    transport::codec::OpendPacket,
    MooError,
};

use super::{
    market_state::{from_proto_security, to_proto_security},
    OpendRequester,
};

pub const QOT_SUB_PROTO_ID: u32 = 3001;
pub const QOT_UPDATE_BASIC_QOT_PROTO_ID: u32 = 3005;

pub async fn subscribe(
    requester: &OpendRequester,
    securities: Vec<crate::api::Security>,
    sub_types: Vec<SubType>,
) -> Result<(), MooError> {
    send_subscription_request(requester, securities, sub_types, true).await
}

pub async fn unsubscribe(
    requester: &OpendRequester,
    securities: Vec<crate::api::Security>,
    sub_types: Vec<SubType>,
) -> Result<(), MooError> {
    send_subscription_request(requester, securities, sub_types, false).await
}

async fn send_subscription_request(
    requester: &OpendRequester,
    securities: Vec<crate::api::Security>,
    sub_types: Vec<SubType>,
    is_sub_or_unsub: bool,
) -> Result<(), MooError> {
    let request = proto::qot_sub::Request {
        c2s: proto::qot_sub::C2s {
            security_list: securities.iter().map(to_proto_security).collect(),
            sub_type_list: sub_types.iter().map(sub_type_to_i32).collect(),
            is_sub_or_un_sub: is_sub_or_unsub,
            is_reg_or_un_reg_push: Some(is_sub_or_unsub),
            reg_push_rehab_type_list: Vec::new(),
            is_first_push: Some(true),
            is_unsub_all: None,
            is_sub_order_book_detail: None,
            extended_time: None,
            session: None,
            header: None,
        },
    };

    let packet = requester
        .request(
            OpendRateLimitKey::QuoteSub,
            QOT_SUB_PROTO_ID,
            request.encode_to_vec(),
        )
        .await?;
    let response = proto::qot_sub::Response::decode(packet.body)
        .map_err(|err| MooError::ProtobufDecode(err.to_string()))?;
    if response.ret_type != proto::common::RetType::Succeed as i32 {
        return Err(MooError::UnexpectedResponse(
            response
                .ret_msg
                .unwrap_or_else(|| format!("Qot_Sub retType={}", response.ret_type)),
        ));
    }
    Ok(())
}

pub fn decode_basic_quote_push(packet: &OpendPacket) -> Result<Vec<BasicQuote>, MooError> {
    if packet.proto_id != QOT_UPDATE_BASIC_QOT_PROTO_ID {
        return Err(MooError::UnexpectedResponse(format!(
            "expected Qot_UpdateBasicQot proto {}, got {}",
            QOT_UPDATE_BASIC_QOT_PROTO_ID, packet.proto_id
        )));
    }
    let response = proto::qot_update_basic_qot::Response::decode(packet.body.clone())
        .map_err(|err| MooError::ProtobufDecode(err.to_string()))?;
    if response.ret_type != proto::common::RetType::Succeed as i32 {
        return Err(MooError::UnexpectedResponse(
            response
                .ret_msg
                .unwrap_or_else(|| format!("Qot_UpdateBasicQot retType={}", response.ret_type)),
        ));
    }
    let s2c = response
        .s2c
        .ok_or_else(|| MooError::UnexpectedResponse("Qot_UpdateBasicQot missing s2c".into()))?;
    Ok(s2c
        .basic_qot_list
        .into_iter()
        .map(basic_quote_from_proto)
        .collect())
}

pub fn sub_type_to_i32(sub_type: &SubType) -> i32 {
    match sub_type {
        SubType::Basic => proto::qot_common::SubType::Basic as i32,
        SubType::OrderBook => proto::qot_common::SubType::OrderBook as i32,
        SubType::Ticker => proto::qot_common::SubType::Ticker as i32,
        SubType::Kline(period) => kline_sub_type_to_i32(*period),
        SubType::Timeline => proto::qot_common::SubType::Rt as i32,
    }
}

fn kline_sub_type_to_i32(period: KlinePeriod) -> i32 {
    match period {
        KlinePeriod::Min1 => proto::qot_common::SubType::Kl1min as i32,
        KlinePeriod::Min5 => proto::qot_common::SubType::Kl5min as i32,
        KlinePeriod::Min15 => proto::qot_common::SubType::Kl15min as i32,
        KlinePeriod::Min30 => proto::qot_common::SubType::Kl30min as i32,
        KlinePeriod::Day => proto::qot_common::SubType::KlDay as i32,
        KlinePeriod::Week => proto::qot_common::SubType::KlWeek as i32,
        KlinePeriod::Month => proto::qot_common::SubType::KlMonth as i32,
    }
}

pub fn basic_quote_from_proto(qot: proto::qot_common::BasicQot) -> BasicQuote {
    BasicQuote {
        security: from_proto_security(qot.security),
        name: qot.name,
        is_suspended: qot.is_suspended,
        update_time: Some(qot.update_time).filter(|value| !value.is_empty()),
        high_price: qot.high_price,
        open_price: qot.open_price,
        low_price: qot.low_price,
        cur_price: qot.cur_price,
        last_close_price: qot.last_close_price,
        volume: qot.volume,
        turnover: qot.turnover,
        turnover_rate: qot.turnover_rate,
        amplitude: qot.amplitude,
        update_timestamp: qot.update_timestamp,
    }
}
