//! P192 runtime probe: send an explicit RefreshStaticMetadata IPC twice to a
//! running daemon and print the responses (first should succeed / bump
//! revision; the immediate second should be RateLimited with zero OpenD).

use moo::client::send_recv;
use moo::{IpcRequest, IpcResponse, JsonIpcCodec};

#[tokio::main]
async fn main() {
    let socket = std::env::var("MOO_IPC_SOCKET_PATH").unwrap_or_else(|_| "/tmp/moo.sock".into());
    let codec = JsonIpcCodec;
    for (i, label) in ["first", "second"].iter().enumerate() {
        let resp = send_recv(
            &socket,
            &codec,
            IpcRequest::RefreshStaticMetadata {
                request_id: Some(1000 + i as u64),
            },
        )
        .await;
        match resp {
            Ok(IpcResponse::RefreshStaticMetadataResult {
                revision,
                status,
                retry_after_ms,
                refresh_required_cleared,
                error,
                ..
            }) => {
                println!(
                    "PROBE_REFRESH {label} status={status:?} revision={revision} retry_after_ms={retry_after_ms:?} refresh_required_cleared={refresh_required_cleared} error={error:?}"
                );
            }
            Ok(other) => println!("PROBE_REFRESH {label} unexpected={other:?}"),
            Err(e) => println!("PROBE_REFRESH {label} error={e}"),
        }
    }
}
