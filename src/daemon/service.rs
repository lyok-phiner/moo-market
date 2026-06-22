use std::{
    collections::{HashMap, HashSet},
    future::Future,
    path::PathBuf,
    pin::Pin,
    sync::Arc,
    time::Duration,
};

use tokio::{
    sync::{mpsc, Mutex},
    task::JoinHandle,
    time::Instant,
};

use crate::{
    api::{
        BasicQuote, BasicQuoteStream, GetBasicQuoteResult, GetSnapshotResult, MooClient, Security,
        SubType,
    },
    daemon::{
        fanout::{run_push_router, FanoutState},
        persistence,
        snapshot_cache::SnapshotCache,
        snapshot_query::{fetch_misses, split_cache_hits},
        stats::DaemonStats,
        subscription_table::{
            PersistedSubscription, SubscriberId, SubscriptionKey, SubscriptionTable,
        },
    },
    MooError,
};

#[derive(Debug, Clone)]
pub enum DaemonEvent {
    BasicQuote(BasicQuote),
}

pub struct SubscriptionLease {
    pub subscriber_id: SubscriberId,
    pub receiver: mpsc::Receiver<DaemonEvent>,
    pub initial_snapshot: Option<BasicQuote>,
}

pub trait DaemonQuoteClient: Send + Sync {
    fn subscribe_push_stream(&self) -> BasicQuoteStream;

    fn subscribe<'a>(
        &'a self,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>>;

    fn unsubscribe<'a>(
        &'a self,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>>;

    fn get_basic_quote<'a>(
        &'a self,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetBasicQuoteResult>, MooError>> + Send + 'a>>;
}

impl DaemonQuoteClient for MooClient {
    fn subscribe_push_stream(&self) -> BasicQuoteStream {
        MooClient::subscribe_push_stream(self)
    }

    fn subscribe<'a>(
        &'a self,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        Box::pin(MooClient::subscribe(self, securities, sub_types))
    }

    fn unsubscribe<'a>(
        &'a self,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
        Box::pin(MooClient::unsubscribe(self, securities, sub_types))
    }

    fn get_basic_quote<'a>(
        &'a self,
        securities: Vec<Security>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<GetBasicQuoteResult>, MooError>> + Send + 'a>> {
        Box::pin(MooClient::get_basic_quote(self, securities))
    }
}

pub struct DaemonService {
    client: Arc<dyn DaemonQuoteClient>,
    inner: Arc<Mutex<Inner>>,
    min_subscription_duration: Duration,
    persistence_path: PathBuf,
}

#[derive(Default)]
struct Inner {
    table: SubscriptionTable,
    snapshots: SnapshotCache,
    subscriber_senders: HashMap<SubscriberId, mpsc::Sender<DaemonEvent>>,
    restored_subscriptions: HashSet<SubscriptionKey>,
    subscribed_at: HashMap<SubscriptionKey, Instant>,
    pending_unsubscribes: HashMap<SubscriptionKey, JoinHandle<()>>,
    push_router_started: bool,
    next_subscriber_id: u64,
    stats: DaemonStats,
}

impl DaemonService {
    pub fn new(client: Arc<MooClient>, persistence_path: impl Into<PathBuf>) -> Self {
        Self::with_min_subscription_duration(client, persistence_path, Duration::from_secs(60))
    }

    pub fn with_min_subscription_duration(
        client: Arc<MooClient>,
        persistence_path: impl Into<PathBuf>,
        min_subscription_duration: Duration,
    ) -> Self {
        Self::with_quote_client(client, persistence_path, min_subscription_duration)
    }

    pub fn with_quote_client(
        client: Arc<dyn DaemonQuoteClient>,
        persistence_path: impl Into<PathBuf>,
        min_subscription_duration: Duration,
    ) -> Self {
        Self {
            client,
            inner: Arc::new(Mutex::new(Inner::default())),
            min_subscription_duration,
            persistence_path: persistence_path.into(),
        }
    }

    pub fn start_push_router(&self) {
        let client = Arc::clone(&self.client);
        let inner = Arc::clone(&self.inner);
        tokio::spawn(async move {
            {
                let mut inner = inner.lock().await;
                if inner.push_router_started {
                    tracing::debug!("daemon push router already started");
                    return;
                }
                inner.push_router_started = true;
            }
            let stream = client.subscribe_push_stream();
            run_push_router(stream, inner).await;
        });
    }

    pub async fn subscribe_basic(&self, security: Security) -> Result<SubscriptionLease, MooError> {
        self.subscribe(vec![(security, SubType::Basic)]).await
    }

    pub async fn subscribe(
        &self,
        interests: Vec<(Security, SubType)>,
    ) -> Result<SubscriptionLease, MooError> {
        let (tx, rx) = mpsc::channel(256);
        let subscriber_id = {
            let mut inner = self.inner.lock().await;
            inner.next_subscriber_id += 1;
            let subscriber_id = SubscriberId(inner.next_subscriber_id);
            inner.subscriber_senders.insert(subscriber_id, tx);
            subscriber_id
        };
        let snapshots = self
            .add_interest_pairs_for_subscriber(subscriber_id, interests)
            .await?;

        Ok(SubscriptionLease {
            subscriber_id,
            receiver: rx,
            initial_snapshot: snapshots.into_iter().next(),
        })
    }

