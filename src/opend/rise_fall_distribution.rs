//! OpenD protocol 3433 — Qot_GetRiseFallDistribution
//!
//! Retrieves the US market rise/fall distribution (market breadth) from OpenD.
//! Request uses market=US without a specific security/plate.

use prost::Message;

use crate::{
    api::{Market, MarketBreadthSnapshot, RiseFallDistributionType, RiseFallRange},
    opend::{market_state::from_proto_security, OpendRateLimitKey, OpendRequester},
    proto, MooError,
};

/// Protocol ID for Qot_GetRiseFallDistribution.
pub const QOT_GET_RISE_FALL_DISTRIBUTION_PROTO_ID: u32 = 3433;

/// Fetch the US market rise/fall distribution.
pub async fn get_rise_fall_distribution(
    requester: &OpendRequester,
) -> Result<MarketBreadthSnapshot, MooError> {
    let request = build_us_market_breadth_request();
    let packet = requester
        .request(
            OpendRateLimitKey::QuoteGetRiseFallDistribution,
            QOT_GET_RISE_FALL_DISTRIBUTION_PROTO_ID,
            request.encode_to_vec(),
        )
        .await?;
    let response = proto::qot_get_rise_fall_distribution::Response::decode(packet.body)
        .map_err(|err| MooError::ProtobufDecode(err.to_string()))?;
    map_response(response)
}

/// Build the request for US market breadth — no security, market=US only.
pub fn build_us_market_breadth_request() -> proto::qot_get_rise_fall_distribution::Request {
    proto::qot_get_rise_fall_distribution::Request {
        c2s: proto::qot_get_rise_fall_distribution::C2s {
            security: None,
            market: Some(proto::qot_common::QotMarket::UsSecurity as i32),
        },
    }
}

fn map_response(
    response: proto::qot_get_rise_fall_distribution::Response,
) -> Result<MarketBreadthSnapshot, MooError> {
    // Check retType
    if response.ret_type != proto::common::RetType::Succeed as i32 {
        return Err(MooError::UnexpectedResponse(
            response.ret_msg.unwrap_or_else(|| {
                format!("Qot_GetRiseFallDistribution retType={}", response.ret_type)
            }),
        ));
    }

    // s2c is required; missing is a protocol error
    let s2c = response.s2c.ok_or_else(|| {
        MooError::UnexpectedResponse("Qot_GetRiseFallDistribution missing s2c".into())
    })?;

    // Parse plate if present
    let plate = s2c.plate.map(from_proto_security);

    // Parse and normalize ranges
    let mut ranges: Vec<RiseFallRange> = s2c
        .range_list
        .into_iter()
        .map(map_range)
        .collect::<Result<Vec<_>, _>>()?;

    // Validate: no duplicate ranges
    validate_ranges(&ranges)?;

    // Sort: negative first, zero, positive, infinity at ends
    ranges.sort_by(compare_ranges);

    // Calculate total count
    let total_count: u64 = ranges.iter().map(|r| r.stock_count).sum();

    Ok(MarketBreadthSnapshot {
        market: Market::Us,
        plate,
        ranges,
        total_count,
        received_at: std::time::SystemTime::now(),
    })
}

fn map_range(
    range: proto::qot_get_rise_fall_distribution::RiseFallRange,
) -> Result<RiseFallRange, MooError> {
    let range_type = match range.r#type() {
        0 => RiseFallDistributionType::Unknown,
        1 => RiseFallDistributionType::RiseLimit,
        2 => RiseFallDistributionType::PositiveInfinity,
        3 => RiseFallDistributionType::NormalRange,
        4 => RiseFallDistributionType::NegativeInfinity,
        5 => RiseFallDistributionType::FallLimit,
        other => {
            return Err(MooError::UnexpectedResponse(format!(
                "Qot_GetRiseFallDistribution unknown DistributionType: {other}"
            )))
        }
    };

    // stock_count is optional in proto; default to 0 if absent
    let stock_count = range.stock_count.unwrap_or(0);

    // Validate stockCount is non-negative
    if stock_count < 0 {
        return Err(MooError::UnexpectedResponse(format!(
            "Qot_GetRiseFallDistribution negative stockCount: {stock_count}"
        )));
    }

    Ok(RiseFallRange {
        range_type,
        left_border: range.left_border,
        right_border: range.right_border,
        stock_count: stock_count as u64,
    })
}

