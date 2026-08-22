use prost::Message;

use crate::{
    api::{
        CandleView, GetCandlesResult, GetTickerResult, GetTimelineResult, KlinePeriod,
        OrderBookLevelView, OrderBookSnapshot, SubType, TickDirection, TickerItemView,
        TimelinePointView,
    },
    opend::OpendRateLimitKey,
    proto, MooError,
};

pub use super::subscribe_decode::{basic_quote_from_proto, decode_basic_quote_push};

use super::{market_state::to_proto_security, OpendRequester};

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
    let is_timeline = sub_types
        .iter()
        .any(|sub_type| matches!(sub_type, SubType::Timeline));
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
            extended_time: is_timeline.then_some(false),
            session: is_timeline.then_some(proto::common::Session::Rth as i32),
            header: None,
        },
    };

    let encoded = request.encode_to_vec();
    tracing::info!(
        symbol_count = securities.len(),
        symbols = ?securities.iter().map(crate::api::helpers::format_symbol).collect::<Vec<_>>(),
        subtypes = ?sub_types.iter().map(sub_type_to_i32).collect::<Vec<_>>(),
        is_sub_or_unsub,
        is_reg_or_reg_push = is_sub_or_unsub,
        is_reg_or_reg_push_present = request.c2s.is_reg_or_un_reg_push.is_some(),
        is_first_push_present = request.c2s.is_first_push.is_some(),
        extended_time = ?request.c2s.extended_time,
        session = ?request.c2s.session,
        "PHASE016 stage=SUBSCRIBE_BEGIN"
    );
    let packet = requester
        .request(OpendRateLimitKey::QuoteSub, QOT_SUB_PROTO_ID, encoded)
        .await?;
    let response = proto::qot_sub::Response::decode(packet.body)
        .map_err(|err| MooError::ProtobufDecode(err.to_string()))?;
    tracing::info!(
        request_id = packet.serial_no,
        return_code = response.ret_type,
        error_message = ?response.ret_msg,
        "PHASE016 stage=SUBSCRIBE_END"
    );
    if response.ret_type != proto::common::RetType::Succeed as i32 {
        return Err(MooError::opend_rejected(
            "Qot_Sub",
            response.ret_type,
            response.ret_msg,
        ));
    }
    Ok(())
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
        KlinePeriod::Min3 => proto::qot_common::SubType::Kl3min as i32,
        KlinePeriod::Min5 => proto::qot_common::SubType::Kl5min as i32,
        KlinePeriod::Min10 => proto::qot_common::SubType::Kl10min as i32,
        KlinePeriod::Min15 => proto::qot_common::SubType::Kl15min as i32,
        KlinePeriod::Min30 => proto::qot_common::SubType::Kl30min as i32,
        KlinePeriod::Min60 => proto::qot_common::SubType::Kl60min as i32,
        KlinePeriod::Min120 => proto::qot_common::SubType::Kl120min as i32,
        KlinePeriod::Min180 => proto::qot_common::SubType::Kl180min as i32,
        KlinePeriod::Min240 => proto::qot_common::SubType::Kl240min as i32,
        KlinePeriod::Day => proto::qot_common::SubType::KlDay as i32,
        KlinePeriod::Week => proto::qot_common::SubType::KlWeek as i32,
        KlinePeriod::Month => proto::qot_common::SubType::KlMonth as i32,
        KlinePeriod::Quarter => proto::qot_common::SubType::KlQurater as i32,
        KlinePeriod::Year => proto::qot_common::SubType::KlYear as i32,
    }
}

pub const QOT_UPDATE_ORDER_BOOK_PROTO_ID: u32 = 3013;
pub const QOT_UPDATE_TICKER_PROTO_ID: u32 = 3011;
pub const QOT_UPDATE_KL_PROTO_ID: u32 = super::protocol_ids::QOT_UPDATE_KL;

pub fn decode_ticker_push(
    packet: &crate::transport::codec::OpendPacket,
) -> Result<GetTickerResult, MooError> {
    use prost::Message;
    if packet.proto_id != QOT_UPDATE_TICKER_PROTO_ID {
        return Err(MooError::UnexpectedResponse(format!(
            "expected Qot_UpdateTicker proto {}, got {}",
            QOT_UPDATE_TICKER_PROTO_ID, packet.proto_id
        )));
    }
    let response = proto::qot_update_ticker::Response::decode(packet.body.clone())
        .map_err(|err| MooError::ProtobufDecode(err.to_string()))?;
    if response.ret_type != proto::common::RetType::Succeed as i32 {
        return Err(MooError::opend_rejected(
            "Qot_UpdateTicker",
            response.ret_type,
            response.ret_msg,
        ));
    }
    let s2c = response
        .s2c
        .ok_or_else(|| MooError::UnexpectedResponse("Qot_UpdateTicker missing s2c".into()))?;
    let security = crate::opend::market_state::from_proto_security(s2c.security);
    let items: Vec<TickerItemView> = s2c
        .ticker_list
        .into_iter()
        .filter_map(ticker_item_from_proto)
        .collect();
    Ok(GetTickerResult {
        security,
        items,
        update_time: s2c.name.filter(|n| !n.is_empty()),
        freshness: None,
    })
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
            .map(|v| v.round() as i64)
            .unwrap_or(ticker.volume),
        direction: Some(match ticker.dir {
            x if x == proto::qot_common::TickerDirection::Bid as i32 => TickDirection::Buy,
            x if x == proto::qot_common::TickerDirection::Ask as i32 => TickDirection::Sell,
            x if x == proto::qot_common::TickerDirection::Neutral as i32 => TickDirection::Neutral,
            _ => TickDirection::Unknown,
        }),
    })
}

