use prost::Message;

use crate::{
    api::{CandleView, DataFreshness, KlinePeriod, Security},
    opend::OpendRateLimitKey,
    proto, MooError,
};

use super::{market_state::to_proto_security, OpendRequester};

/// Official Futu OpenD protocol ID for Qot_GetKL.
pub const QOT_GET_KL_PROTO_ID: u32 = super::protocol_ids::QOT_GET_KL;
pub const DEFAULT_REHAB_TYPE: i32 = proto::qot_common::RehabType::None as i32;
pub const KL_TYPE_1MIN: i32 = proto::qot_common::KlType::KlType1min as i32;
pub const KL_TYPE_3MIN: i32 = proto::qot_common::KlType::KlType3min as i32;
pub const KL_TYPE_5MIN: i32 = proto::qot_common::KlType::KlType5min as i32;
pub const KL_TYPE_10MIN: i32 = proto::qot_common::KlType::KlType10min as i32;
pub const KL_TYPE_15MIN: i32 = proto::qot_common::KlType::KlType15min as i32;
pub const KL_TYPE_30MIN: i32 = proto::qot_common::KlType::KlType30min as i32;
pub const KL_TYPE_60MIN: i32 = proto::qot_common::KlType::KlType60min as i32;
pub const KL_TYPE_120MIN: i32 = proto::qot_common::KlType::KlType120min as i32;
pub const KL_TYPE_180MIN: i32 = proto::qot_common::KlType::KlType180min as i32;
pub const KL_TYPE_240MIN: i32 = proto::qot_common::KlType::KlType240min as i32;
pub const KL_TYPE_DAY: i32 = proto::qot_common::KlType::Day as i32;
pub const KL_TYPE_WEEK: i32 = proto::qot_common::KlType::Week as i32;
pub const KL_TYPE_MONTH: i32 = proto::qot_common::KlType::Month as i32;
pub const KL_TYPE_QUARTER: i32 = proto::qot_common::KlType::Quarter as i32;
pub const KL_TYPE_YEAR: i32 = proto::qot_common::KlType::Year as i32;
pub const DEFAULT_KL_REQUEST_NUM: i32 = 200;

pub async fn get_kline(
    requester: &OpendRequester,
    security: Security,
    period: KlinePeriod,
    limit: i32,
) -> Result<GetCandlesResult, MooError> {
    let kl_type = kline_period_to_kl_type(period)?;
    let request = build_get_kl_request(&security, kl_type, limit);
    let request_bytes = request.encode_to_vec();
    tracing::info!(
        symbol = %crate::api::helpers::format_symbol(&security),
        market = ?security.market,
        kl_type,
        rehab_type = DEFAULT_REHAB_TYPE,
        req_num = limit,
        protocol_id = QOT_GET_KL_PROTO_ID,
        encoded_bytes = request_bytes.len(),
        "PHASE016 stage=GETKL_REQUEST"
    );
    let packet = requester
        .request(
            OpendRateLimitKey::QuoteGetCandles,
            QOT_GET_KL_PROTO_ID,
            request_bytes,
        )
        .await?;
    let response_bytes = packet.body.len();
    let response = proto::qot_get_kl::Response::decode(packet.body)
        .map_err(|err| MooError::ProtobufDecode(err.to_string()))?;
    tracing::info!(
        request_id = packet.serial_no,
        return_code = response.ret_type,
        return_message = ?response.ret_msg,
        has_s2c = response.s2c.is_some(),
        response_bytes,
        "PHASE016 stage=GETKL_RESPONSE"
    );
    if response.ret_type != proto::common::RetType::Succeed as i32 {
        let message = format!(
            "Qot_GetKL retType={} errCode={:?} retMsg={}",
            response.ret_type,
            response.err_code,
            response.ret_msg.clone().unwrap_or_default()
        );
        if message.contains("Before calling") && message.contains("subscribe") {
            return Err(MooError::subscription_required(
                "Qot_GetKL",
                "KL_1Min",
                response.ret_type,
                message,
            ));
        }
        return Err(MooError::opend_rejected(
            "Qot_GetKL",
            response.ret_type,
            Some(message),
        ));
    }
    let s2c = response
        .s2c
        .ok_or_else(|| MooError::UnexpectedResponse("Qot_GetKL missing s2c".into()))?;
    validate_get_kl_security(&s2c.security, &security)?;
    candles_result_from_proto(s2c, security, period)
}

