use std::collections::HashMap;

use prost::Message;

use crate::{
    api::{GetMarketSnapshotResult, Market, MarketSnapshotQuote, Security},
    opend::OpendRateLimitKey,
    proto, MooError,
};

use super::{
    market_state::{from_proto_security, security_type_from_i32, to_proto_security},
    OpendRequester,
};

/// Official OpenD protocol ID for Qot_GetSecuritySnapshot / get_market_snapshot.
pub const QOT_GET_SECURITY_SNAPSHOT_PROTO_ID: u32 = 3203;

pub async fn get_security_snapshot(
    requester: &OpendRequester,
    securities: Vec<Security>,
) -> Result<Vec<GetMarketSnapshotResult>, MooError> {
    let request = build_request(&securities);
    let packet = requester
        .request(
            OpendRateLimitKey::QuoteGetSecuritySnapshot,
            QOT_GET_SECURITY_SNAPSHOT_PROTO_ID,
            request.encode_to_vec(),
        )
        .await?;
    let response = proto::qot_get_security_snapshot::Response::decode(packet.body)
        .map_err(|err| MooError::ProtobufDecode(err.to_string()))?;

    if response.ret_type != proto::common::RetType::Succeed as i32 {
        return Err(MooError::UnexpectedResponse(
            response.ret_msg.unwrap_or_else(|| {
                format!("Qot_GetSecuritySnapshot retType={}", response.ret_type)
            }),
        ));
    }

    let returned = response
        .s2c
        .map(|s2c| s2c.snapshot_list)
        .unwrap_or_default()
        .into_iter()
        .filter_map(snapshot_quote_from_proto)
        .map(|quote| (snapshot_lookup_key(&quote.security), quote))
        .collect::<HashMap<_, _>>();

    Ok(securities
        .into_iter()
        .map(|security| {
            let quote = returned
                .get(&snapshot_lookup_key(&security))
                .cloned()
                .map(|mut quote| {
                    quote.security = security.clone();
                    quote
                });
            GetMarketSnapshotResult { security, quote }
        })
        .collect())
}

fn snapshot_lookup_key(security: &Security) -> (Market, String) {
    (security.market.clone(), security.code.clone())
}

fn build_request(securities: &[Security]) -> proto::qot_get_security_snapshot::Request {
    proto::qot_get_security_snapshot::Request {
        c2s: proto::qot_get_security_snapshot::C2s {
            security_list: securities.iter().map(to_proto_security).collect(),
            header: None,
        },
    }
}

