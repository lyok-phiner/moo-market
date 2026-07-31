use prost::Message;

use crate::{
    api::{DataFreshness, Security, TimelinePointView},
    opend::OpendRateLimitKey,
    proto, MooError,
};

use super::{market_state::to_proto_security, OpendRequester};

pub const QOT_GET_RT_PROTO_ID: u32 = 3008;
pub const MAX_TIMELINE_POINTS: usize = 1000;

pub async fn get_timeline(
    requester: &OpendRequester,
    security: Security,
) -> Result<GetTimelineResult, MooError> {
    let started = std::time::Instant::now();
    let request = build_get_timeline_request(&security);
    let request_bytes = request.encode_to_vec();
    tracing::info!(
        symbol = %crate::api::helpers::format_symbol(&security),
        market = ?security.market,
        security_code = %security.code,
        protocol_id = QOT_GET_RT_PROTO_ID,
        encoded_bytes = request_bytes.len(),
        "PHASE016 stage=GETRT_REQUEST"
    );
    let packet = requester
        .request(
            OpendRateLimitKey::QuoteGetTimeline,
            QOT_GET_RT_PROTO_ID,
            request_bytes,
        )
        .await?;
    let response_bytes = packet.body.len();
    save_raw_get_rt_response(&security, packet.serial_no, &packet.body);
    let response = proto::qot_get_rt::Response::decode(packet.body)
        .map_err(|err| MooError::ProtobufDecode(err.to_string()))?;
    tracing::info!(
        request_id = packet.serial_no,
        symbol = %crate::api::helpers::format_symbol(&security),
        market = ?security.market,
        return_code = response.ret_type,
        error_message = ?response.ret_msg,
        response_latency_ms = started.elapsed().as_millis() as u64,
        "QOT_GET_RT_RESPONSE_TRACE stage=QOT_GET_RT_RESPONSE_RECEIVED"
    );
    tracing::info!(
        request_id = packet.serial_no,
        symbol = %crate::api::helpers::format_symbol(&security),
        has_s2c = response.s2c.is_some(),
        response_bytes,
        "PHASE016 stage=GETRT_RESPONSE"
    );
    if response.ret_type != proto::common::RetType::Succeed as i32 {
        let message = response
            .ret_msg
            .unwrap_or_else(|| format!("Qot_GetRT retType={}", response.ret_type));
        if message.contains("Before calling") {
            return Err(MooError::subscription_required(
                "Qot_GetRT",
                "RT",
                response.ret_type,
                message,
            ));
        }
        return Err(MooError::opend_rejected(
            "Qot_GetRT",
            response.ret_type,
            Some(message),
        ));
    }
    response
        .s2c
        .map(|s2c| {
            let result = timeline_result_from_proto(s2c, security.clone());
            tracing::info!(
                request_id = packet.serial_no,
                symbol = %crate::api::helpers::format_symbol(&security),
                point_count = result.points.len(),
                first_timestamp = ?result.points.first().map(|point| &point.time),
                last_timestamp = ?result.points.last().map(|point| &point.time),
                session = ?result.session.as_ref().map(|session| &session.market_date),
                response_latency_ms = started.elapsed().as_millis() as u64,
                empty_reason = result.points.is_empty().then_some("no_rt_data_points"),
                "QOT_GET_RT_RESPONSE_TRACE stage=QOT_GET_RT_RESULT"
            );
            tracing::info!(
                request_id = packet.serial_no,
                symbol = %crate::api::helpers::format_symbol(&security),
                point_count = result.points.len(),
                first_timestamp = ?result.points.first().map(|point| &point.time),
                last_timestamp = ?result.points.last().map(|point| &point.time),
                empty_reason = result.points.is_empty().then_some("no_rt_data_points"),
                "TIMELINE_IPC_TRACE stage=PROTOBUF_DECODE"
            );
            result
        })
        .ok_or_else(|| MooError::UnexpectedResponse("Qot_GetRT missing s2c".into()))
}

pub struct GetTimelineResult {
    pub security: Security,
    pub points: Vec<TimelinePointView>,
    pub update_time: Option<String>,
    pub freshness: Option<DataFreshness>,
    pub session: Option<crate::api::MarketSessionMetadata>,
}

fn save_raw_get_rt_response(security: &Security, request_id: u32, body: &[u8]) {
    let Ok(directory) = std::env::var("MOO_L5_RAW_DIR") else {
        return;
    };
    let _ = std::fs::create_dir_all(&directory);
    let symbol = crate::api::helpers::format_symbol(security).replace(['.', ':', '/'], "_");
    let path = std::path::Path::new(&directory).join(format!("getrt-{symbol}-{request_id}.bin"));
    if let Err(error) = std::fs::write(&path, body) {
        tracing::warn!(?path, %error, "L5_RAW_GETRT_SAVE_FAILED");
    } else {
        tracing::info!(?path, bytes = body.len(), "L5_RAW_GETRT_SAVED");
    }
}

fn build_get_timeline_request(security: &Security) -> proto::qot_get_rt::Request {
    proto::qot_get_rt::Request {
        c2s: proto::qot_get_rt::C2s {
            security: to_proto_security(security),
            header: None,
        },
    }
}

