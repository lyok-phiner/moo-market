use crate::{ipc::IpcMessage, MooError};

pub trait IpcCodec: Send + Sync {
    fn encode(&self, message: &IpcMessage) -> Result<Vec<u8>, MooError>;
    fn decode(&self, bytes: &[u8]) -> Result<IpcMessage, MooError>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct JsonIpcCodec;

impl IpcCodec for JsonIpcCodec {
    fn encode(&self, message: &IpcMessage) -> Result<Vec<u8>, MooError> {
        serde_json::to_vec(message).map_err(|err| MooError::FrameEncode(err.to_string()))
    }

    fn decode(&self, bytes: &[u8]) -> Result<IpcMessage, MooError> {
        serde_json::from_slice(bytes).map_err(|err| MooError::FrameDecode(err.to_string()))
    }
}
