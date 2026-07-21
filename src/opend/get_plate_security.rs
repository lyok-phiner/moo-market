use prost::Message;

use crate::{
    api::Security,
    opend::{protocol_ids::QOT_GET_PLATE_SECURITY, OpendRateLimitKey},
    proto::{qot_common, qot_get_plate_security},
    MooError,
};

use super::{market_state::from_proto_security, OpendRequester};

pub async fn get_plate_security(
    requester: &OpendRequester,
    plate: &Security,
    sort_field: Option<i32>,
    ascend: Option<bool>,
) -> Result<Vec<Security>, MooError> {
    let request = build_get_plate_security_request(plate, sort_field, ascend);
    let packet = requester
        .request(
            OpendRateLimitKey::QuoteGetPlateSet,
            QOT_GET_PLATE_SECURITY,
            request.encode_to_vec(),
        )
        .await?;
    let response = qot_get_plate_security::Response::decode(packet.body)
        .map_err(|error| MooError::ProtobufDecode(error.to_string()))?;
    parse_response(response)
}

pub fn build_get_plate_security_request(
    plate: &Security,
    sort_field: Option<i32>,
    ascend: Option<bool>,
) -> qot_get_plate_security::Request {
    qot_get_plate_security::Request {
        c2s: qot_get_plate_security::C2s {
            plate: qot_common::Security {
                market: qot_common::QotMarket::UsSecurity as i32,
                code: plate.code.clone(),
            },
            sort_field,
            ascend,
            header: None,
        },
    }
}

fn parse_response(response: qot_get_plate_security::Response) -> Result<Vec<Security>, MooError> {
    if response.ret_type != 0 {
        return Err(MooError::opend_rejected(
            "Qot_GetPlateSecurity",
            response.ret_type,
            response.ret_msg,
        ));
    }
    let s2c = response
        .s2c
        .ok_or_else(|| MooError::UnexpectedResponse("Qot_GetPlateSecurity missing s2c".into()))?;
    let securities: Vec<Security> = s2c
        .static_info_list
        .iter()
        .map(|info| from_proto_security(info.basic.security.clone()))
        .collect();
    Ok(securities)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Market;

    fn test_plate() -> Security {
        Security::new(Market::Us, "US.BK2002")
    }

    #[test]
    fn request_encodes_plate_identity() {
        let req = build_get_plate_security_request(&test_plate(), None, None);
        assert_eq!(req.c2s.plate.code, "US.BK2002");
    }

    #[test]
    fn parse_security_list_works() {
        let response = qot_get_plate_security::Response {
            ret_type: 0,
            ret_msg: None,
            err_code: None,
            s2c: Some(qot_get_plate_security::S2c {
                static_info_list: vec![qot_common::SecurityStaticInfo {
                    basic: qot_common::SecurityStaticBasic {
                        security: qot_common::Security {
                            market: qot_common::QotMarket::UsSecurity as i32,
                            code: "US.AAPL".into(),
                        },
                        id: 0,
                        lot_size: 0,
                        sec_type: 0,
                        name: String::new(),
                        list_time: String::new(),
                        delisting: None,
                        list_timestamp: None,
                        exch_type: None,
                    },
                    warrant_ex_data: None,
                    option_ex_data: None,
                    future_ex_data: None,
                }],
            }),
        };
        let result = parse_response(response).unwrap();
        assert_eq!(result[0].code, "US.AAPL");
    }

    #[test]
    fn parse_error_returns_typed_opend_rejection() {
        let response = qot_get_plate_security::Response {
            ret_type: -400,
            ret_msg: Some("SystemErr".into()),
            err_code: None,
            s2c: None,
        };
        assert!(matches!(
            parse_response(response),
            Err(MooError::OpenDRejected {
                operation: "Qot_GetPlateSecurity",
                ret_type: -400,
                ..
            })
        ));
    }
}
