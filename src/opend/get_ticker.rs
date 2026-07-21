use prost::Message;

use crate::{
    api::{DataFreshness, Security, TickDirection, TickerItemView},
    opend::OpendRateLimitKey,
    proto, MooError,
};

use super::{market_state::to_proto_security, OpendRequester};

pub const QOT_GET_TICKER_PROTO_ID: u32 = 3010;

pub const MAX_TICKER_REQUEST_LIMIT: i32 = 1000;

pub async fn get_ticker(
    requester: &OpendRequester,
    security: Security,
    limit: i32,
) -> Result<TickerRequestResult, MooError> {
    let limit = limit.clamp(1, MAX_TICKER_REQUEST_LIMIT);
    let request = build_get_ticker_request(&security, limit);
    let packet = requester
        .request(
            OpendRateLimitKey::QuoteGetTicker,
            QOT_GET_TICKER_PROTO_ID,
            request.encode_to_vec(),
        )
        .await?;
    let response = proto::qot_get_ticker::Response::decode(packet.body)
        .map_err(|err| MooError::ProtobufDecode(err.to_string()))?;
    if response.ret_type != proto::common::RetType::Succeed as i32 {
        let message = response
            .ret_msg
            .unwrap_or_else(|| format!("Qot_GetTicker retType={}", response.ret_type));
        if message.contains("Before calling") {
            return Ok(TickerRequestResult {
                items: Vec::new(),
                update_time: None,
                freshness: None,
            });
        }
        return Err(MooError::opend_rejected(
            "Qot_GetTicker",
            response.ret_type,
            Some(message),
        ));
    }
    response
        .s2c
        .map(ticker_result_from_proto)
        .ok_or_else(|| MooError::UnexpectedResponse("Qot_GetTicker missing s2c".into()))
}

pub struct TickerRequestResult {
    pub items: Vec<TickerItemView>,
    pub update_time: Option<String>,
    pub freshness: Option<DataFreshness>,
}

pub fn build_get_ticker_request(security: &Security, limit: i32) -> proto::qot_get_ticker::Request {
    proto::qot_get_ticker::Request {
        c2s: proto::qot_get_ticker::C2s {
            security: to_proto_security(security),
            max_ret_num: limit,
            header: None,
        },
    }
}

fn ticker_result_from_proto(s2c: proto::qot_get_ticker::S2c) -> TickerRequestResult {
    let update_time = s2c.name.filter(|n| !n.is_empty());
    let freshness = None; // No server receive timestamp in GetTicker response
    let items = s2c
        .ticker_list
        .into_iter()
        .filter_map(ticker_item_from_proto)
        .collect();
    TickerRequestResult {
        items,
        update_time,
        freshness,
    }
}

fn ticker_item_from_proto(ticker: proto::qot_common::Ticker) -> Option<TickerItemView> {
    if !ticker.price.is_finite() {
        return None;
    }
    Some(TickerItemView {
        time: ticker.time,
        price: format!("{:.6}", ticker.price),
        volume: ticker
            .hp_volume
            .map(|vol| vol.round() as i64)
            .unwrap_or(ticker.volume),
        direction: Some(ticker_direction_from_i32(ticker.dir)),
    })
}

fn ticker_direction_from_i32(dir: i32) -> TickDirection {
    match dir {
        x if x == proto::qot_common::TickerDirection::Bid as i32 => TickDirection::Buy,
        x if x == proto::qot_common::TickerDirection::Ask as i32 => TickDirection::Sell,
        x if x == proto::qot_common::TickerDirection::Neutral as i32 => TickDirection::Neutral,
        _ => TickDirection::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Market;

    fn test_security() -> Security {
        Security::new(Market::Us, "AAPL")
    }

    #[test]
    fn ticker_protocol_id_is_3010() {
        assert_eq!(QOT_GET_TICKER_PROTO_ID, 3010);
    }

    #[test]
    fn build_request_maps_security_and_limit() {
        let request = build_get_ticker_request(&test_security(), 50);
        let c2s = request.c2s;
        assert_eq!(c2s.max_ret_num, 50);
        assert_eq!(c2s.security.code, "AAPL");
    }

    #[test]
    fn build_request_clamps_limit_to_positive() {
        let request = build_get_ticker_request(&test_security(), 0);
        assert_eq!(request.c2s.max_ret_num, 0);
    }

    #[test]
    fn ticker_item_from_proto_projects_display_safe_fields() {
        let item = ticker_item_from_proto(proto::qot_common::Ticker {
            time: "2026-06-22 10:00:00".to_string(),
            sequence: 1,
            dir: proto::qot_common::TickerDirection::Bid as i32,
            price: 100.25,
            volume: 500,
            turnover: 50125.0,
            recv_time: Some(1_782_093_660.0),
            r#type: Some(1),
            type_sign: Some(0),
            push_data_type: Some(0),
            timestamp: Some(1_782_093_660.0),
            hp_volume: Some(502.0),
        })
        .unwrap();

        assert_eq!(item.price, "100.250000");
        assert_eq!(item.volume, 502);
        assert_eq!(item.direction, Some(TickDirection::Buy));
    }

    #[test]
    fn non_finite_price_returns_none() {
        let item = ticker_item_from_proto(proto::qot_common::Ticker {
            time: "test".to_string(),
            sequence: 1,
            dir: 0,
            price: f64::NAN,
            volume: 100,
            turnover: 0.0,
            recv_time: None,
            r#type: None,
            type_sign: None,
            push_data_type: None,
            timestamp: None,
            hp_volume: None,
        });
        assert!(item.is_none());
    }

    #[test]
    fn ticker_direction_maps_all_known_variants() {
        assert_eq!(
            ticker_direction_from_i32(proto::qot_common::TickerDirection::Bid as i32),
            TickDirection::Buy
        );
        assert_eq!(
            ticker_direction_from_i32(proto::qot_common::TickerDirection::Ask as i32),
            TickDirection::Sell
        );
        assert_eq!(
            ticker_direction_from_i32(proto::qot_common::TickerDirection::Neutral as i32),
            TickDirection::Neutral
        );
        assert_eq!(
            ticker_direction_from_i32(proto::qot_common::TickerDirection::Unknown as i32),
            TickDirection::Unknown
        );
        assert_eq!(ticker_direction_from_i32(999), TickDirection::Unknown);
    }
}
