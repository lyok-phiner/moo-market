use prost::Message;

use crate::{
    api::{GetOwnerPlateResult, OwnerPlateEntry, OwnerPlateType, Security},
    opend::OpendRateLimitKey,
    proto, MooError,
};

use super::{
    market_state::{from_proto_security, to_proto_security},
    OpendRequester,
};

pub const QOT_GET_OWNER_PLATE_PROTO_ID: u32 = 3207;

pub async fn get_owner_plate(
    requester: &OpendRequester,
    securities: Vec<Security>,
) -> Result<GetOwnerPlateResult, MooError> {
    if securities.is_empty() {
        return Ok(GetOwnerPlateResult { entries: vec![] });
    }
    let request = build_get_owner_plate_request(&securities);
    let packet = requester
        .request(
            OpendRateLimitKey::QuoteGetOwnerPlate,
            QOT_GET_OWNER_PLATE_PROTO_ID,
            request.encode_to_vec(),
        )
        .await?;
    let response = proto::qot_get_owner_plate::Response::decode(packet.body)
        .map_err(|error| MooError::ProtobufDecode(error.to_string()))?;
    map_response(response)
}

pub fn build_get_owner_plate_request(
    securities: &[Security],
) -> proto::qot_get_owner_plate::Request {
    proto::qot_get_owner_plate::Request {
        c2s: proto::qot_get_owner_plate::C2s {
            security_list: securities.iter().map(to_proto_security).collect(),
            header: None,
        },
    }
}

pub fn map_response(
    response: proto::qot_get_owner_plate::Response,
) -> Result<GetOwnerPlateResult, MooError> {
    if response.ret_type != proto::common::RetType::Succeed as i32 {
        return Err(MooError::UnexpectedResponse(
            response
                .ret_msg
                .unwrap_or_else(|| format!("Qot_GetOwnerPlate retType={}", response.ret_type)),
        ));
    }
    let s2c = response
        .s2c
        .ok_or_else(|| MooError::UnexpectedResponse("Qot_GetOwnerPlate missing s2c".into()))?;
    let mut entries = Vec::new();
    for owner in s2c.owner_plate_list {
        let security = from_proto_security(owner.security);
        for plate in owner.plate_info_list {
            if plate.name.trim().is_empty() || plate.plate.code.trim().is_empty() {
                continue;
            }
            entries.push(OwnerPlateEntry {
                security: security.clone(),
                stock_name: owner.name.clone().unwrap_or_default(),
                plate_code: plate.plate.code,
                plate_name: plate.name,
                plate_type: map_plate_type(plate.plate_type),
            });
        }
    }
    Ok(GetOwnerPlateResult { entries })
}

fn map_plate_type(raw: Option<i32>) -> OwnerPlateType {
    match raw {
        Some(value) if value == proto::qot_common::PlateSetType::Industry as i32 => {
            OwnerPlateType::Industry
        }
        Some(value) if value == proto::qot_common::PlateSetType::Region as i32 => {
            OwnerPlateType::Region
        }
        Some(value) if value == proto::qot_common::PlateSetType::Concept as i32 => {
            OwnerPlateType::Concept
        }
        Some(value) if value == proto::qot_common::PlateSetType::Other as i32 => {
            OwnerPlateType::Other
        }
        Some(value) => OwnerPlateType::Unknown(value),
        None => OwnerPlateType::Unknown(-1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Market;

    #[test]
    fn request_serializes_multiple_symbols() {
        let symbols = vec![
            Security::new(Market::Us, "AAPL"),
            Security::new(Market::Us, "NVDA"),
        ];
        let request = build_get_owner_plate_request(&symbols);
        assert_eq!(request.c2s.security_list.len(), 2);
        assert_eq!(request.c2s.security_list[0].code, "AAPL");
        assert_eq!(request.c2s.security_list[1].code, "NVDA");
    }

    #[test]
    fn response_keeps_industry_and_concept_distinguishable() {
        let security = to_proto_security(&Security::new(Market::Us, "NVDA"));
        let market = security.market;
        let plate = |code: &str, name: &str, plate_type| proto::qot_common::PlateInfo {
            plate: proto::qot_common::Security {
                market,
                code: code.into(),
            },
            name: name.into(),
            plate_type: Some(plate_type),
        };
        let response = proto::qot_get_owner_plate::Response {
            ret_type: proto::common::RetType::Succeed as i32,
            ret_msg: None,
            err_code: None,
            s2c: Some(proto::qot_get_owner_plate::S2c {
                owner_plate_list: vec![proto::qot_get_owner_plate::SecurityOwnerPlate {
                    security,
                    name: Some("NVIDIA".into()),
                    plate_info_list: vec![
                        plate(
                            "US.SEMI",
                            "Semiconductors",
                            proto::qot_common::PlateSetType::Industry as i32,
                        ),
                        plate(
                            "US.AI",
                            "Artificial Intelligence",
                            proto::qot_common::PlateSetType::Concept as i32,
                        ),
                    ],
                }],
            }),
        };
        let result = map_response(response).unwrap();
        assert_eq!(result.entries.len(), 2);
        assert_eq!(result.entries[0].plate_type, OwnerPlateType::Industry);
        assert_eq!(result.entries[1].plate_type, OwnerPlateType::Concept);
    }

    #[test]
    fn opend_error_propagates() {
        let response = proto::qot_get_owner_plate::Response {
            ret_type: -1,
            ret_msg: Some("denied".into()),
            err_code: None,
            s2c: None,
        };
        assert!(map_response(response).is_err());
    }

    #[test]
    fn malformed_plate_is_skipped() {
        let response = proto::qot_get_owner_plate::Response {
            ret_type: proto::common::RetType::Succeed as i32,
            ret_msg: None,
            err_code: None,
            s2c: Some(proto::qot_get_owner_plate::S2c {
                owner_plate_list: vec![proto::qot_get_owner_plate::SecurityOwnerPlate {
                    security: to_proto_security(&Security::new(Market::Us, "AAPL")),
                    name: None,
                    plate_info_list: vec![proto::qot_common::PlateInfo {
                        plate: proto::qot_common::Security {
                            market: 11,
                            code: "".into(),
                        },
                        name: "".into(),
                        plate_type: None,
                    }],
                }],
            }),
        };
        assert!(map_response(response).unwrap().entries.is_empty());
    }
}
