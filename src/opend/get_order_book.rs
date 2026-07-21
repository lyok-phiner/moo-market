use prost::Message;

use crate::{
    api::{DataFreshness, GetOrderBookResult, OrderBookLevelView, OrderBookSnapshot, Security},
    opend::OpendRateLimitKey,
    proto, MooError,
};

use super::{market_state::to_proto_security, OpendRequester};

pub const QOT_GET_ORDER_BOOK_PROTO_ID: u32 = 3012;
pub const DEFAULT_ORDER_BOOK_LEVELS: i32 = 10;

pub async fn get_order_book(
    requester: &OpendRequester,
    securities: Vec<Security>,
) -> Result<Vec<GetOrderBookResult>, MooError> {
    let mut results = Vec::with_capacity(securities.len());
    for security in securities {
        let snapshot = get_single_order_book(requester, security.clone()).await?;
        results.push(GetOrderBookResult { security, snapshot });
    }
    Ok(results)
}

async fn get_single_order_book(
    requester: &OpendRequester,
    security: Security,
) -> Result<Option<OrderBookSnapshot>, MooError> {
    let request = build_get_order_book_request(&security, DEFAULT_ORDER_BOOK_LEVELS);
    let packet = requester
        .request(
            OpendRateLimitKey::QuoteGetOrderBook,
            QOT_GET_ORDER_BOOK_PROTO_ID,
            request.encode_to_vec(),
        )
        .await?;
    let response = proto::qot_get_order_book::Response::decode(packet.body)
        .map_err(|err| MooError::ProtobufDecode(err.to_string()))?;
    if response.ret_type != proto::common::RetType::Succeed as i32 {
        let message = response
            .ret_msg
            .unwrap_or_else(|| format!("Qot_GetOrderBook retType={}", response.ret_type));
        if message.contains("Before calling") {
            return Ok(None);
        }
        return Err(MooError::opend_rejected(
            "Qot_GetOrderBook",
            response.ret_type,
            Some(message),
        ));
    }
    response.s2c.map(order_book_snapshot_from_proto).transpose()
}

pub fn build_get_order_book_request(
    security: &Security,
    levels: i32,
) -> proto::qot_get_order_book::Request {
    proto::qot_get_order_book::Request {
        c2s: proto::qot_get_order_book::C2s {
            security: to_proto_security(security),
            num: levels,
            order_book_type: None,
            header: None,
        },
    }
}

pub fn order_book_snapshot_from_proto(
    s2c: proto::qot_get_order_book::S2c,
) -> Result<OrderBookSnapshot, MooError> {
    let update_time = order_book_update_time(&s2c);
    let freshness = order_book_freshness(&s2c);
    Ok(OrderBookSnapshot {
        symbol: super::market_state::from_proto_security(s2c.security.clone()),
        bids: s2c
            .order_book_bid_list
            .into_iter()
            .filter_map(order_book_level_from_proto)
            .collect(),
        asks: s2c
            .order_book_ask_list
            .into_iter()
            .filter_map(order_book_level_from_proto)
            .collect(),
        update_time,
        freshness,
    })
}

fn order_book_level_from_proto(level: proto::qot_common::OrderBook) -> Option<OrderBookLevelView> {
    if !level.price.is_finite() {
        return None;
    }
    Some(OrderBookLevelView {
        price: format!("{:.6}", level.price),
        volume: level
            .hp_volume
            .map(|volume| volume.round() as i64)
            .unwrap_or(level.volume),
        order_count: Some(i64::from(level.oreder_count)),
    })
}

fn order_book_update_time(s2c: &proto::qot_get_order_book::S2c) -> Option<String> {
    s2c.svr_recv_time_bid
        .as_deref()
        .filter(|value| !value.is_empty())
        .or_else(|| {
            s2c.svr_recv_time_ask
                .as_deref()
                .filter(|value| !value.is_empty())
        })
        .map(ToOwned::to_owned)
}

fn order_book_freshness(s2c: &proto::qot_get_order_book::S2c) -> Option<DataFreshness> {
    let timestamp = s2c
        .svr_recv_time_bid_timestamp
        .or(s2c.svr_recv_time_ask_timestamp)?;
    if !timestamp.is_finite() || timestamp < 0.0 {
        return None;
    }
    Some(DataFreshness {
        last_update_ms: Some((timestamp * 1000.0).round() as i64),
        age_ms: None,
        stale_after_ms: i64::MAX,
        is_stale: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Market;

    fn sample_security() -> Security {
        Security::new(Market::Us, "AAPL")
    }

    #[test]
    fn build_request_maps_security_and_level_count() {
        let request = build_get_order_book_request(&sample_security(), 20);
        let c2s = request.c2s;
        assert_eq!(c2s.num, 20);
        let security = c2s.security;
        assert_eq!(security.code, "AAPL");
        assert_eq!(
            security.market,
            proto::qot_common::QotMarket::UsSecurity as i32
        );
    }

    #[test]
    fn order_book_snapshot_from_proto_projects_display_safe_fields() {
        let snapshot = order_book_snapshot_from_proto(proto::qot_get_order_book::S2c {
            security: to_proto_security(&sample_security()),
            name: Some("Apple".to_string()),
            order_book_ask_list: vec![proto::qot_common::OrderBook {
                price: 101.25,
                volume: 20,
                oreder_count: 3,
                detail_list: Vec::new(),
                hp_volume: None,
            }],
            order_book_bid_list: vec![proto::qot_common::OrderBook {
                price: 100.75,
                volume: 10,
                oreder_count: 2,
                detail_list: Vec::new(),
                hp_volume: Some(11.0),
            }],
            svr_recv_time_bid: Some("2026-06-22 10:01:00".to_string()),
            svr_recv_time_bid_timestamp: Some(1_782_093_660.0),
            svr_recv_time_ask: None,
            svr_recv_time_ask_timestamp: None,
            order_book_type: None,
        })
        .unwrap();

        assert_eq!(snapshot.symbol, sample_security());
        assert_eq!(snapshot.bids[0].price, "100.750000");
        assert_eq!(snapshot.bids[0].volume, 11);
        assert_eq!(snapshot.bids[0].order_count, Some(2));
        assert_eq!(snapshot.asks[0].price, "101.250000");
        assert_eq!(snapshot.update_time.as_deref(), Some("2026-06-22 10:01:00"));
        assert_eq!(
            snapshot
                .freshness
                .as_ref()
                .and_then(|fresh| fresh.last_update_ms),
            Some(1_782_093_660_000)
        );
    }

    #[test]
    fn non_finite_prices_are_not_projected() {
        let snapshot = order_book_snapshot_from_proto(proto::qot_get_order_book::S2c {
            security: to_proto_security(&sample_security()),
            name: None,
            order_book_ask_list: Vec::new(),
            order_book_bid_list: vec![proto::qot_common::OrderBook {
                price: f64::NAN,
                volume: 10,
                oreder_count: 1,
                detail_list: Vec::new(),
                hp_volume: None,
            }],
            svr_recv_time_bid: None,
            svr_recv_time_bid_timestamp: None,
            svr_recv_time_ask: None,
            svr_recv_time_ask_timestamp: None,
            order_book_type: None,
        })
        .unwrap();
        assert!(snapshot.bids.is_empty());
    }
}
