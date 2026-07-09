use prost::Message;

use crate::{api::BasicQuote, proto, transport::codec::OpendPacket, MooError};

use super::{market_state::from_proto_security, subscribe::QOT_UPDATE_BASIC_QOT_PROTO_ID};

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
