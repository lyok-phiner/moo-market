//! OpenD protocol: Qot_RequestHistoryKL — historical K-line data with date range.
//!
//! This protocol is an alternative to Qot_GetKL for OpenD servers that do not
//! support the older one-shot request. Qot_RequestHistoryKL requires a begin time
//! and end time, and supports pagination.
//!
//! Official protocol ID: 3103.
//! Override with MOO_OVERRIDE_HISTORY_KL_PROTO_ID env var for server-specific differences.

use prost::Message;

use crate::{
    api::{CandleView, DataFreshness, KlinePeriod, Security},
    opend::OpendRateLimitKey,
    proto, MooError,
};

use super::{get_kline::kline_period_to_kl_type, market_state::to_proto_security, OpendRequester};

/// Get the protocol ID for Qot_RequestHistoryKL.
/// Official documented ID: 3103.
/// Override with MOO_OVERRIDE_HISTORY_KL_PROTO_ID env var for server-specific differences.
pub fn qot_request_history_kl_proto_id() -> u32 {
    if let Ok(val) = std::env::var("MOO_OVERRIDE_HISTORY_KL_PROTO_ID") {
        if let Ok(id) = val.parse::<u32>() {
            tracing::info!("Using custom history K-line protocol ID: {}", id);
            return id;
        }
    }
    3103
}

/// Fetch historical K-line bars using Qot_RequestHistoryKL.
///
/// `begin_time` and `end_time` are date/time strings in "yyyy-MM-dd HH:mm:ss" format.
/// `max_count` limits the number of bars returned (pass 0 for no limit).
pub async fn request_history_kline(
    requester: &OpendRequester,
    security: &Security,
    period: KlinePeriod,
    begin_time: &str,
    end_time: &str,
    max_count: i32,
) -> Result<GetHistoryKlineResult, MooError> {
    request_history_kline_page(
        requester, security, period, begin_time, end_time, max_count, None,
    )
    .await
}

/// Fetch one page of historical K-lines. The caller must continue with
/// `next_req_key` until the server omits it.
pub async fn request_history_kline_page(
    requester: &OpendRequester,
    security: &Security,
    period: KlinePeriod,
    begin_time: &str,
    end_time: &str,
    max_count: i32,
    next_req_key: Option<Vec<u8>>,
) -> Result<GetHistoryKlineResult, MooError> {
    let kl_type = kline_period_to_kl_type(period)?;
    let request = build_request(
        security,
        kl_type,
        begin_time,
        end_time,
        max_count,
        next_req_key,
    );
    let proto_id = qot_request_history_kl_proto_id();
    tracing::info!(
        target: "timeline_baseline",
        stage = "history_request",
        protocol_id = proto_id,
        symbol = %crate::api::helpers::format_symbol(security),
        kl_type,
        begin_time,
        end_time,
        max_count,
        extended_time = ?request.c2s.extended_time,
        session = ?request.c2s.session,
        has_page_key = request.c2s.next_req_key.is_some(),
        "TIMELINE_BASELINE_STAGE"
    );

    let packet = requester
        .request(
            OpendRateLimitKey::QuoteGetCandles,
            proto_id,
            request.encode_to_vec(),
        )
        .await?;

    let response = proto::qot_request_history_kl::Response::decode(packet.body)
        .map_err(|err| MooError::ProtobufDecode(err.to_string()))?;

    if response.ret_type != proto::common::RetType::Succeed as i32 {
        return Err(MooError::opend_rejected(
            "Qot_RequestHistoryKL",
            response.ret_type,
            response.ret_msg,
        ));
    }

    let s2c = response
        .s2c
        .ok_or_else(|| MooError::UnexpectedResponse("Qot_RequestHistoryKL missing s2c".into()))?;

    let raw_count = s2c.kl_list.len();
    let candles: Vec<CandleView> = s2c
        .kl_list
        .into_iter()
        .filter_map(crate::opend::get_kline::candle_view_from_proto)
        .collect();
    tracing::info!(
        target: "timeline_baseline",
        stage = "history_response",
        symbol = %crate::api::helpers::format_symbol(security),
        raw_count,
        valid_count = candles.len(),
        has_next_page = s2c.next_req_key.is_some(),
        first_timestamp = ?candles.first().map(|value| &value.time),
        last_timestamp = ?candles.last().map(|value| &value.time),
        "TIMELINE_BASELINE_STAGE"
    );

    let freshness = DataFreshness {
        last_update_ms: None,
        age_ms: None,
        stale_after_ms: i64::MAX,
        is_stale: false,
    };

    Ok(GetHistoryKlineResult {
        security: security.clone(),
        period,
        candles,
        freshness: Some(freshness),
        next_req_key: s2c.next_req_key,
    })
}

fn build_request(
    security: &Security,
    kl_type: i32,
    begin_time: &str,
    end_time: &str,
    max_count: i32,
    next_req_key: Option<Vec<u8>>,
) -> proto::qot_request_history_kl::Request {
    proto::qot_request_history_kl::Request {
        c2s: proto::qot_request_history_kl::C2s {
            rehab_type: crate::opend::get_kline::DEFAULT_REHAB_TYPE,
            kl_type,
            security: to_proto_security(security),
            begin_time: begin_time.to_string(),
            end_time: end_time.to_string(),
            max_ack_kl_num: if max_count > 0 { Some(max_count) } else { None },
            need_kl_fields_flag: None,
            next_req_key,
            extended_time: Some(false),
            session: Some(proto::common::Session::Rth as i32),
            header: None,
        },
    }
}

/// Result of a Qot_RequestHistoryKL call.
#[derive(Debug, Clone)]
pub struct GetHistoryKlineResult {
    pub security: Security,
    pub period: KlinePeriod,
    pub candles: Vec<CandleView>,
    pub freshness: Option<DataFreshness>,
    /// Non-empty if there are more pages to fetch.
    pub next_req_key: Option<Vec<u8>>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Market, Security};

    fn test_security() -> Security {
        Security::new(Market::Us, "AAPL")
    }

    #[test]
    fn build_request_contains_security_and_period() {
        let sec = test_security();
        let req = build_request(
            &sec,
            1,
            "2024-01-01 09:30:00",
            "2024-01-01 16:00:00",
            100,
            None,
        );
        let c2s = req.c2s;
        assert_eq!(c2s.kl_type, 1);
        assert_eq!(c2s.begin_time, "2024-01-01 09:30:00");
        assert_eq!(c2s.end_time, "2024-01-01 16:00:00");
        assert_eq!(c2s.max_ack_kl_num, Some(100));
        assert_eq!(c2s.security.code, "AAPL");
    }

    #[test]
    fn build_request_zero_max_count_omits_field() {
        let sec = test_security();
        let req = build_request(&sec, 2, "2024-01-01", "2024-01-02", 0, None);
        let c2s = req.c2s;
        assert_eq!(c2s.max_ack_kl_num, None);
    }

    #[test]
    fn build_request_rehab_type_is_none() {
        let sec = test_security();
        let req = build_request(&sec, 3, "2024-01-01", "2024-01-02", 50, None);
        let c2s = req.c2s;
        assert_eq!(c2s.rehab_type, crate::opend::get_kline::DEFAULT_REHAB_TYPE);
    }

    #[test]
    fn qot_request_history_kl_proto_id_default_is_3103() {
        let id = super::qot_request_history_kl_proto_id();
        assert_eq!(id, 3103, "Qot_RequestHistoryKL default must be 3103");
    }
}