pub fn snapshot_quote_from_proto(
    snapshot: proto::qot_get_security_snapshot::Snapshot,
) -> Option<MarketSnapshotQuote> {
    let plate_ex_data = snapshot.plate_ex_data;
    let basic = snapshot.basic;
    let mut security = from_proto_security(basic.security);
    security.security_type = security_type_from_i32(basic.r#type);

    Some(MarketSnapshotQuote {
        security,
        name: basic.name,
        update_time: Some(basic.update_time).filter(|value| !value.trim().is_empty()),
        last_price: finite_positive_or_none(basic.cur_price),
        open_price: finite_or_none(basic.open_price),
        high_price: finite_or_none(basic.high_price),
        low_price: finite_or_none(basic.low_price),
        prev_close_price: finite_positive_or_none(basic.last_close_price),
        volume: Some(basic.volume as f64).filter(|value| value.is_finite()),
        turnover: finite_or_none(basic.turnover),
        plate_valid: plate_ex_data.is_some(),
        plate_raise_count: plate_ex_data
            .as_ref()
            .and_then(|value| u64::try_from(value.raise_count).ok()),
        plate_fall_count: plate_ex_data
            .as_ref()
            .and_then(|value| u64::try_from(value.fall_count).ok()),
        plate_equal_count: plate_ex_data
            .as_ref()
            .and_then(|value| u64::try_from(value.equal_count).ok()),
    })
}

fn finite_or_none(value: f64) -> Option<f64> {
    value.is_finite().then_some(value)
}

fn finite_positive_or_none(value: f64) -> Option<f64> {
    value
        .is_finite()
        .then_some(value)
        .filter(|value| *value > 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Market, Security};

    #[test]
    fn qot_get_security_snapshot_proto_id_is_3203() {
        assert_eq!(QOT_GET_SECURITY_SNAPSHOT_PROTO_ID, 3203);
    }

    #[test]
    fn build_request_maps_security_list() {
        let securities = vec![
            Security::new(Market::Us, "AAPL"),
            Security::new(Market::Hk, "00700"),
        ];
        let req = build_request(&securities);
        assert_eq!(req.c2s.security_list.len(), 2);
        assert_eq!(req.c2s.security_list[0].code, "AAPL");
        assert_eq!(req.c2s.security_list[1].code, "00700");
    }

    #[test]
    fn snapshot_quote_from_proto_projects_official_fields() {
        let quote = snapshot_quote_from_proto(proto::qot_get_security_snapshot::Snapshot {
            basic: proto::qot_get_security_snapshot::SnapshotBasicData {
                security: to_proto_security(&Security::new(Market::Us, "AAPL")),
                name: Some("Apple".to_string()),
                r#type: proto::qot_common::SecurityType::Eqty as i32,
                is_suspend: false,
                list_time: "1980-12-12".to_string(),
                lot_size: 1,
                price_spread: 0.01,
                update_time: "2026-06-26 16:00:00".to_string(),
                high_price: 203.0,
                open_price: 200.0,
                low_price: 199.0,
                last_close_price: 198.0,
                cur_price: 202.0,
                volume: 12345,
                turnover: 45678.0,
                turnover_rate: 1.2,
                list_timestamp: None,
                update_timestamp: None,
                ask_price: None,
                bid_price: None,
                ask_vol: None,
                bid_vol: None,
                enable_margin: None,
                mortgage_ratio: None,
                long_margin_initial_ratio: None,
                enable_short_sell: None,
                short_sell_rate: None,
                short_available_volume: None,
                short_margin_initial_ratio: None,
                amplitude: None,
                avg_price: None,
                bid_ask_ratio: None,
                volume_ratio: None,
                highest52_weeks_price: None,
                lowest52_weeks_price: None,
                highest_history_price: None,
                lowest_history_price: None,
                pre_market: None,
                after_market: None,
                sec_status: None,
                close_price5_minute: None,
                overnight: None,
                hp_volume: None,
                hp_ask_vol: None,
                hp_bid_vol: None,
            },
            equity_ex_data: None,
            warrant_ex_data: None,
            option_ex_data: None,
            index_ex_data: None,
            plate_ex_data: None,
            future_ex_data: None,
            trust_ex_data: None,
        })
        .expect("snapshot quote");

        assert_eq!(quote.security.market, Market::Us);
        assert_eq!(quote.security.code, "AAPL");
        assert_eq!(quote.security.security_type, crate::SecurityType::Eqty);
        assert_eq!(quote.name.as_deref(), Some("Apple"));
        assert_eq!(quote.update_time.as_deref(), Some("2026-06-26 16:00:00"));
        assert_eq!(quote.last_price, Some(202.0));
        assert_eq!(quote.prev_close_price, Some(198.0));
        assert_eq!(quote.volume, Some(12345.0));
    }

    #[test]
    fn snapshot_quote_from_proto_rejects_zero_latest_price() {
        let quote = snapshot_quote_from_proto(proto::qot_get_security_snapshot::Snapshot {
            basic: proto::qot_get_security_snapshot::SnapshotBasicData {
                security: to_proto_security(&Security::new(Market::Us, "AAPL")),
                name: None,
                r#type: proto::qot_common::SecurityType::Eqty as i32,
                is_suspend: false,
                list_time: String::new(),
                lot_size: 1,
                price_spread: 0.01,
                update_time: "2026-06-26 16:00:00".to_string(),
                high_price: 0.0,
                open_price: 0.0,
                low_price: 0.0,
                last_close_price: 0.0,
                cur_price: 0.0,
                volume: 0,
                turnover: 0.0,
                turnover_rate: 0.0,
                list_timestamp: None,
                update_timestamp: None,
                ask_price: None,
                bid_price: None,
                ask_vol: None,
                bid_vol: None,
                enable_margin: None,
                mortgage_ratio: None,
                long_margin_initial_ratio: None,
                enable_short_sell: None,
                short_sell_rate: None,
                short_available_volume: None,
                short_margin_initial_ratio: None,
                amplitude: None,
                avg_price: None,
                bid_ask_ratio: None,
                volume_ratio: None,
                highest52_weeks_price: None,
                lowest52_weeks_price: None,
                highest_history_price: None,
                lowest_history_price: None,
                pre_market: None,
                after_market: None,
                sec_status: None,
                close_price5_minute: None,
                overnight: None,
                hp_volume: None,
                hp_ask_vol: None,
                hp_bid_vol: None,
            },
            equity_ex_data: None,
            warrant_ex_data: None,
            option_ex_data: None,
            index_ex_data: None,
            plate_ex_data: None,
            future_ex_data: None,
            trust_ex_data: None,
        })
        .expect("snapshot quote");
        assert_eq!(quote.last_price, None);
        assert_eq!(quote.prev_close_price, None);
    }
}
