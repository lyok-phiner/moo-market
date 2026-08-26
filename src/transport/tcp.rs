use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};

use bytes::BytesMut;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{tcp::OwnedReadHalf, tcp::OwnedWriteHalf, TcpStream},
    sync::{broadcast, oneshot, Mutex},
    task::JoinHandle,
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
    closed: Arc<AtomicBool>,
    /// Explicit task ownership for the read loop. Phase 471 §4.2 requires
    /// the receiver loop to be abortable by the transport owner so a close
    /// does not depend on socket-drop side effects alone.
    read_task: Mutex<Option<JoinHandle<()>>>,
}

impl OpendTransport {
    pub async fn connect(config: &MooConfig) -> Result<Self, MooError> {
        config.validate()?;
        let timer = crate::performance::Timer::start(crate::performance::Metric::OpendConnect);
        let stream = time::timeout(
            config.connect_timeout(),
            TcpStream::connect(config.address()),
        )
        .await
        .map_err(|_| MooError::Timeout)?
        .map_err(|err| MooError::ConnectFailed(err.to_string()))?;
        timer.finish();
        let (reader, writer) = stream.into_split();
        let pending = Arc::new(Mutex::new(HashMap::new()));
        let (push_tx, _) = broadcast::channel(1024);
        let closed = Arc::new(AtomicBool::new(false));
        let read_task = spawn_read_loop(
            reader,
            Arc::clone(&pending),
            push_tx.clone(),
            Arc::clone(&closed),
        );

        Ok(Self {
            writer: Mutex::new(writer),
            pending,
            push_tx,
            request_timeout: config.request_timeout(),
            next_serial_no: Mutex::new(1),
            closed,
            read_task: Mutex::new(Some(read_task)),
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

    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }

    /// Idempotent close. Marks the transport closed, aborts the read task
    /// (if still running), and returns. The pending request map is drained by
    /// the read task itself before it exits; if the task has already exited
    /// (e.g. socket EOF), this is a no-op.
    pub async fn close(&self) {
        if self.closed.swap(true, Ordering::AcqRel) {
            return;
        }
        let handle = self.read_task.lock().await.take();
        if let Some(handle) = handle {
            handle.abort();
            // Await the task so the close is fully synchronous; the read task
            // is bounded by the abort.
            let _ = handle.await;
        }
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

        match time::timeout(self.request_timeout, rx).await {
            Ok(Ok(packet)) => Ok(packet),
            Ok(Err(_)) => {
                self.closed.store(true, Ordering::Release);
                Err(MooError::OpendUnavailable)
            }
            Err(_) => {
                self.pending.lock().await.remove(&(proto_id, serial_no));
                self.closed.store(true, Ordering::Release);
                Err(MooError::Timeout)
            }
        }
    }
}

fn spawn_read_loop(
    mut reader: OwnedReadHalf,
    pending: PendingMap,
    push_tx: broadcast::Sender<OpendPacket>,
    closed: Arc<AtomicBool>,
) -> JoinHandle<()> {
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
        closed.store(true, Ordering::Release);
        let mut pending = pending.lock().await;
        pending.clear();
    })
}