    pub async fn add_interests_for_subscriber(
        &self,
        subscriber_id: SubscriberId,
        securities: Vec<Security>,
        sub_types: Vec<SubType>,
    ) -> Result<Vec<BasicQuote>, MooError> {
        let interests = securities
            .into_iter()
            .flat_map(|security| {
                sub_types
                    .iter()
                    .copied()
                    .map(move |sub_type| (security.clone(), sub_type))
            })
            .collect();
        self.add_interest_pairs_for_subscriber(subscriber_id, interests)
            .await
    }

    pub async fn add_interest_pairs_for_subscriber(
        &self,
        subscriber_id: SubscriberId,
        interests: Vec<(Security, SubType)>,
    ) -> Result<Vec<BasicQuote>, MooError> {
        let mut real_subs = Vec::new();
        let mut snapshots = Vec::new();
        {
            let mut inner = self.inner.lock().await;
            for (security, sub_type) in &interests {
                let key = SubscriptionKey::new(security.clone(), *sub_type);
                if let Some(handle) = inner.pending_unsubscribes.remove(&key) {
                    handle.abort();
                }
                let needs_real_sub =
                    inner
                        .table
                        .add_interest(subscriber_id, security.clone(), *sub_type)
                        && !inner.restored_subscriptions.contains(&key);
                if needs_real_sub {
                    real_subs.push((security.clone(), *sub_type));
                }
                if let Some(snapshot) = inner.snapshots.get(security).cloned() {
                    snapshots.push(snapshot);
                }
            }
        }

        for (security, sub_type) in &real_subs {
            self.client
                .subscribe(vec![security.clone()], vec![*sub_type])
                .await?;
            let mut inner = self.inner.lock().await;
            inner.subscribed_at.insert(
                SubscriptionKey::new(security.clone(), *sub_type),
                Instant::now(),
            );
            inner.stats.opend_subscribe_requests += 1;
        }

        self.persist_current_subscriptions().await?;
        Ok(snapshots)
    }

    pub async fn restore_global_subscriptions(
        &self,
        interests: Vec<(Security, SubType)>,
    ) -> Result<(), MooError> {
        let mut real_subs = Vec::new();
        {
            let mut inner = self.inner.lock().await;
            for (security, sub_type) in &interests {
                let key = SubscriptionKey::new(security.clone(), *sub_type);
                if let Some(handle) = inner.pending_unsubscribes.remove(&key) {
                    handle.abort();
                }
                if !inner.table.is_interested(security, *sub_type)
                    && inner.restored_subscriptions.insert(key.clone())
                {
                    inner.subscribed_at.insert(key, Instant::now());
                    real_subs.push((security.clone(), *sub_type));
                }
            }
        }
        for (security, sub_type) in real_subs {
            self.client
                .subscribe(vec![security], vec![sub_type])
                .await?;
            self.inner.lock().await.stats.opend_subscribe_requests += 1;
        }
        Ok(())
    }

    pub async fn unsubscribe(
        &self,
        subscriber_id: SubscriberId,
        security: &Security,
        sub_type: SubType,
    ) -> Result<(), MooError> {
        let key = SubscriptionKey::new(security.clone(), sub_type);
        let restored = self
            .inner
            .lock()
            .await
            .restored_subscriptions
            .contains(&key);
        let became_empty = self
            .remove_interest(subscriber_id, security, sub_type)
            .await?;
        if became_empty && !restored {
            self.schedule_or_run_unsubscribe(key).await;
        }
        self.persist_current_subscriptions().await
    }

    pub async fn remove_subscriber(&self, subscriber_id: SubscriberId) -> Result<(), MooError> {
        let emptied = {
            let mut inner = self.inner.lock().await;
            inner.subscriber_senders.remove(&subscriber_id);
            inner.table.remove_all_for_subscriber(subscriber_id)
        };
        for key in emptied {
            if !self
                .inner
                .lock()
                .await
                .restored_subscriptions
                .contains(&key)
            {
                self.schedule_or_run_unsubscribe(key).await;
            }
        }
        self.persist_current_subscriptions().await
    }

    async fn remove_interest(
        &self,
        subscriber_id: SubscriberId,
        security: &Security,
        sub_type: SubType,
    ) -> Result<bool, MooError> {
        let mut inner = self.inner.lock().await;
        Ok(inner
            .table
            .remove_interest(subscriber_id, security, sub_type))
    }

