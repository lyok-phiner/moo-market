use tokio::sync::broadcast;

use crate::{
    config::MooConfig,
    opend::{self, InitConnectInfo},
    transport::{codec::OpendPacket, OpendTransport},
    MooError,
};

pub struct RawOpendResponse {
    pub proto_id: u32,
    pub serial_no: u32,
    pub body: bytes::Bytes,
}

use super::{
    BasicQuote, GetBasicQuoteResult, MarketState, Security, SubType, WatchlistGroup,
    WatchlistGroupTypeFilter, WatchlistItem, WatchlistModifyOp,
};

pub struct MooClient {
    transport: OpendTransport,
}

impl MooClient {
    pub async fn connect(config: MooConfig) -> Result<Self, MooError> {
        let transport = OpendTransport::connect(&config).await?;
        Ok(Self { transport })
    }

    pub async fn init_connect(&self) -> Result<InitConnectInfo, MooError> {
        opend::init_connect(&self.transport).await
    }

    pub async fn get_market_state(
        &self,
        securities: Vec<Security>,
    ) -> Result<Vec<MarketState>, MooError> {
        opend::get_market_state(&self.transport, securities).await
    }

    pub async fn get_basic_quote(
        &self,
        securities: Vec<Security>,
    ) -> Result<Vec<GetBasicQuoteResult>, MooError> {
        opend::get_basic_quote(&self.transport, securities).await
    }

    pub async fn get_user_security_groups(&self) -> Result<Vec<WatchlistGroup>, MooError> {
        opend::get_user_security_groups(&self.transport).await
    }

    pub async fn get_user_security_groups_by_type(
        &self,
        group_type: WatchlistGroupTypeFilter,
    ) -> Result<Vec<WatchlistGroup>, MooError> {
        opend::get_user_security_groups_by_type(&self.transport, group_type.to_group_type_i32())
            .await
    }

    pub async fn raw_request(
        &self,
        proto_id: u32,
        body: Vec<u8>,
    ) -> Result<RawOpendResponse, MooError> {
        let packet = self.transport.request(proto_id, body).await?;
        Ok(RawOpendResponse {
            proto_id: packet.proto_id,
            serial_no: packet.serial_no,
            body: packet.body,
        })
    }

    pub async fn get_user_securities(
        &self,
        group_name: &str,
    ) -> Result<Vec<WatchlistItem>, MooError> {
        opend::get_user_securities(&self.transport, group_name).await
    }

    pub async fn modify_user_security(
        &self,
        group_name: &str,
        op: WatchlistModifyOp,
        securities: Vec<Security>,
    ) -> Result<(), MooError> {
        opend::modify_user_security(&self.transport, group_name, op, securities).await
    }

    pub async fn subscribe(
        &self,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    ) -> Result<(), MooError> {
        opend::subscribe(&self.transport, securities, sub_types).await
    }

    pub async fn unsubscribe(
        &self,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    ) -> Result<(), MooError> {
        opend::unsubscribe(&self.transport, securities, sub_types).await
    }

    pub fn subscribe_push_stream(&self) -> BasicQuoteStream {
        BasicQuoteStream {
            inner: self.transport.subscribe_packets(),
        }
    }
}

pub struct BasicQuoteStream {
    inner: broadcast::Receiver<OpendPacket>,
}

impl BasicQuoteStream {
    pub async fn recv(&mut self) -> Result<BasicQuote, MooError> {
        loop {
            let packet = self
                .inner
                .recv()
                .await
                .map_err(|err| MooError::OpendNotReady(err.to_string()))?;
            if packet.proto_id != opend::QOT_UPDATE_BASIC_QOT_PROTO_ID {
                continue;
            }
            let mut quotes = opend::subscribe::decode_basic_quote_push(&packet)?.into_iter();
            if let Some(quote) = quotes.next() {
                return Ok(quote);
            }
        }
    }

    pub async fn recv_batch(&mut self) -> Result<Vec<BasicQuote>, MooError> {
        loop {
            let packet = self
                .inner
                .recv()
                .await
                .map_err(|err| MooError::OpendNotReady(err.to_string()))?;
            if packet.proto_id != opend::QOT_UPDATE_BASIC_QOT_PROTO_ID {
                continue;
            }
            return opend::subscribe::decode_basic_quote_push(&packet);
        }
    }
}