fn validate_ranges(ranges: &[RiseFallRange]) -> Result<(), MooError> {
    // Check for duplicate ranges (same left+right+borders)
    for (i, a) in ranges.iter().enumerate() {
        for b in ranges.iter().skip(i + 1) {
            if a.left_border == b.left_border
                && a.right_border == b.right_border
                && a.range_type == b.range_type
            {
                return Err(MooError::UnexpectedResponse(format!(
                    "Qot_GetRiseFallDistribution duplicate range: left={:?} right={:?} type={:?}",
                    a.left_border, a.right_border, a.range_type
                )));
            }
        }
    }
    Ok(())
}

/// Sort ranges: NegativeInfinity first, then by left_border ascending,
/// then PositiveInfinity last.
fn compare_ranges(a: &RiseFallRange, b: &RiseFallRange) -> std::cmp::Ordering {
    use std::cmp::Ordering;

    // Infinity types get special ordering
    let a_is_neg_inf = a.range_type == RiseFallDistributionType::NegativeInfinity;
    let b_is_neg_inf = b.range_type == RiseFallDistributionType::NegativeInfinity;
    let a_is_pos_inf = a.range_type == RiseFallDistributionType::PositiveInfinity;
    let b_is_pos_inf = b.range_type == RiseFallDistributionType::PositiveInfinity;

    match (a_is_neg_inf, b_is_neg_inf, a_is_pos_inf, b_is_pos_inf) {
        (true, false, _, _) => return Ordering::Less,
        (false, true, _, _) => return Ordering::Greater,
        (_, _, true, false) => return Ordering::Greater,
        (_, _, false, true) => return Ordering::Less,
        (true, true, _, _) => return Ordering::Equal,
        (_, _, true, true) => return Ordering::Equal,
        _ => {}
    }

    // For normal ranges and limit types, sort by left_border, then right_border
    match (a.left_border, b.left_border) {
        (Some(la), Some(lb)) => la
            .cmp(&lb)
            .then_with(|| match (a.right_border, b.right_border) {
                (Some(ra), Some(rb)) => ra.cmp(&rb),
                _ => Ordering::Equal,
            }),
        (Some(_), None) => Ordering::Greater,
        (None, Some(_)) => Ordering::Less,
        (None, None) => Ordering::Equal,
    }
}

/// Helper to get DistributionType from proto (which uses `fn r#type()` due to Rust keyword).
#[allow(dead_code)]
trait RiseFallRangeProtoExt {
    fn r#type(&self) -> i32;
}

