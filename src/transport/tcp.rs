use std::{collections::HashMap, sync::Arc};

use bytes::BytesMut;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{tcp::OwnedReadHalf, tcp::OwnedWriteHalf, TcpStream},
    sync::{broadcast, oneshot, Mutex},
    time,
};

use crate::{
    config::MooConfig,
    transport::codec::{decode_packet, encode_packet, OpendPacket},
    MooError,
};

type PendingKey = (u32, u32);
type PendingMap = Arc<Mutex<HashMap<PendingKey, oneshot::Sender<OpendPacket>>>>;

pub struct OpendTransport {
    writer: Mutex<OwnedWriteHalf>,
    pending: PendingMap,
    push_tx: broadcast::Sender<OpendPacket>,
    request_timeout: std::time::Duration,
    next_serial_no: Mutex<u32>,
}

impl OpendTransport {
    pub async fn connect(config: &MooConfig) -> Result<Self, MooError> {
        config.validate()?;
        let stream = time::timeout(
            config.connect_timeout(),
            TcpStream::connect(config.address()),
        )
        .await
        .map_err(|_| MooError::Timeout)?
        .map_err(|err| MooError::ConnectFailed(err.to_string()))?;
        let (reader, writer) = stream.into_split();
        let pending = Arc::new(Mutex::new(HashMap::new()));
        let (push_tx, _) = broadcast::channel(1024);
        spawn_read_loop(reader, Arc::clone(&pending), push_tx.clone());

        Ok(Self {
            writer: Mutex::new(writer),
            pending,
            push_tx,
            request_timeout: config.request_timeout(),
            next_serial_no: Mutex::new(1),
        })
    }

    pub async fn next_serial_no(&self) -> u32 {
        let mut next = self.next_serial_no.lock().await;
        let serial_no = *next;
        *next = next.wrapping_add(1).max(1);
        serial_no
    }

    pub fn subscribe_packets(&self) -> broadcast::Receiver<OpendPacket> {
        self.push_tx.subscribe()
    }

    pub async fn request(
        &self,
        proto_id: u32,
        body: impl Into<bytes::Bytes>,
    ) -> Result<OpendPacket, MooError> {
        let serial_no = self.next_serial_no().await;
        let packet = OpendPacket::protobuf(proto_id, serial_no, body);
        let bytes = encode_packet(&packet)?;
        let (tx, rx) = oneshot::channel();
        self.pending.lock().await.insert((proto_id, serial_no), tx);

        let write_result = {
            let mut writer = self.writer.lock().await;
            time::timeout(self.request_timeout, writer.write_all(&bytes)).await
        };

        if let Err(err) = write_result
            .map_err(|_| MooError::Timeout)
            .and_then(|result| result.map_err(|err| MooError::ConnectFailed(err.to_string())))
        {
            self.pending.lock().await.remove(&(proto_id, serial_no));
            return Err(err);
        }

        time::timeout(self.request_timeout, rx)
            .await
            .map_err(|_| MooError::Timeout)?
            .map_err(|_| MooError::OpendUnavailable)
    }
}

fn spawn_read_loop(
    mut reader: OwnedReadHalf,
    pending: PendingMap,
    push_tx: broadcast::Sender<OpendPacket>,
) {
    tokio::spawn(async move {
        let mut read_buf = BytesMut::with_capacity(16 * 1024);
        loop {
            match decode_packet(&mut read_buf) {
                Ok(Some(packet)) => {
                    let key = (packet.proto_id, packet.serial_no);
                    if let Some(tx) = pending.lock().await.remove(&key) {
                        let _ = tx.send(packet);
                    } else {
                        let _ = push_tx.send(packet);
                    }
                    continue;
                }
                Ok(None) => {}
                Err(err) => {
                    tracing::warn!(error = %err, "failed to decode OpenD packet");
                    break;
                }
            }

            match reader.read_buf(&mut read_buf).await {
                Ok(0) => break,
                Ok(_) => {}
                Err(err) => {
                    tracing::warn!(error = %err, "failed to read OpenD packet");
                    break;
                }
            }
        }
    });
}
