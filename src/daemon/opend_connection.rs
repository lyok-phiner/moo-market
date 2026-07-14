use std::{sync::Arc, time::SystemTime};

use tokio::sync::{broadcast, RwLock};

use crate::{BasicQuoteStream, MooClient, MooError};

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum OpenDConnectionState {
    #[default]
    Disconnected,
    Connecting {
        attempt: u32,
    },
    Backoff {
        attempt: u32,
        retry_at: SystemTime,
        last_error: String,
    },
    Ready {
        server_version: Option<String>,
        protocol_version: Option<i32>,
        connected_at: SystemTime,
    },
    ShuttingDown,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct OpenDConnectionStatus {
    pub state: OpenDConnectionState,
    pub generation: u64,
}

type CurrentConnection = Option<(u64, Arc<MooClient>)>;

#[derive(Clone)]
pub struct SupervisedOpendClient {
    current: Arc<RwLock<CurrentConnection>>,
    push_tx: broadcast::Sender<crate::transport::codec::OpendPacket>,
}

impl Default for SupervisedOpendClient {
    fn default() -> Self {
        Self::new()
    }
}

impl SupervisedOpendClient {
    pub fn new() -> Self {
        let (push_tx, _) = broadcast::channel(1024);
        Self {
            current: Arc::new(RwLock::new(None)),
            push_tx,
        }
    }

    pub async fn current(&self) -> Result<Arc<MooClient>, MooError> {
        self.current
            .read()
            .await
            .as_ref()
            .map(|(_, client)| Arc::clone(client))
            .ok_or(MooError::OpendUnavailable)
    }

    pub async fn generation(&self) -> Option<u64> {
        self.current
            .read()
            .await
            .as_ref()
            .map(|(generation, _)| *generation)
    }

    pub async fn current_generation(&self) -> Option<(u64, Arc<MooClient>)> {
        self.current
            .read()
            .await
            .as_ref()
            .map(|(generation, client)| (*generation, Arc::clone(client)))
    }

    pub async fn install(&self, generation: u64, client: Arc<MooClient>) {
        *self.current.write().await = Some((generation, Arc::clone(&client)));
        let mut packets = client.subscribe_push_stream().subscribe_packets();
        let push_tx = self.push_tx.clone();
        tokio::spawn(async move {
            while let Ok(packet) = packets.recv().await {
                let _ = push_tx.send(packet);
            }
        });
    }

    pub async fn clear_if_generation(&self, generation: u64) -> bool {
        let mut current = self.current.write().await;
        if current.as_ref().map(|(value, _)| *value) == Some(generation) {
            *current = None;
            true
        } else {
            false
        }
    }

    pub fn subscribe_push_stream(&self) -> BasicQuoteStream {
        BasicQuoteStream::from_packet_receiver(self.push_tx.subscribe())
    }
}

pub fn retry_delay(
    initial: std::time::Duration,
    maximum: std::time::Duration,
    attempt: u32,
) -> std::time::Duration {
    let shift = attempt.saturating_sub(1).min(31);
    initial.saturating_mul(1_u32 << shift).min(maximum)
}

pub fn bounded_error(error: &MooError) -> String {
    let value = error.to_string();
    const LIMIT: usize = 240;
    if value.len() <= LIMIT {
        value
    } else {
        format!("{}…", &value[..LIMIT])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exponential_retry_is_bounded() {
        let initial = std::time::Duration::from_secs(1);
        let maximum = std::time::Duration::from_secs(30);
        assert_eq!(retry_delay(initial, maximum, 1).as_secs(), 1);
        assert_eq!(retry_delay(initial, maximum, 2).as_secs(), 2);
        assert_eq!(retry_delay(initial, maximum, 5).as_secs(), 16);
        assert_eq!(retry_delay(initial, maximum, 20).as_secs(), 30);
    }

    #[test]
    fn exposed_errors_are_bounded() {
        let error = MooError::ConnectFailed("x".repeat(500));
        assert!(bounded_error(&error).len() <= 243);
    }
}