pub struct GetCandlesResult {
    pub security: Security,
    pub period: KlinePeriod,
    pub candles: Vec<CandleView>,
    pub update_time: Option<String>,
    pub freshness: Option<DataFreshness>,
}

fn build_get_kl_request(
    security: &Security,
    kl_type: i32,
    req_num: i32,
) -> proto::qot_get_kl::Request {
    proto::qot_get_kl::Request {
        c2s: proto::qot_get_kl::C2s {
            rehab_type: DEFAULT_REHAB_TYPE,
            kl_type,
            security: to_proto_security(security),
            req_num,
            header: None,
        },
    }
}

pub fn kline_period_to_kl_type(period: KlinePeriod) -> Result<i32, MooError> {
    match period {
        KlinePeriod::Min1 => Ok(KL_TYPE_1MIN),
        KlinePeriod::Min3 => Ok(KL_TYPE_3MIN),
        KlinePeriod::Min5 => Ok(KL_TYPE_5MIN),
        KlinePeriod::Min10 => Ok(KL_TYPE_10MIN),
        KlinePeriod::Min15 => Ok(KL_TYPE_15MIN),
        KlinePeriod::Min30 => Ok(KL_TYPE_30MIN),
        KlinePeriod::Min60 => Ok(KL_TYPE_60MIN),
        KlinePeriod::Min120 => Ok(KL_TYPE_120MIN),
        KlinePeriod::Min180 => Ok(KL_TYPE_180MIN),
        KlinePeriod::Min240 => Ok(KL_TYPE_240MIN),
        KlinePeriod::Day => Ok(KL_TYPE_DAY),
        KlinePeriod::Week => Ok(KL_TYPE_WEEK),
        KlinePeriod::Month => Ok(KL_TYPE_MONTH),
        KlinePeriod::Quarter => Ok(KL_TYPE_QUARTER),
        KlinePeriod::Year => Ok(KL_TYPE_YEAR),
    }
}

fn validate_get_kl_security(
    actual: &proto::qot_common::Security,
    expected: &Security,
) -> Result<(), MooError> {
    let actual = crate::opend::market_state::from_proto_security(actual.clone());
    if &actual != expected {
        return Err(MooError::UnexpectedResponse(format!(
            "Qot_GetKL security mismatch: expected {:?}, got {:?}",
            expected, actual
        )));
    }
    Ok(())
}

