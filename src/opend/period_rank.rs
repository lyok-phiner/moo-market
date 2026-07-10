use prost::Message;

use crate::{
    api::{PeriodRankEntry, PeriodRankResult},
    opend::OpendRateLimitKey,
    proto, MooError,
};

use super::{market_state::from_proto_security, OpendRequester};

pub const QOT_GET_PERIOD_CHANGE_RANK_PROTO_ID: u32 = 3416;
pub const US_FIVE_MINUTE_GAINERS_COUNT: i32 = 50;

pub async fn get_us_five_minute_gainers(
    requester: &OpendRequester,
) -> Result<PeriodRankResult, MooError> {
    let request = build_us_five_minute_gainers_request();
    let packet = requester
        .request(
            OpendRateLimitKey::QuoteGetPeriodChangeRank,
            QOT_GET_PERIOD_CHANGE_RANK_PROTO_ID,
            request.encode_to_vec(),
        )
        .await?;
    let response = proto::qot_get_period_change_rank::Response::decode(packet.body)
        .map_err(|err| MooError::ProtobufDecode(err.to_string()))?;
    map_response(response)
}

pub fn build_us_five_minute_gainers_request() -> proto::qot_get_period_change_rank::Request {
    use proto::qot_get_period_change_rank::{PeriodType, SortDir};
    proto::qot_get_period_change_rank::Request {
        c2s: proto::qot_get_period_change_rank::C2s {
            market: proto::qot_common::QotMarket::UsSecurity as i32,
            period_type: Some(PeriodType::PeriodType5min as i32),
            sort_dir: Some(SortDir::Descending as i32),
            offset: Some(0),
            count: Some(US_FIVE_MINUTE_GAINERS_COUNT),
            filter_list: Vec::new(),
        },
    }
}

pub fn map_response(
    response: proto::qot_get_period_change_rank::Response,
) -> Result<PeriodRankResult, MooError> {
    if response.ret_type != proto::common::RetType::Succeed as i32 {
        return Err(MooError::UnexpectedResponse(
            response.ret_msg.unwrap_or_else(|| {
                format!("Qot_GetPeriodChangeRank retType={}", response.ret_type)
            }),
        ));
    }
    let s2c = response.s2c.ok_or_else(|| {
        MooError::UnexpectedResponse("Qot_GetPeriodChangeRank missing s2c".into())
    })?;
    let entries = s2c
        .data_list
        .into_iter()
        .take(US_FIVE_MINUTE_GAINERS_COUNT as usize)
        .enumerate()
        .map(|(index, item)| PeriodRankEntry {
            rank: (index + 1) as u32,
            security: from_proto_security(item.security),
            name: item.name.unwrap_or_default(),
            current_price: item.cur_price.unwrap_or_default(),
            change_ratio: item
                .change_rate5_min
                .or(item.change_ratio)
                .unwrap_or_default(),
        })
        .collect();
    Ok(PeriodRankResult {
        all_count: s2c.all_count.unwrap_or_default().max(0) as u32,
        entries,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn period_change_rank_builds_fixed_us_5m_top50_request() {
        let req = build_us_five_minute_gainers_request();
        assert_eq!(
            req.c2s.market,
            proto::qot_common::QotMarket::UsSecurity as i32
        );
        assert_eq!(
            req.c2s.period_type,
            Some(proto::qot_get_period_change_rank::PeriodType::PeriodType5min as i32)
        );
        assert_eq!(
            req.c2s.sort_dir,
            Some(proto::qot_get_period_change_rank::SortDir::Descending as i32)
        );
        assert_eq!(req.c2s.count, Some(50));
        assert_eq!(req.c2s.offset, Some(0));
        assert!(req.c2s.filter_list.is_empty());
    }
}
