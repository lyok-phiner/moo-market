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
    let request = build_get_timeline_request(&security);
    let packet = requester
        .request(
            OpendRateLimitKey::QuoteGetTimeline,
            QOT_GET_RT_PROTO_ID,
            request.encode_to_vec(),
        )
        .await?;
    let response = proto::qot_get_rt::Response::decode(packet.body)
        .map_err(|err| MooError::ProtobufDecode(err.to_string()))?;
    if response.ret_type != proto::common::RetType::Succeed as i32 {
        let message = response
            .ret_msg
            .unwrap_or_else(|| format!("Qot_GetRT retType={}", response.ret_type));
        if message.contains("Before calling") {
            return Ok(GetTimelineResult {
                security,
                points: Vec::new(),
                update_time: None,
                freshness: None,
            });
        }
        return Err(MooError::opend_rejected(
            "Qot_GetRT",
            response.ret_type,
            Some(message),
        ));
    }
    response
        .s2c
        .map(|s2c| timeline_result_from_proto(s2c, security))
        .ok_or_else(|| MooError::UnexpectedResponse("Qot_GetRT missing s2c".into()))
}

pub struct GetTimelineResult {
    pub security: Security,
    pub points: Vec<TimelinePointView>,
    pub update_time: Option<String>,
    pub freshness: Option<DataFreshness>,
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
    let points: Vec<TimelinePointView> = s2c
        .rt_list
        .into_iter()
        .filter_map(timeline_point_from_proto)
        .collect();
    GetTimelineResult {
        security,
        points,
        update_time: s2c.name.filter(|n| !n.is_empty()),
        freshness: None,
    }
}

fn timeline_point_from_proto(ts: proto::qot_common::TimeShare) -> Option<TimelinePointView> {
    let price = ts.price?;
    if !price.is_finite() {
        return None;
    }
    Some(TimelinePointView {
        time: ts.time,
        price: format!("{:.6}", price),
        volume: ts.hp_volume.map(|v| v.round() as i64).or(ts.volume),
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
        let point = timeline_point_from_proto(proto::qot_common::TimeShare {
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
        })
        .unwrap();

        assert_eq!(point.time, "2026-06-22 10:00:00");
        assert_eq!(point.price, "100.250000");
        assert_eq!(point.volume, Some(5003));
        assert_eq!(point.avg_price.as_deref(), Some("100.100000"));
    }

    #[test]
    fn non_finite_price_returns_none() {
        let point = timeline_point_from_proto(proto::qot_common::TimeShare {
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
        });
        assert!(point.is_none());
    }

    #[test]
    fn missing_price_returns_none() {
        let point = timeline_point_from_proto(proto::qot_common::TimeShare {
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
        });
        assert!(point.is_none());
    }

    #[test]
    fn hp_volume_takes_precedence() {
        let point = timeline_point_from_proto(proto::qot_common::TimeShare {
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
        })
        .unwrap();
        assert_eq!(point.volume, Some(5003));
    }

    #[test]
    fn volume_falls_back_to_integer() {
        let point = timeline_point_from_proto(proto::qot_common::TimeShare {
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
        })
        .unwrap();
        assert_eq!(point.volume, Some(5000));
    }
}