pub fn decode_order_book_push(
    packet: &crate::transport::codec::OpendPacket,
) -> Result<OrderBookSnapshot, MooError> {
    use prost::Message;
    if packet.proto_id != QOT_UPDATE_ORDER_BOOK_PROTO_ID {
        return Err(MooError::UnexpectedResponse(format!(
            "expected Qot_UpdateOrderBook proto {}, got {}",
            QOT_UPDATE_ORDER_BOOK_PROTO_ID, packet.proto_id
        )));
    }
    let response = proto::qot_update_order_book::Response::decode(packet.body.clone())
        .map_err(|err| MooError::ProtobufDecode(err.to_string()))?;
    if response.ret_type != proto::common::RetType::Succeed as i32 {
        return Err(MooError::opend_rejected(
            "Qot_UpdateOrderBook",
            response.ret_type,
            response.ret_msg,
        ));
    }
    let s2c = response
        .s2c
        .ok_or_else(|| MooError::UnexpectedResponse("Qot_UpdateOrderBook missing s2c".into()))?;
    let security = crate::opend::market_state::from_proto_security(s2c.security);
    Ok(OrderBookSnapshot {
        symbol: security,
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
        update_time: s2c
            .svr_recv_time_bid
            .filter(|t| !t.is_empty())
            .or_else(|| s2c.svr_recv_time_ask.filter(|t| !t.is_empty())),
        freshness: None,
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
            .map(|v| v.round() as i64)
            .unwrap_or(level.volume),
        order_count: Some(i64::from(level.oreder_count)),
    })
}

// ---- Kline push decoder (Phase 061) ----

fn candle_view_from_proto(kl: proto::qot_common::KLine) -> Option<CandleView> {
    let open = kl.open_price?;
    let high = kl.high_price?;
    let low = kl.low_price?;
    let close = kl.close_price?;
    if !open.is_finite() || !high.is_finite() || !low.is_finite() || !close.is_finite() {
        return None;
    }
    Some(CandleView {
        is_blank: kl.is_blank,
        time: kl.time,
        open: format!("{:.6}", open),
        high: format!("{:.6}", high),
        low: format!("{:.6}", low),
        close: format!("{:.6}", close),
        volume: kl
            .hp_volume
            .map(|v| v.round() as i64)
            .unwrap_or(kl.volume.unwrap_or(0)),
        turnover: kl.turnover.map(|t| format!("{:.2}", t)),
    })
}

fn kl_type_to_kline_period(kl_type: i32) -> Result<KlinePeriod, MooError> {
    use proto::qot_common::KlType;
    match kl_type {
        x if x == KlType::KlType1min as i32 => Ok(KlinePeriod::Min1),
        x if x == KlType::KlType3min as i32 => Ok(KlinePeriod::Min3),
        x if x == KlType::KlType5min as i32 => Ok(KlinePeriod::Min5),
        x if x == KlType::KlType15min as i32 => Ok(KlinePeriod::Min15),
        x if x == KlType::KlType30min as i32 => Ok(KlinePeriod::Min30),
        x if x == KlType::Day as i32 => Ok(KlinePeriod::Day),
        x if x == KlType::Week as i32 => Ok(KlinePeriod::Week),
        x if x == KlType::Month as i32 => Ok(KlinePeriod::Month),
        other => Err(MooError::UnexpectedResponse(format!(
            "unknown KLType in Kline push: {other}"
        ))),
    }
}

