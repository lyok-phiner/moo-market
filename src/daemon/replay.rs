//! Deterministic protocol-3009 Timeline replay support.
//!
//! Replay is an input adapter only: packets are decoded and then passed to the
//! same `FanoutState::route_timeline` boundary used by live OpenD traffic.

use std::{path::Path, time::Duration};

use serde::Deserialize;

use crate::{transport::codec::OpendPacket, MooError};

const MAX_REPLAY_BODY_BYTES: usize = 64 * 1024 * 1024;

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct ReplayPacket {
    pub proto_id: u32,
    #[serde(default)]
    pub serial_no: u32,
    pub body_hex: String,
    #[serde(default)]
    pub delay_ms: u64,
}

impl ReplayPacket {
    pub fn into_packet(self) -> Result<(OpendPacket, Duration), MooError> {
        if self.proto_id != crate::opend::QOT_UPDATE_RT_PROTO_ID {
            return Err(MooError::InvalidConfig(format!(
                "replay packet proto_id must be {}, got {}",
                crate::opend::QOT_UPDATE_RT_PROTO_ID,
                self.proto_id
            )));
        }
        let body = decode_hex(&self.body_hex)?;
        if body.len() > MAX_REPLAY_BODY_BYTES {
            return Err(MooError::FrameDecode("replay packet body too large".into()));
        }
        Ok((
            OpendPacket::protobuf(self.proto_id, self.serial_no, body),
            Duration::from_millis(self.delay_ms),
        ))
    }
}

pub fn load_jsonl(path: impl AsRef<Path>) -> Result<Vec<ReplayPacket>, MooError> {
    let content = std::fs::read_to_string(path.as_ref())
        .map_err(|err| MooError::PersistenceError(format!("read replay file: {err}")))?;
    content
        .lines()
        .enumerate()
        .filter(|(_, line)| {
            let trimmed = line.trim();
            !trimmed.is_empty() && !trimmed.starts_with('#')
        })
        .map(|(line_number, line)| {
            serde_json::from_str(line).map_err(|err| {
                MooError::FrameDecode(format!("replay JSON line {}: {err}", line_number + 1))
            })
        })
        .collect()
}

pub async fn replay_jsonl(
    service: &crate::daemon::DaemonService,
    path: impl AsRef<Path>,
) -> Result<usize, MooError> {
    let packets = load_jsonl(path)?;
    let mut count = 0;
    for packet in packets {
        let (packet, delay) = packet.into_packet()?;
        if !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
        service.replay_timeline_packet(packet).await?;
        count += 1;
    }
    Ok(count)
}

fn decode_hex(input: &str) -> Result<Vec<u8>, MooError> {
    let input = input.trim();
    if !input.len().is_multiple_of(2) {
        return Err(MooError::FrameDecode(
            "replay body_hex has odd length".into(),
        ));
    }
    (0..input.len())
        .step_by(2)
        .map(|i| {
            u8::from_str_radix(&input[i..i + 2], 16).map_err(|_| {
                MooError::FrameDecode(format!(
                    "replay body_hex contains invalid hex at offset {i}"
                ))
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packet_decodes_hex_and_preserves_delay() {
        let packet = ReplayPacket {
            proto_id: crate::opend::QOT_UPDATE_RT_PROTO_ID,
            serial_no: 7,
            body_hex: "0a02abcd".into(),
            delay_ms: 25,
        };
        let (packet, delay) = packet.into_packet().unwrap();
        assert_eq!(packet.proto_id, 3009);
        assert_eq!(packet.serial_no, 7);
        assert_eq!(packet.body.as_ref(), &[0x0a, 0x02, 0xab, 0xcd]);
        assert_eq!(delay, Duration::from_millis(25));
    }

    #[test]
    fn packet_rejects_non_timeline_protocol() {
        let packet = ReplayPacket {
            proto_id: 3006,
            serial_no: 0,
            body_hex: String::new(),
            delay_ms: 0,
        };
        assert!(packet.into_packet().is_err());
    }

    #[test]
    fn packet_rejects_malformed_hex() {
        let packet = ReplayPacket {
            proto_id: 3009,
            serial_no: 0,
            body_hex: "abc".into(),
            delay_ms: 0,
        };
        assert!(packet.into_packet().is_err());
    }
}
