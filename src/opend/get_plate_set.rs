use prost::Message;

use crate::{
    api::{GetPlateSetResult, Market, PlateInfo, PlateSetType},
    opend::OpendRateLimitKey,
    proto, MooError,
};

use super::{market_state::from_proto_security, OpendRequester};

pub const QOT_GET_PLATE_SET_PROTO_ID: u32 = 3204;

pub async fn get_plate_set(
    requester: &OpendRequester,
    market: Market,
    plate_type: PlateSetType,
) -> Result<GetPlateSetResult, MooError> {
    let request = build_get_plate_set_request(&market, plate_type);
    let packet = requester
        .request(
            OpendRateLimitKey::QuoteGetPlateSet,
            QOT_GET_PLATE_SET_PROTO_ID,
            request.encode_to_vec(),
        )
        .await?;
    let response = proto::qot_get_plate_set::Response::decode(packet.body)
        .map_err(|error| MooError::ProtobufDecode(error.to_string()))?;
    parse_response(market, plate_type, response)
}

pub fn build_get_plate_set_request(
    market: &Market,
    plate_type: PlateSetType,
) -> proto::qot_get_plate_set::Request {
    proto::qot_get_plate_set::Request {
        c2s: proto::qot_get_plate_set::C2s {
            market: market_to_proto(market),
            plate_set_type: plate_type_to_proto(plate_type),
            header: None,
        },
    }
}

fn parse_response(
    market: Market,
    requested_type: PlateSetType,
    response: proto::qot_get_plate_set::Response,
) -> Result<GetPlateSetResult, MooError> {
    if response.ret_type != proto::common::RetType::Succeed as i32 {
        return Err(MooError::UnexpectedResponse(
            response
                .ret_msg
                .unwrap_or_else(|| format!("Qot_GetPlateSet retType={}", response.ret_type)),
        ));
    }
    let plates = response
        .s2c
        .map(|value| value.plate_info_list)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|entry| {
            let name = entry.name.trim().to_string();
            let mut security = from_proto_security(entry.plate);
            if security.code.trim().is_empty() || name.is_empty() {
                return None;
            }
            security.security_type = crate::SecurityType::Plate;
            Some(PlateInfo {
                security,
                name,
                plate_type: entry
                    .plate_type
                    .map(plate_type_from_proto)
                    .unwrap_or(requested_type),
            })
        })
        .collect();
    Ok(GetPlateSetResult {
        market,
        plate_type: requested_type,
        plates,
    })
}

fn market_to_proto(market: &Market) -> i32 {
    match market {
        Market::Us => proto::qot_common::QotMarket::UsSecurity as i32,
        Market::Hk => proto::qot_common::QotMarket::HkSecurity as i32,
        Market::Cn => proto::qot_common::QotMarket::CnshSecurity as i32,
        Market::Unknown(_) => proto::qot_common::QotMarket::Unknown as i32,
    }
}

fn plate_type_to_proto(plate_type: PlateSetType) -> i32 {
    use proto::qot_common::PlateSetType as Proto;
    match plate_type {
        PlateSetType::All => Proto::All as i32,
        PlateSetType::Industry => Proto::Industry as i32,
        PlateSetType::Region => Proto::Region as i32,
        PlateSetType::Concept => Proto::Concept as i32,
        PlateSetType::Other => Proto::Other as i32,
        PlateSetType::Unknown(value) => value,
    }
}

fn plate_type_from_proto(value: i32) -> PlateSetType {
    use proto::qot_common::PlateSetType as Proto;
    match value {
        value if value == Proto::All as i32 => PlateSetType::All,
        value if value == Proto::Industry as i32 => PlateSetType::Industry,
        value if value == Proto::Region as i32 => PlateSetType::Region,
        value if value == Proto::Concept as i32 => PlateSetType::Concept,
        value if value == Proto::Other as i32 => PlateSetType::Other,
        value => PlateSetType::Unknown(value),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_selects_us_industry() {
        let request = build_get_plate_set_request(&Market::Us, PlateSetType::Industry);
        assert_eq!(
            request.c2s.market,
            proto::qot_common::QotMarket::UsSecurity as i32
        );
        assert_eq!(
            request.c2s.plate_set_type,
            proto::qot_common::PlateSetType::Industry as i32
        );
    }

    #[test]
    fn plate_types_remain_distinguishable() {
        assert_eq!(
            plate_type_from_proto(proto::qot_common::PlateSetType::Concept as i32),
            PlateSetType::Concept
        );
        assert_eq!(plate_type_from_proto(99), PlateSetType::Unknown(99));
    }

    #[test]
    fn parser_preserves_code_name_and_requested_type() {
        let response = proto::qot_get_plate_set::Response {
            ret_type: proto::common::RetType::Succeed as i32,
            ret_msg: None,
            err_code: None,
            s2c: Some(proto::qot_get_plate_set::S2c {
                plate_info_list: vec![proto::qot_common::PlateInfo {
                    plate: proto::qot_common::Security {
                        market: proto::qot_common::QotMarket::UsSecurity as i32,
                        code: "US.SEMI".into(),
                    },
                    name: "Semiconductors".into(),
                    plate_type: None,
                }],
            }),
        };
        let parsed = parse_response(Market::Us, PlateSetType::Industry, response).unwrap();
        assert_eq!(parsed.plates[0].security.code, "US.SEMI");
        assert_eq!(parsed.plates[0].name, "Semiconductors");
        assert_eq!(parsed.plates[0].plate_type, PlateSetType::Industry);
    }
}