    async fn schedule_or_run_unsubscribe(&self, key: SubscriptionKey) {
        let elapsed = {
            let inner = self.inner.lock().await;
            inner
                .subscribed_at
                .get(&key)
                .map(Instant::elapsed)
                .unwrap_or(self.min_subscription_duration)
        };
        let delay = self.min_subscription_duration.saturating_sub(elapsed);
        if delay.is_zero() {
            spawn_delayed_unsubscribe(
                Arc::clone(&self.client),
                Arc::clone(&self.inner),
                key,
                Duration::ZERO,
            )
            .await;
        } else {
            let handle = spawn_delayed_unsubscribe(
                Arc::clone(&self.client),
                Arc::clone(&self.inner),
                key.clone(),
                delay,
            )
            .await;
            self.inner
                .lock()
                .await
                .pending_unsubscribes
                .insert(key, handle);
        }
    }

    pub async fn snapshot(&self, security: &Security) -> Option<BasicQuote> {
        self.inner.lock().await.snapshots.get(security).cloned()
    }

    pub async fn update_snapshot(&self, quote: BasicQuote) {
        self.inner.lock().await.snapshots.update(quote);
    }

    pub async fn get_snapshot(
        &self,
        securities: Vec<Security>,
    ) -> Result<Vec<GetSnapshotResult>, MooError> {
        let (mut results, misses) = {
            let inner = self.inner.lock().await;
            split_cache_hits(&inner.snapshots, securities)
        };

        if !misses.is_empty() {
            self.inner.lock().await.stats.opend_get_basic_quote_requests += 1;
            results.extend(fetch_misses(self.client.as_ref(), misses).await?);
        }

        Ok(results)
    }

    pub async fn subscribers_for(
        &self,
        security: &Security,
        sub_type: SubType,
    ) -> Vec<SubscriberId> {
        self.inner
            .lock()
            .await
            .table
            .subscribers_for(security, sub_type)
    }

    pub async fn stats(&self) -> DaemonStats {
        self.inner.lock().await.stats.clone()
    }

    pub async fn pending_unsubscribe_count(&self) -> usize {
        self.inner.lock().await.pending_unsubscribes.len()
    }

    pub async fn persisted_entries(&self) -> Vec<PersistedSubscription> {
        let inner = self.inner.lock().await;
        union_subscription_keys(&inner)
            .into_iter()
            .map(|key| PersistedSubscription {
                security: key.security,
                sub_type: key.sub_type,
            })
            .collect()
    }

    pub async fn subscriber_count(&self) -> usize {
        self.inner.lock().await.subscriber_senders.len()
    }

    pub async fn subscription_count(&self) -> usize {
        let inner = self.inner.lock().await;
        union_subscription_keys(&inner).len()
    }

    pub async fn status(&self) -> crate::daemon::DaemonStatus {
        let inner = self.inner.lock().await;
        crate::daemon::DaemonStatus {
            stats: inner.stats.clone(),
            subscriber_count: inner.subscriber_senders.len(),
            subscription_count: union_subscription_keys(&inner).len(),
            pending_unsubscribe_count: inner.pending_unsubscribes.len(),
        }
    }

    pub async fn persist_current_subscriptions(&self) -> Result<(), MooError> {
        let entries = {
            let inner = self.inner.lock().await;
            union_subscription_keys(&inner)
                .into_iter()
                .map(|key| PersistedSubscription {
                    security: key.security,
                    sub_type: key.sub_type,
                })
                .collect::<Vec<_>>()
        };
        persistence::write_subscriptions(&self.persistence_path, &entries)
    }

    pub fn load_persisted_subscriptions(
        path: impl AsRef<std::path::Path>,
    ) -> Result<Vec<PersistedSubscription>, MooError> {
        persistence::read_subscriptions(path)
    }
}

fn union_subscription_keys(inner: &Inner) -> HashSet<SubscriptionKey> {
    let mut keys = inner.table.keys().into_iter().collect::<HashSet<_>>();
    keys.extend(inner.restored_subscriptions.iter().cloned());
    keys
}

impl FanoutState for Inner {
    fn route_basic_quote(&mut self, quote: BasicQuote) -> Vec<mpsc::Sender<DaemonEvent>> {
        self.snapshots.update(quote.clone());
        self.table
            .subscribers_for(&quote.security, SubType::Basic)
            .into_iter()
            .filter_map(|id| self.subscriber_senders.get(&id).cloned())
            .collect()
    }
}

async fn spawn_delayed_unsubscribe(
    client: Arc<dyn DaemonQuoteClient>,
    inner: Arc<Mutex<Inner>>,
    key: SubscriptionKey,
    delay: Duration,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        if !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
        {
            let inner = inner.lock().await;
            if inner.table.is_interested(&key.security, key.sub_type) {
                return;
            }
        }
        match client
            .unsubscribe(vec![key.security.clone()], vec![key.sub_type])
            .await
        {
            Ok(()) => {
                let mut inner = inner.lock().await;
                inner.pending_unsubscribes.remove(&key);
                inner.subscribed_at.remove(&key);
                inner.stats.opend_unsubscribe_requests += 1;
            }
            Err(err) => {
                tracing::warn!(error = %err, ?key, "OpenD unsubscribe failed");
            }
        }
    })
}

pub use crate::daemon::persistence::{read_subscriptions, write_subscriptions};
