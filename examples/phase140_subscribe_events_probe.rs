//! SubscribeEvents probe — open the daemon event stream and wait for events.
//!
//! This example demonstrates the `SubscribeEvents` IPC protocol.
//! It does NOT access OpenD directly or create a second event stream.
//!
//! Usage:
//!   cargo run --example phase140_subscribe_events_probe
//!
//! Optional:
//!   MOO_IPC_SOCKET_PATH=/tmp/moo.sock  (default: /tmp/moo.sock)
//!   MOO_EVENTS_PROBE_TIMEOUT_SECS=10   (default: 10)

use std::time::Duration;

use moo::ipc::{
    read_framed_message, write_framed_message, IpcCodec, JsonIpcCodec, DEFAULT_MAX_FRAME_LEN,
};
use moo::IpcMessage;
use moo::IpcRequest;
use tokio::net::UnixStream;

const DEFAULT_SOCKET_PATH: &str = "/tmp/moo.sock";
const DEFAULT_TIMEOUT_SECS: u64 = 10;

fn socket_path() -> String {
    std::env::var("MOO_IPC_SOCKET_PATH").unwrap_or_else(|_| DEFAULT_SOCKET_PATH.to_string())
}

fn timeout_secs() -> u64 {
    std::env::var("MOO_EVENTS_PROBE_TIMEOUT_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(DEFAULT_TIMEOUT_SECS)
}

#[tokio::main]
async fn main() {
    let socket_path = socket_path();
    let timeout = timeout_secs();
    let codec = JsonIpcCodec;

    println!("subscribe_events_probe");
    println!("socket_path={socket_path}");
    println!("timeout_secs={timeout}");

    // Connect to IPC socket
    let stream = match UnixStream::connect(&socket_path).await {
        Ok(s) => s,
        Err(e) => {
            eprintln!("connect_error: cannot connect to daemon at {socket_path}: {e}");
            std::process::exit(1);
        }
    };
    let (mut reader, mut writer) = stream.into_split();

    // Send SubscribeEvents request
    let req = IpcMessage::Request(IpcRequest::SubscribeEvents {
        request_id: Some(1),
    });
    let bytes = match codec.encode(&req) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("encode_error: {e}");
            std::process::exit(1);
        }
    };
    if let Err(e) = write_framed_message(&mut writer, &bytes).await {
        eprintln!("write_error: {e}");
        std::process::exit(1);
    }

    // Read EventsSubscribed response
    let resp_bytes = match read_framed_message(&mut reader, DEFAULT_MAX_FRAME_LEN).await {
        Ok(b) => b,
        Err(e) => {
            eprintln!("read_subscribe_error: {e}");
            std::process::exit(1);
        }
    };
    let msg = match codec.decode(&resp_bytes) {
        Ok(m) => m,
        Err(e) => {
            eprintln!("decode_error: {e}");
            std::process::exit(1);
        }
    };
    match &msg {
        IpcMessage::Response(moo::IpcResponse::EventsSubscribed { .. }) => {
            println!("subscribe: ok");
        }
        other => {
            eprintln!("subscribe_error: unexpected response: {other:?}");
            std::process::exit(1);
        }
    }

    // Wait for events within timeout
    let deadline = tokio::time::Instant::now() + Duration::from_secs(timeout);
    let mut event_count: u64 = 0;

    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            break;
        }

        let read_result = tokio::time::timeout(
            remaining,
            read_framed_message(&mut reader, DEFAULT_MAX_FRAME_LEN),
        )
        .await;
        match read_result {
            Ok(Ok(bytes)) => match codec.decode(&bytes) {
                Ok(IpcMessage::Event(event)) => {
                    event_count += 1;
                    let event_type = format!("{event:?}").chars().take(120).collect::<String>();
                    println!("event: {event_type}");
                }
                Ok(IpcMessage::Response(_)) => {
                    println!("event: (unexpected Response message)");
                }
                Ok(IpcMessage::Request(_)) => {
                    println!("event: (unexpected Request message)");
                }
                Err(e) => {
                    eprintln!("event_decode_error: {e}");
                }
            },
            Ok(Err(e)) => {
                eprintln!("read_error: {e}");
                break;
            }
            Err(_elapsed) => {
                // Timeout reached — no more events within deadline
                break;
            }
        }
    }

    println!("event_count: {event_count}");
    if event_count > 0 {
        println!("probe_result: PASS");
    } else {
        println!("probe_result: PASS_NO_EVENTS");
    }
}
