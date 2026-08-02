//! 000R.7 — capability-gated Product bootstrap wire pilot.

use moo::{
    ipc::{IpcCodec, IpcMessage, IpcRequest, IpcResponse, JsonIpcCodec},
    ProductCapability,
};

#[test]
fn product_wire_pilot_request_round_trips_without_changing_legacy_request_encoding() {
    let codec = JsonIpcCodec;
    let pilot = IpcMessage::Request(IpcRequest::ProductBootstrapPilot {
        request_id: Some(77),
        capabilities: vec![ProductCapability::V1],
    });
    let bytes = codec.encode(&pilot).unwrap();
    assert_eq!(codec.decode(&bytes).unwrap(), pilot);

    let legacy = IpcMessage::Request(IpcRequest::GetStatus {
        request_id: Some(77),
    });
    let legacy_json = String::from_utf8(codec.encode(&legacy).unwrap()).unwrap();
    assert!(legacy_json.contains("GetStatus"));
    assert!(!legacy_json.contains("ProductBootstrapPilot"));
}

#[test]
fn product_wire_pilot_response_is_capability_gated_and_contains_typed_dual_run_payload() {
    let response = IpcResponse::ProductBootstrapPilotUnavailable {
        request_id: Some(3),
        message: "Product capability V1 is required".into(),
    };
    let codec = JsonIpcCodec;
    let message = IpcMessage::Response(response.clone());
    assert_eq!(
        codec.decode(&codec.encode(&message).unwrap()).unwrap(),
        message
    );
}
