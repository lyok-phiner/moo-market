use prost::Message;

use crate::{opend::OpendRateLimitKey, proto, MooError};

use super::OpendRequester;

pub const INIT_CONNECT_PROTO_ID: u32 = 1001;
const CLIENT_VERSION: i32 = 100;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InitConnectInfo {
    pub server_version: Option<String>,
    pub login_user_id: Option<i64>,
    pub conn_id: Option<u64>,
    pub raw_proto_version: Option<i32>,
}

pub async fn init_connect(requester: &OpendRequester) -> Result<InitConnectInfo, MooError> {
    let request = proto::init_connect::Request {
        c2s: proto::init_connect::C2s {
            client_ver: CLIENT_VERSION,
            client_id: format!("moo-rust-{}", std::process::id()),
            recv_notify: Some(false),
            packet_enc_algo: Some(proto::common::PacketEncAlgo::None as i32),
            push_proto_fmt: Some(proto::common::ProtoFmt::Protobuf as i32),
            programming_language: Some("Rust".to_string()),
            ai_type: Some(0),
        },
    };

    let body = request.encode_to_vec();
    let packet = requester
        .request(OpendRateLimitKey::InitConnect, INIT_CONNECT_PROTO_ID, body)
        .await?;
    let response = proto::init_connect::Response::decode(packet.body)
        .map_err(|err| MooError::ProtobufDecode(err.to_string()))?;

    if response.ret_type != proto::common::RetType::Succeed as i32 {
        return Err(MooError::InitConnectFailed(
            response
                .ret_msg
                .unwrap_or_else(|| format!("retType={}", response.ret_type)),
        ));
    }

    let s2c = response
        .s2c
        .ok_or_else(|| MooError::UnexpectedResponse("InitConnect missing s2c".into()))?;
    Ok(InitConnectInfo {
        server_version: Some(format_version(s2c.server_ver)),
        login_user_id: Some(s2c.login_user_id as i64),
        conn_id: Some(s2c.conn_id),
        raw_proto_version: Some(s2c.server_ver),
    })
}

fn format_version(version: i32) -> String {
    format!("{}.{}", version / 100, version % 100)
}