impl RiseFallRangeProtoExt for proto::qot_get_rise_fall_distribution::RiseFallRange {
    fn r#type(&self) -> i32 {
        self.r#type.unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn us_market_request_sets_market_without_plate() {
        let req = build_us_market_breadth_request();
        assert_eq!(
            req.c2s.market,
            Some(proto::qot_common::QotMarket::UsSecurity as i32)
        );
        assert!(req.c2s.security.is_none());
    }

    #[test]
    fn get_rise_fall_distribution_uses_protocol_3433() {
        assert_eq!(QOT_GET_RISE_FALL_DISTRIBUTION_PROTO_ID, 3433);
    }

    #[test]
    fn map_response_ok_with_ranges() {
        let ranges = vec![
            proto::qot_get_rise_fall_distribution::RiseFallRange {
                r#type: Some(4), // NegativeInfinity
                left_border: None,
                right_border: Some(-700),
                stock_count: Some(42),
            },
            proto::qot_get_rise_fall_distribution::RiseFallRange {
                r#type: Some(3), // NormalRange
                left_border: Some(-700),
                right_border: Some(-500),
                stock_count: Some(86),
            },
            proto::qot_get_rise_fall_distribution::RiseFallRange {
                r#type: Some(3),
                left_border: Some(0),
                right_border: Some(0),
                stock_count: Some(100),
            },
            proto::qot_get_rise_fall_distribution::RiseFallRange {
                r#type: Some(3),
                left_border: Some(500),
                right_border: Some(700),
                stock_count: Some(55),
            },
            proto::qot_get_rise_fall_distribution::RiseFallRange {
                r#type: Some(2), // PositiveInfinity
                left_border: Some(700),
                right_border: None,
                stock_count: Some(20),
            },
        ];
        let response = proto::qot_get_rise_fall_distribution::Response {
            ret_type: 0,
            ret_msg: None,
            err_code: None,
            s2c: Some(proto::qot_get_rise_fall_distribution::S2c {
                plate: Some(proto::qot_common::Security {
                    market: proto::qot_common::QotMarket::UsSecurity as i32,
                    code: "USAALL".into(),
                }),
                range_list: ranges,
            }),
        };
        let snapshot = map_response(response).unwrap();
        assert_eq!(snapshot.market, Market::Us);
        assert!(snapshot.plate.is_some());
        assert_eq!(snapshot.plate.as_ref().unwrap().code, "USAALL");
        // Should be sorted: NegInf, -7~-5%, 0%, 5~7%, PosInf
        assert_eq!(snapshot.ranges.len(), 5);
        assert_eq!(
            snapshot.ranges[0].range_type,
            RiseFallDistributionType::NegativeInfinity
        );
        assert_eq!(
            snapshot.ranges[4].range_type,
            RiseFallDistributionType::PositiveInfinity
        );
    }

    #[test]
    fn nonzero_ret_type_preserves_ret_msg() {
        let response = proto::qot_get_rise_fall_distribution::Response {
            ret_type: 1, // non-success
            ret_msg: Some("rate limited".into()),
            err_code: None,
            s2c: None,
        };
        let err = map_response(response).unwrap_err();
        assert!(err.to_string().contains("rate limited"));
    }

    #[test]
    fn missing_s2c_is_protocol_error() {
        let response = proto::qot_get_rise_fall_distribution::Response {
            ret_type: 0,
            ret_msg: None,
            err_code: None,
            s2c: None,
        };
        let err = map_response(response).unwrap_err();
        assert!(err.to_string().contains("missing s2c"));
    }

    #[test]
    fn empty_range_list_is_valid() {
        let response = proto::qot_get_rise_fall_distribution::Response {
            ret_type: 0,
            ret_msg: None,
            err_code: None,
            s2c: Some(proto::qot_get_rise_fall_distribution::S2c {
                plate: None,
                range_list: vec![],
            }),
        };
        let snapshot = map_response(response).unwrap();
        assert!(snapshot.ranges.is_empty());
        assert_eq!(snapshot.total_count, 0);
    }

    #[test]
    fn ranges_sort_negative_to_positive() {
        let ranges = vec![
            make_range(3, Some(0), Some(0), 1),       // 0%
            make_range(3, Some(500), Some(700), 1),   // 5~7%
            make_range(4, None, Some(-700), 1),       // <-7%
            make_range(3, Some(-700), Some(-500), 1), // -7~-5%
            make_range(2, Some(700), None, 1),        // >7%
        ];
        let mut sorted = ranges;
        sorted.sort_by(compare_ranges);
        assert_eq!(
            sorted[0].range_type,
            RiseFallDistributionType::NegativeInfinity
        );
        assert!(sorted[1].left_border.unwrap() < 0);
        assert_eq!(sorted[2].left_border, Some(0));
        assert!(sorted[3].left_border.unwrap() > 0);
        assert_eq!(
            sorted[4].range_type,
            RiseFallDistributionType::PositiveInfinity
        );
    }

    #[test]
    fn negative_infinity_is_first() {
        let neg = make_range(4, None, Some(-700), 1);
        let normal = make_range(3, Some(0), Some(0), 1);
        assert_eq!(compare_ranges(&neg, &normal), std::cmp::Ordering::Less);
    }

    #[test]
    fn positive_infinity_is_last() {
        let pos = make_range(2, Some(700), None, 1);
        let normal = make_range(3, Some(0), Some(0), 1);
        assert_eq!(compare_ranges(&pos, &normal), std::cmp::Ordering::Greater);
    }

    #[test]
    fn zero_range_formats_as_zero() {
        let r = make_range(3, Some(0), Some(0), 1);
        // This tests that the range preserves left/right border
        assert_eq!(r.left_border, Some(0));
        assert_eq!(r.right_border, Some(0));
    }

    #[test]
    fn duplicate_range_is_rejected() {
        let ranges = vec![
            make_range(3, Some(0), Some(0), 1),
            make_range(3, Some(0), Some(0), 1),
        ];
        let result = validate_ranges(&ranges);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("duplicate"));
    }

    #[test]
    fn negative_stock_count_is_rejected() {
        let range = proto::qot_get_rise_fall_distribution::RiseFallRange {
            r#type: Some(3),
            left_border: Some(0),
            right_border: Some(0),
            stock_count: Some(-1),
        };
        let result = map_range(range);
        assert!(result.is_err());
    }

    #[test]
    fn unknown_type_is_rejected() {
        let range = proto::qot_get_rise_fall_distribution::RiseFallRange {
            r#type: Some(99),
            left_border: Some(0),
            right_border: Some(0),
            stock_count: Some(1),
        };
        let result = map_range(range);
        assert!(result.is_err());
    }

    fn make_range(r#type: i32, left: Option<i32>, right: Option<i32>, count: i32) -> RiseFallRange {
        let range = proto::qot_get_rise_fall_distribution::RiseFallRange {
            r#type: Some(r#type),
            left_border: left,
            right_border: right,
            stock_count: Some(count),
        };
        map_range(range).unwrap()
    }
}
