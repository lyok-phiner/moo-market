use bytes::BytesMut;
use moo::transport::{
    codec::{decode_packet, encode_packet, OpendPacket},
    frame::{decode_frame, encode_frame},
    Frame,
};

#[test]
fn legacy_frame_round_trip_boundary() {
    let frame = Frame::new(1001, 7, vec![1, 2, 3]);
    let mut bytes = encode_frame(&frame).unwrap();
    let decoded = decode_frame(&mut bytes).unwrap().unwrap();
    assert_eq!(decoded.proto_id, 1001);
    assert_eq!(decoded.body.as_ref(), &[1, 2, 3]);
}

#[test]
fn opend_packet_round_trip() {
    let packet = OpendPacket::protobuf(1001, 42, vec![4, 5, 6]);
    let mut bytes = encode_packet(&packet).unwrap();
    let decoded = decode_packet(&mut bytes).unwrap().unwrap();
    assert_eq!(decoded.proto_id, 1001);
    assert_eq!(decoded.serial_no, 42);
    assert_eq!(decoded.proto_fmt, 0);
    assert_eq!(decoded.body.as_ref(), &[4, 5, 6]);
}

#[test]
fn opend_packet_waits_for_complete_body() {
    let packet = OpendPacket::protobuf(3223, 1, vec![9, 9, 9]);
    let bytes = encode_packet(&packet).unwrap();
    let mut partial = BytesMut::from(&bytes[..bytes.len() - 1]);
    assert!(decode_packet(&mut partial).unwrap().is_none());
}