fn candles_result_from_proto(
    s2c: proto::qot_get_kl::S2c,
    security: Security,
    period: KlinePeriod,
) -> Result<GetCandlesResult, MooError> {
    let raw_bar_count = s2c.kl_list.len();
    let candles = s2c
        .kl_list
        .into_iter()
        .map(|candle| {
            candle_view_from_proto(candle)
                .ok_or_else(|| MooError::UnexpectedResponse("Qot_GetKL malformed candle".into()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    tracing::info!(
        raw_bar_count,
        decoded_bar_count = candles.len(),
        converted_point_count = candles.len(),
        rejected_count = 0usize,
        "PHASE016 stage=GETKL_DECODE"
    );
    if std::env::var("MOO_TRACE_CANDLES")
        .is_ok_and(|value| value == "1" || value.eq_ignore_ascii_case("true"))
    {
        let last = candles.last();
        tracing::info!(
            target = "candle.runtime",
            stage = "CANDLE_PIPELINE",
            step = "getkl_raw",
            security = %crate::api::helpers::format_symbol(&security),
            period = ?period,
            count = candles.len(),
            first_time = ?candles.first().map(|c| c.time.as_str()),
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

pub(crate) fn candle_view_from_proto(kl: proto::qot_common::KLine) -> Option<CandleView> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Market;

    fn test_security() -> Security {
        Security::new(Market::Us, "AAPL")
    }

    #[test]
    fn build_request_maps_security_and_kl_type() {
        let request =
            build_get_kl_request(&test_security(), proto::qot_common::KlType::Day as i32, 100);
        let c2s = request.c2s;
        assert_eq!(c2s.kl_type, proto::qot_common::KlType::Day as i32);
        assert_eq!(c2s.req_num, 100);
        assert_eq!(c2s.security.code, "AAPL");
    }

    #[test]
    fn min3_maps_to_native_3min_kl_type() {
        // P204 test 9 — K_3M identity is preserved end-to-end: the Min3 period
        // maps to KlType3min in the GetKL request (no accidental K_1M mismatch).
        assert_eq!(
            kline_period_to_kl_type(KlinePeriod::Min3).unwrap(),
            KL_TYPE_3MIN
        );
        assert_eq!(
            kline_period_to_kl_type(KlinePeriod::Min1).unwrap(),
            KL_TYPE_1MIN
        );
        assert_ne!(KL_TYPE_3MIN, KL_TYPE_1MIN);
    }

    #[test]
    fn kline_period_maps_all_supported_variants() {
        assert!(kline_period_to_kl_type(KlinePeriod::Min1).is_ok());
        assert!(kline_period_to_kl_type(KlinePeriod::Min5).is_ok());
        assert!(kline_period_to_kl_type(KlinePeriod::Min15).is_ok());
        assert!(kline_period_to_kl_type(KlinePeriod::Min30).is_ok());
        assert!(kline_period_to_kl_type(KlinePeriod::Day).is_ok());
        assert!(kline_period_to_kl_type(KlinePeriod::Week).is_ok());
        assert!(kline_period_to_kl_type(KlinePeriod::Month).is_ok());
    }

    #[test]
    fn candle_view_from_proto_projects_display_safe_fields() {
        let candle = candle_view_from_proto(proto::qot_common::KLine {
            time: "2026-06-22".to_string(),
            is_blank: false,
            high_price: Some(101.25),
            open_price: Some(100.50),
            low_price: Some(99.75),
            close_price: Some(101.00),
            volume: Some(10000),
            turnover: Some(1005000.0),
            pe: None,
            change_rate: None,
            last_close_price: None,
            timestamp: Some(1_782_093_660.0),
            hp_volume: None,
            turnover_rate: None,
        })
        .unwrap();

        assert_eq!(candle.time, "2026-06-22");
        assert_eq!(candle.open, "100.500000");
        assert_eq!(candle.high, "101.250000");
        assert_eq!(candle.low, "99.750000");
        assert_eq!(candle.close, "101.000000");
        assert_eq!(candle.volume, 10000);
        assert_eq!(candle.turnover.as_deref(), Some("1005000.00"));
    }

    #[test]
    fn non_finite_ohlc_returns_none() {
        let candle = candle_view_from_proto(proto::qot_common::KLine {
            time: "test".to_string(),
            is_blank: false,
            high_price: Some(f64::NAN),
            open_price: Some(100.0),
            low_price: Some(99.0),
            close_price: Some(100.0),
            volume: Some(100),
            turnover: Some(0.0),
            pe: None,
            change_rate: None,
            last_close_price: None,
            timestamp: None,
            hp_volume: None,
            turnover_rate: None,
        });
        assert!(candle.is_none());
    }

    #[test]
    fn candle_with_hp_volume_uses_hp_volume() {
        let candle = candle_view_from_proto(proto::qot_common::KLine {
            time: "test".to_string(),
            is_blank: false,
            high_price: Some(101.0),
            open_price: Some(100.0),
            low_price: Some(99.0),
            close_price: Some(100.0),
            volume: Some(100),
            turnover: Some(0.0),
            pe: None,
            change_rate: None,
            last_close_price: None,
            timestamp: None,
            hp_volume: Some(150.5),
            turnover_rate: None,
        })
        .unwrap();
        assert_eq!(candle.volume, 151);
    }
}