fn timeline_result_from_proto(
    s2c: proto::qot_get_rt::S2c,
    security: Security,
) -> GetTimelineResult {
    let raw_repeated_count = s2c.rt_list.len();
    let previous_close = s2c
        .rt_list
        .iter()
        .find_map(|point| point.last_close_price.filter(|p| p.is_finite()))
        .map(|p| format!("{p:.6}"));
    let points: Vec<TimelinePointView> = s2c
        .rt_list
        .into_iter()
        .filter_map(|point| timeline_point_from_proto(point, previous_close.clone()))
        .collect();
    let session = session_metadata_from_points(&points, &security);
    tracing::info!(
        raw_repeated_count,
        converted_point_count = points.len(),
        rejected_count = raw_repeated_count.saturating_sub(points.len()),
        "PHASE016 stage=GETRT_DECODE"
    );
    tracing::info!(
        symbol = %crate::api::helpers::format_symbol(&security),
        point_count = points.len(),
        first_timestamp = ?points.first().map(|point| &point.time),
        last_timestamp = ?points.last().map(|point| &point.time),
        session_date = ?session.as_ref().map(|value| &value.market_date),
        "TIMELINE_TRACE stage=opend_response"
    );
    GetTimelineResult {
        security,
        points,
        update_time: s2c.name.filter(|n| !n.is_empty()),
        freshness: None,
        session,
    }
}

pub(crate) fn session_metadata_from_points(
    points: &[TimelinePointView],
    security: &Security,
) -> Option<crate::api::MarketSessionMetadata> {
    let market_date = points.first()?.time.get(..10)?.to_string();
    let minutes = points
        .iter()
        .filter_map(|point| parse_local_minute(&point.time))
        .collect::<Vec<_>>();
    let open = *minutes.iter().min()?;
    let close = minutes.iter().max()?.checked_add(1)?;
    let session_minutes = close.checked_sub(open)?;
    (session_minutes > 0).then_some(crate::api::MarketSessionMetadata {
        market_date,
        session_open: format_minute(open),
        session_close: format_minute(close),
        session_minutes,
        timezone: market_timezone(&security.market).to_string(),
        previous_close: points.first()?.previous_close.clone(),
    })
}

fn parse_local_minute(value: &str) -> Option<u16> {
    Some(value.get(11..13)?.parse::<u16>().ok()? * 60 + value.get(14..16)?.parse::<u16>().ok()?)
}

fn format_minute(value: u16) -> String {
    format!("{:02}:{:02}:00", value / 60, value % 60)
}

fn market_timezone(market: &crate::api::Market) -> &'static str {
    match market {
        crate::api::Market::Us => "America/New_York",
        crate::api::Market::Hk => "Asia/Hong_Kong",
        crate::api::Market::Cn => "Asia/Shanghai",
        crate::api::Market::Unknown(_) => "UTC",
    }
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
    use super::*;
    use crate::api::Market;

    fn test_security() -> Security {
        Security::new(Market::Us, "AAPL")
    }

    #[test]
    fn rt_protocol_id_is_3008() {
        assert_eq!(QOT_GET_RT_PROTO_ID, 3008);
    }

    #[test]
    fn build_request_maps_security() {
        let request = build_get_timeline_request(&test_security());
        assert_eq!(request.c2s.security.code, "AAPL");
    }

    #[test]
    fn timeline_point_from_proto_projects_display_safe_fields() {
        let point = timeline_point_from_proto(
            proto::qot_common::TimeShare {
                time: "2026-06-22 10:00:00".to_string(),
                minute: 600,
                is_blank: false,
                price: Some(100.25),
                last_close_price: Some(99.50),
                avg_price: Some(100.10),
                volume: Some(5000),
                turnover: Some(501250.0),
                timestamp: Some(1_782_093_660.0),
                hp_volume: Some(5002.5),
            },
            None,
        )
        .unwrap();

        assert_eq!(point.time, "2026-06-22 10:00:00");
        assert_eq!(point.price, "100.250000");
        assert_eq!(point.volume, Some(5003));
        assert_eq!(point.avg_price.as_deref(), Some("100.100000"));
    }

    #[test]
    fn non_finite_price_returns_none() {
        let point = timeline_point_from_proto(
            proto::qot_common::TimeShare {
                time: "test".to_string(),
                minute: 0,
                is_blank: false,
                price: Some(f64::NAN),
                last_close_price: None,
                avg_price: None,
                volume: None,
                turnover: None,
                timestamp: None,
                hp_volume: None,
            },
            None,
        );
        assert!(point.is_none());
    }

    #[test]
    fn missing_price_returns_none() {
        let point = timeline_point_from_proto(
            proto::qot_common::TimeShare {
                time: "test".to_string(),
                minute: 0,
                is_blank: false,
                price: None,
                last_close_price: None,
                avg_price: None,
                volume: None,
                turnover: None,
                timestamp: None,
                hp_volume: None,
            },
            None,
        );
        assert!(point.is_none());
    }

    #[test]
    fn hp_volume_takes_precedence() {
        let point = timeline_point_from_proto(
            proto::qot_common::TimeShare {
                time: "test".to_string(),
                minute: 0,
                is_blank: false,
                price: Some(100.0),
                last_close_price: None,
                avg_price: None,
                volume: Some(5000),
                turnover: None,
                timestamp: None,
                hp_volume: Some(5002.5),
            },
            None,
        )
        .unwrap();
        assert_eq!(point.volume, Some(5003));
    }

    #[test]
    fn volume_falls_back_to_integer() {
        let point = timeline_point_from_proto(
            proto::qot_common::TimeShare {
                time: "test".to_string(),
                minute: 0,
                is_blank: false,
                price: Some(100.0),
                last_close_price: None,
                avg_price: None,
                volume: Some(5000),
                turnover: None,
                timestamp: None,
                hp_volume: None,
            },
            None,
        )
        .unwrap();
        assert_eq!(point.volume, Some(5000));
    }
}
