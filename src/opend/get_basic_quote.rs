use std::collections::HashMap;

use prost::Message;

use crate::{
    api::{GetBasicQuoteResult, Security},
    opend::OpendRateLimitKey,
    proto, MooError,
};

use super::OpendRequester;

use super::{market_state::to_proto_security, subscribe::basic_quote_from_proto};

pub const QOT_GET_BASIC_QOT_PROTO_ID: u32 = 3004;

pub async fn get_basic_quote(
    requester: &OpendRequester,
    securities: Vec<Security>,
) -> Result<Vec<GetBasicQuoteResult>, MooError> {
    let request = proto::qot_get_basic_qot::Request {
        c2s: proto::qot_get_basic_qot::C2s {
            security_list: securities.iter().map(to_proto_security).collect(),
            header: None,
        },
    };
    let packet = requester
        .request(
            OpendRateLimitKey::QuoteGetBasicQot,
            QOT_GET_BASIC_QOT_PROTO_ID,
            request.encode_to_vec(),
        )
        .await?;
    let response = proto::qot_get_basic_qot::Response::decode(packet.body)
        .map_err(|err| MooError::ProtobufDecode(err.to_string()))?;
    if response.ret_type != proto::common::RetType::Succeed as i32 {
        let message = response
            .ret_msg
            .unwrap_or_else(|| format!("Qot_GetBasicQot retType={}", response.ret_type));
        if message.contains("Before calling the Get Real-time Quotes interface") {
            return Ok(securities
                .into_iter()
                .map(|security| GetBasicQuoteResult {
                    security,
                    quote: None,
                })
                .collect());
        }
        return Err(MooError::opend_rejected(
            "Qot_GetBasicQot",
            response.ret_type,
            Some(message),
        ));
    }
    let returned_quotes = response
        .s2c
        .map(|s2c| s2c.basic_qot_list)
        .unwrap_or_default()
        .into_iter()
        .map(basic_quote_from_proto)
        .map(|quote| (quote.security.clone(), quote))
        .collect::<HashMap<_, _>>();

    Ok(securities
        .into_iter()
        .map(|security| {
            let quote = returned_quotes.get(&security).cloned();
            GetBasicQuoteResult { security, quote }
        })
        .collect())
}
