use prost::Message;

use crate::{
    api::{Market, MarketState, MarketStateKind, MarketStateSource, Security},
    opend::OpendRateLimitKey,
    proto, MooError, SecurityType,
};

use super::OpendRequester;

pub const GET_MARKET_STATE_PROTO_ID: u32 = 3223;

pub async fn get_market_state(
    requester: &OpendRequester,
    securities: Vec<Security>,
) -> Result<Vec<MarketState>, MooError> {
    let request = proto::qot_get_market_state::Request {
        c2s: proto::qot_get_market_state::C2s {
            security_list: securities.iter().map(to_proto_security).collect(),
            header: None,
        },
    };
    let packet = requester
        .request(
            OpendRateLimitKey::QuoteGetMarketState,
            GET_MARKET_STATE_PROTO_ID,
            request.encode_to_vec(),
        )
        .await?;
    let response = proto::qot_get_market_state::Response::decode(packet.body)
        .map_err(|err| MooError::ProtobufDecode(err.to_string()))?;
    if response.ret_type != proto::common::RetType::Succeed as i32 {
        return Err(MooError::UnexpectedResponse(
            response
                .ret_msg
                .unwrap_or_else(|| format!("retType={}", response.ret_type)),
        ));
    }
    let s2c = response
        .s2c
        .ok_or_else(|| MooError::UnexpectedResponse("Qot_GetMarketState missing s2c".into()))?;

    Ok(s2c
        .market_info_list
        .into_iter()
        .map(|info| MarketState {
            security: from_proto_security(info.security),
            state: map_market_state(info.market_state),
            source: MarketStateSource::OpenD,
            raw_state: Some(info.market_state),
        })
        .collect())
}

pub fn to_proto_security(security: &Security) -> proto::qot_common::Security {
    proto::qot_common::Security {
        market: market_to_i32(&security.market),
        code: security.code.clone(),
    }
}

pub fn from_proto_security(security: proto::qot_common::Security) -> Security {
    Security {
        market: market_from_i32(security.market),
        code: security.code,
        security_type: SecurityType::Unknown,
    }
}

pub fn security_type_to_i32(sec_type: &SecurityType) -> i32 {
    use proto::qot_common::SecurityType as Proto;
    match sec_type {
        SecurityType::Unknown => Proto::Unknown as i32,
        SecurityType::Bond => Proto::Bond as i32,
        SecurityType::Bwrt => Proto::Bwrt as i32,
        SecurityType::Eqty => Proto::Eqty as i32,
        SecurityType::Trust => Proto::Trust as i32,
        SecurityType::Warrant => Proto::Warrant as i32,
        SecurityType::Index => Proto::Index as i32,
        SecurityType::Plate => Proto::Plate as i32,
        SecurityType::Drvt => Proto::Drvt as i32,
        SecurityType::PlateSet => Proto::PlateSet as i32,
        SecurityType::Future => Proto::Future as i32,
        SecurityType::Forex => Proto::Forex as i32,
        SecurityType::Crypto => Proto::Crypto as i32,
    }
}

pub fn security_type_from_i32(raw: i32) -> SecurityType {
    use proto::qot_common::SecurityType as Proto;
    match raw {
        x if x == Proto::Unknown as i32 => SecurityType::Unknown,
        x if x == Proto::Bond as i32 => SecurityType::Bond,
        x if x == Proto::Bwrt as i32 => SecurityType::Bwrt,
        x if x == Proto::Eqty as i32 => SecurityType::Eqty,
        x if x == Proto::Trust as i32 => SecurityType::Trust,
        x if x == Proto::Warrant as i32 => SecurityType::Warrant,
        x if x == Proto::Index as i32 => SecurityType::Index,
        x if x == Proto::Plate as i32 => SecurityType::Plate,
        x if x == Proto::Drvt as i32 => SecurityType::Drvt,
        x if x == Proto::PlateSet as i32 => SecurityType::PlateSet,
        x if x == Proto::Future as i32 => SecurityType::Future,
        x if x == Proto::Forex as i32 => SecurityType::Forex,
        x if x == Proto::Crypto as i32 => SecurityType::Crypto,
        _ => SecurityType::Unknown,
    }
}

pub fn market_to_i32(market: &Market) -> i32 {
    match market {
        Market::Us => proto::qot_common::QotMarket::UsSecurity as i32,
        Market::Hk => proto::qot_common::QotMarket::HkSecurity as i32,
        Market::Cn => proto::qot_common::QotMarket::CnshSecurity as i32,
        Market::Unknown(raw) => raw
            .parse()
            .unwrap_or(proto::qot_common::QotMarket::Unknown as i32),
    }
}

pub fn market_from_i32(market: i32) -> Market {
    match market {
        x if x == proto::qot_common::QotMarket::UsSecurity as i32 => Market::Us,
        x if x == proto::qot_common::QotMarket::HkSecurity as i32 => Market::Hk,
        x if x == proto::qot_common::QotMarket::CnshSecurity as i32
            || x == proto::qot_common::QotMarket::CnszSecurity as i32 =>
        {
            Market::Cn
        }
        other => Market::Unknown(other.to_string()),
    }
}

pub fn map_market_state(raw: i32) -> MarketStateKind {
    use proto::qot_common::QotMarketState;
    match raw {
        x if x == QotMarketState::PreMarketBegin as i32
            || x == QotMarketState::PreMarketEnd as i32 =>
        {
            MarketStateKind::PreMarket
        }
        x if x == QotMarketState::Morning as i32
            || x == QotMarketState::Afternoon as i32
            || x == QotMarketState::Night as i32
            || x == QotMarketState::FutureOpen as i32 =>
        {
            MarketStateKind::Regular
        }
        x if x == QotMarketState::AfterHoursBegin as i32
            || x == QotMarketState::AfterHoursEnd as i32
            || x == QotMarketState::StibAfterHoursBegin as i32
            || x == QotMarketState::StibAfterHoursEnd as i32 =>
        {
            MarketStateKind::AfterHours
        }
        x if x == QotMarketState::Closed as i32
            || x == QotMarketState::None as i32
            || x == QotMarketState::AfternoonEnd as i32
            || x == QotMarketState::FutureClose as i32 =>
        {
            MarketStateKind::Closed
        }
        x if x == QotMarketState::Auction as i32
            || x == QotMarketState::HkCas as i32
            || x == QotMarketState::CloseAuction as i32 =>
        {
            MarketStateKind::Auction
        }
        other => MarketStateKind::Unknown(other),
    }
}
