use tokio::sync::mpsc;

use crate::{ipc::IpcMessage, MooError};

pub(super) async fn send_response(
    outbound: &mpsc::Sender<IpcMessage>,
    message: IpcMessage,
) -> Result<(), MooError> {
    outbound
        .send(message)
        .await
        .map_err(|_| MooError::Internal("outbound channel closed".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::IpcResponse;

    #[tokio::test]
    async fn closed_outbound_channel_keeps_stable_internal_error() {
        let (tx, rx) = mpsc::channel(1);
        drop(rx);
        let error = send_response(
            &tx,
            IpcMessage::Response(IpcResponse::EventsSubscribed {
                request_id: Some(1),
            }),
        )
        .await
        .unwrap_err();
        assert_eq!(error.to_string(), "internal error: outbound channel closed");
    }
}