pub fn decode_kline_push(
    packet: &crate::transport::codec::OpendPacket,
) -> Result<GetCandlesResult, MooError> {
    use prost::Message;
    if packet.proto_id != QOT_UPDATE_KL_PROTO_ID {
        return Err(MooError::UnexpectedResponse(format!(
            "expected Qot_UpdateKL proto {}, got {}",
            QOT_UPDATE_KL_PROTO_ID, packet.proto_id
        )));
    }
    let response = proto::qot_update_kl::Response::decode(packet.body.clone())
        .map_err(|err| MooError::ProtobufDecode(err.to_string()))?;
    if response.ret_type != proto::common::RetType::Succeed as i32 {
        return Err(MooError::opend_rejected(
            "Qot_UpdateKL",
            response.ret_type,
            response.ret_msg,
        ));
    }
    let s2c = response
        .s2c
        .ok_or_else(|| MooError::UnexpectedResponse("Qot_UpdateKL missing s2c".into()))?;
    let security = crate::opend::market_state::from_proto_security(s2c.security);
    let period = kl_type_to_kline_period(s2c.kl_type)?;
    let candles: Vec<CandleView> = s2c
        .kl_list
        .into_iter()
        .filter_map(candle_view_from_proto)
        .collect();
    // P219: raw UpdateKL trace (opt-in; can be per-tick). User sets
    // MOO_TRACE_CANDLE_PIPELINE=1 for the noisy live trace.
    if std::env::var("MOO_TRACE_CANDLE_PIPELINE")
        .is_ok_and(|value| value == "1" || value.eq_ignore_ascii_case("true"))
    {
        let last = candles.last();
        tracing::info!(
            target = "candle.runtime",
            stage = "CANDLE_PIPELINE",
            step = "updatekl_raw",
            security = %crate::api::helpers::format_symbol(&security),
            kl_type = s2c.kl_type,
            count = candles.len(),
            last_time = ?last.map(|c| c.time.as_str()),
            last_is_blank = ?last.map(|c| c.is_blank),
            last_close = ?last.map(|c| c.close.as_str()),
            last_volume = ?last.map(|c| c.volume),
            "CANDLE_PIPELINE"
        );
    }
    Ok(GetCandlesResult {
        security,
        period,
        candles,
        update_time: s2c.name.filter(|n| !n.is_empty()),
        freshness: None,
    })
}

// ---- Timeline/RT push decoder (Phase 063) ----

pub const QOT_UPDATE_RT_PROTO_ID: u32 = 3009;

pub fn decode_timeline_push(
    packet: &crate::transport::codec::OpendPacket,
) -> Result<GetTimelineResult, MooError> {
    use prost::Message;
    if packet.proto_id != QOT_UPDATE_RT_PROTO_ID {
        return Err(MooError::UnexpectedResponse(format!(
            "expected Qot_UpdateRT proto {}, got {}",
            QOT_UPDATE_RT_PROTO_ID, packet.proto_id
        )));
    }
    let response = proto::qot_update_rt::Response::decode(packet.body.clone())
        .map_err(|err| MooError::ProtobufDecode(err.to_string()))?;
    if response.ret_type != proto::common::RetType::Succeed as i32 {
        return Err(MooError::opend_rejected(
            "Qot_UpdateRT",
            response.ret_type,
            response.ret_msg,
        ));
    }
    let s2c = response
        .s2c
        .ok_or_else(|| MooError::UnexpectedResponse("Qot_UpdateRT missing s2c".into()))?;
    let security = crate::opend::market_state::from_proto_security(s2c.security);
    let previous_close = s2c
        .rt_list
        .iter()
        .find_map(|point| point.last_close_price.filter(|p| p.is_finite()))
        .map(|p| format!("{p:.6}"));
    let raw_count = s2c.rt_list.len();
    let points: Vec<TimelinePointView> = s2c
        .rt_list
        .into_iter()
        .filter_map(|point| timeline_point_from_proto(point, previous_close.clone()))
        .collect();
    tracing::info!(
        target: "timeline_pipeline",
        stage = "push_decode",
        symbol = %crate::api::helpers::format_symbol(&security),
        raw_count,
        decoded_count = points.len(),
        dropped_count = raw_count.saturating_sub(points.len()),
        "TIMELINE_PIPELINE_STAGE"
    );
    let session = crate::opend::get_timeline::session_metadata_from_points(&points, &security);
    Ok(GetTimelineResult {
        security,
        points,
        update_time: s2c.name.filter(|n| !n.is_empty()),
        freshness: None,
        session,
    })
}

fn timeline_point_from_proto(
    ts: proto::qot_common::TimeShare,
    previous_close: Option<String>,
) -> Option<TimelinePointView> {
    let price = ts.price?;
    if !price.is_finite() {
        return None;
    }
    Some(TimelinePointView {
        time: ts.time,
        price: format!("{:.6}", price),
        volume: ts.hp_volume.map(|v| v.round() as i64).or(ts.volume),
        previous_close,
        avg_price: ts
            .avg_price
            .filter(|p| p.is_finite())
            .map(|p| format!("{:.6}", p)),
    })
}

#[cfg(test)]
mod tests {
    use super::kl_type_to_kline_period;
    use crate::proto::qot_common::KlType;
    use crate::KlinePeriod;

    #[test]
    fn native_min3_updatekl_mapping_is_preserved() {
        assert_eq!(
            kl_type_to_kline_period(KlType::KlType3min as i32).unwrap(),
            KlinePeriod::Min3
        );
    }
}
