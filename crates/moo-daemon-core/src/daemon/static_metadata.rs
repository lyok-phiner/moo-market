//! Daemon-owned quasi-static OpenD metadata repository.
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
#[cfg(test)]
use std::sync::atomic::Ordering;
use tokio::sync::{Mutex, Notify};

use super::static_metadata_mutation::apply_metadata_mutation;
pub use super::static_metadata_mutation::StaticMetadataMutation;
use crate::daemon::DaemonWatchlistClient;
use moo::{
    api::{
        GetWatchlistSecuritiesResult, WatchlistGroup, WatchlistGroupType, WatchlistGroupTypeFilter,
    },
    MooError,
};
pub use moo_daemon_models::StaticMetadataScope;

/// P196A — L2 snapshot schema version. Bumped from 1 → 2 because the snapshot
/// now carries both Custom AND System quasi-static group metadata. Any older
/// Custom-only snapshot fails schema validation and triggers one cold bootstrap.
pub const STATIC_METADATA_SCHEMA_VERSION: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StaticMetadataSource {
    OpenDBootstrap,
    ManualRefresh,
    PersistentCache,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StaticMetadataSnapshot {
    pub schema_version: u32,
    pub scope: StaticMetadataScope,
    pub revision: u64,
    pub created_at: String,
    pub refreshed_at: String,
    pub source: StaticMetadataSource,
    pub groups: Vec<WatchlistGroup>,
    pub members_by_group: HashMap<String, GetWatchlistSecuritiesResult>,
}
impl StaticMetadataSnapshot {
    pub fn scope(&self) -> &StaticMetadataScope {
        &self.scope
    }
    fn now() -> String {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()
            .to_string()
    }
    pub fn load(path: &Path, scope: &StaticMetadataScope) -> Option<Self> {
        let bytes = std::fs::read(path).ok()?;
        let mut value: Self = serde_json::from_slice(&bytes).ok()?;
        if value.schema_version != STATIC_METADATA_SCHEMA_VERSION || value.scope != *scope {
            return None;
        }
        value.source = StaticMetadataSource::PersistentCache;
        Some(value)
    }
    pub fn persist_atomic(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let bytes = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        moo::security::write_private_atomic(path, &bytes).map_err(std::io::Error::other)
    }
}

#[derive(Debug, Clone, Default)]
pub enum StaticRepositoryState {
    #[default]
    Empty,
    Loading(Arc<Notify>),
    Ready(Arc<StaticMetadataSnapshot>),
    /// Ready but the remote result of a partial mutation is not fully determined;
    /// consumers may read the last good snapshot but mutation-sensitive logic
    /// must know it may be stale until an explicit refresh (P192).
    ReadyButRefreshRequired(Arc<StaticMetadataSnapshot>),
    FailedNoCache(String),
}

#[cfg(test)]
pub(crate) struct PersistenceBarrier {
    pub(crate) arrived: Notify,
    pub(crate) release: Notify,
}

#[cfg(test)]
impl PersistenceBarrier {
    pub(crate) fn new() -> Self {
        Self {
            arrived: Notify::new(),
            release: Notify::new(),
        }
    }
}

#[cfg(test)]
pub(crate) struct RefreshFetchBarrier {
    pub(crate) fetched: Notify,
    pub(crate) resume: Notify,
}

#[cfg(test)]
impl RefreshFetchBarrier {
    pub(crate) fn new() -> Self {
        Self {
            fetched: Notify::new(),
            resume: Notify::new(),
        }
    }
}

pub struct OpenDStaticMetadataRepository {
    state: Mutex<StaticRepositoryState>,
    client: Arc<dyn DaemonWatchlistClient>,
    path: PathBuf,
    scope: StaticMetadataScope,
    /// Serializes explicit refreshes; tracks single-flight + cooldown.
    refresh_shared: Mutex<RefreshSharedState>,
    /// P195 — tracked L2 persistence health, independent of stale metadata state.
    persistence: Mutex<StaticMetadataPersistenceHealth>,
    /// Minimum interval between explicit refreshes (daemon-side cooldown).
    refresh_cooldown: Duration,
    #[cfg(test)]
    persist_override: std::sync::Arc<std::sync::atomic::AtomicBool>,
    #[cfg(test)]
    refresh_fetch_barrier: std::sync::Mutex<Option<Arc<RefreshFetchBarrier>>>,
    #[cfg(test)]
    persistence_barrier: std::sync::Mutex<Option<Arc<PersistenceBarrier>>>,
}

/// Per-repository state for explicit refresh single-flight and cooldown.
#[derive(Default)]
struct RefreshSharedState {
    in_flight: Option<Arc<Notify>>,
    cooldown_until: Option<Instant>,
    last_result: Option<StaticMetadataRefreshResult>,
}

/// Outcome of an explicit static metadata refresh.
#[derive(Debug, Clone)]
pub enum StaticMetadataRefreshOutcome {
    Success,
    RateLimited { retry_after_ms: u64 },
    Failed { kind: String },
}

/// Result of an explicit static metadata refresh.
#[derive(Debug, Clone)]
pub struct StaticMetadataRefreshResult {
    pub revision: u64,
    pub refresh_required_cleared: bool,
    pub outcome: StaticMetadataRefreshOutcome,
}

/// P195 — concise, safe classification of an L2 persistence failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum StaticMetadataPersistenceErrorKind {
    PermissionDenied,
    NoSpace,
    Io,
    Serialization,
    AtomicReplace,
    Unknown,
}
impl StaticMetadataPersistenceErrorKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            StaticMetadataPersistenceErrorKind::PermissionDenied => "PermissionDenied",
            StaticMetadataPersistenceErrorKind::NoSpace => "NoSpace",
            StaticMetadataPersistenceErrorKind::Io => "Io",
            StaticMetadataPersistenceErrorKind::Serialization => "Serialization",
            StaticMetadataPersistenceErrorKind::AtomicReplace => "AtomicReplace",
            StaticMetadataPersistenceErrorKind::Unknown => "Unknown",
        }
    }
}

/// P195 — in-memory L2 persistence health. Tracks only what can be proven
/// without reading L2 from disk at status time.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct StaticMetadataPersistenceHealth {
    /// Last revision successfully persisted to L2, if one is known.
    /// Named honestly: hydration and success writes set it; it is *not* a
    /// guaranteed live disk read.
    pub last_known_persisted_revision: Option<u64>,
    #[serde(default)]
    pub last_success_at: Option<String>,
    #[serde(default)]
    pub last_failure_at: Option<String>,
    #[serde(default)]
    pub failure_kind: Option<StaticMetadataPersistenceErrorKind>,
}
impl StaticMetadataPersistenceHealth {
    pub fn healthy(&self) -> bool {
        self.failure_kind.is_none()
    }
}

/// P195 — snapshot consumed by daemon status/diagnostics. Carries the runtime
/// (L1) revision together with tracked persistence health.
#[derive(Debug, Clone)]
pub struct PersistenceHealthSnapshot {
    pub healthy: bool,
    pub runtime_revision: u64,
    pub persisted_revision: Option<u64>,
    pub last_success_at: Option<String>,
    pub last_failure_at: Option<String>,
    pub failure_kind: Option<String>,
}

fn classify_persist_error(error: &std::io::Error) -> StaticMetadataPersistenceErrorKind {
    use std::io::ErrorKind;
    match error.kind() {
        ErrorKind::PermissionDenied => StaticMetadataPersistenceErrorKind::PermissionDenied,
        ErrorKind::StorageFull => StaticMetadataPersistenceErrorKind::NoSpace,
        _ if error.raw_os_error() == Some(28) => StaticMetadataPersistenceErrorKind::NoSpace,
        _ if error.kind() == ErrorKind::OutOfMemory => StaticMetadataPersistenceErrorKind::NoSpace,
        _ => StaticMetadataPersistenceErrorKind::Io,
    }
}
#[cfg(test)]
#[allow(clippy::items_after_test_module)]
mod tests {
    use super::*;
    use moo::{
        MooError, Security, WatchlistGroup, WatchlistGroupType, WatchlistGroupTypeFilter,
        WatchlistItem, WatchlistModifyOp, WatchlistSecurityType,
    };
    use std::{
        future::Future,
        pin::Pin,
        sync::atomic::{AtomicBool, AtomicUsize, Ordering},
        time::Duration,
    };

    #[derive(Default)]
    struct Mock {
        groups: AtomicUsize,
        members: std::sync::Mutex<HashMap<String, AtomicUsize>>,
        filters: std::sync::Mutex<Vec<WatchlistGroupTypeFilter>>,
        fail: AtomicBool,
        delay: Duration,
        /// P196A — optional System groups returned alongside the Custom groups.
        system_names: std::sync::Mutex<Vec<String>>,
    }
    impl Mock {
        fn with_system(self, names: &[&str]) -> Self {
            *self.system_names.lock().unwrap() = names.iter().map(|s| s.to_string()).collect();
            self
        }
    }
    impl DaemonWatchlistClient for Mock {
        fn get_user_security_groups<'a>(
            &'a self,
        ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistGroup>, MooError>> + Send + 'a>>
        {
            self.get_user_security_groups_by_type(WatchlistGroupTypeFilter::Custom)
        }
        fn get_user_security_groups_by_type<'a>(
            &'a self,
            filter: WatchlistGroupTypeFilter,
        ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistGroup>, MooError>> + Send + 'a>>
        {
            let f = filter;
            let systems = self.system_names.lock().unwrap().clone();
            Box::pin(async move {
                self.filters.lock().unwrap().push(f);
                self.groups.fetch_add(1, Ordering::Relaxed);
                tokio::time::sleep(self.delay).await;
                if self.fail.load(Ordering::Relaxed) {
                    return Err(MooError::Internal("mock failure".into()));
                }
                let mut all = vec![group("A"), group("B"), group("A")];
                all.extend(systems.iter().map(|name| system_group(name)));
                Ok(all)
            })
        }
        fn get_user_securities<'a>(
            &'a self,
            name: &'a str,
        ) -> Pin<Box<dyn Future<Output = Result<Vec<WatchlistItem>, MooError>> + Send + 'a>>
        {
            let n = name.to_owned();
            Box::pin(async move {
                let mut m = self.members.lock().unwrap();
                m.entry(n.clone())
                    .or_default()
                    .fetch_add(1, Ordering::Relaxed);
                Ok(vec![item(&n)])
            })
        }
        fn modify_user_security<'a>(
            &'a self,
            _: &'a str,
            _: WatchlistModifyOp,
            _: Vec<Security>,
        ) -> Pin<Box<dyn Future<Output = Result<(), MooError>> + Send + 'a>> {
            Box::pin(async { Ok(()) })
        }
    }
    fn group(name: &str) -> WatchlistGroup {
        WatchlistGroup {
            name: name.into(),
            group_type: WatchlistGroupType::Custom,
            raw_name_hex: None,
        }
    }
    fn system_group(name: &str) -> WatchlistGroup {
        WatchlistGroup {
            name: name.into(),
            group_type: WatchlistGroupType::System,
            raw_name_hex: None,
        }
    }
    fn item(name: &str) -> WatchlistItem {
        WatchlistItem {
            security: Security::new(moo::Market::Us, name),
            name: None,
            groups: vec![name.into()],
            security_type: WatchlistSecurityType::Equity,
            is_us_market: true,
            eligible_for_auto_subscribe: true,
        }
    }
    fn scope(s: &str) -> StaticMetadataScope {
        StaticMetadataScope::parse(s).unwrap()
    }
    fn repo(mock: Arc<Mock>, path: &Path) -> OpenDStaticMetadataRepository {
        OpenDStaticMetadataRepository::new(mock, path.to_path_buf(), scope("scope-a"))
    }
    fn default_repo(mock: Arc<Mock>, path: &Path) -> OpenDStaticMetadataRepository {
        OpenDStaticMetadataRepository::new(
            mock,
            path.to_path_buf(),
            StaticMetadataScope::default_profile(),
        )
    }

    #[tokio::test]
    async fn t1_l1_hit_avoids_opend() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let r = repo(mock.clone(), &dir.path().join("x"));
        let _ = r.get_snapshot().await.unwrap();
        assert_eq!(mock.groups.load(Ordering::Relaxed), 1);
        let _ = r.get_snapshot().await.unwrap();
        assert_eq!(mock.groups.load(Ordering::Relaxed), 1);
    }
    #[tokio::test]
    async fn t2_l2_hit_avoids_opend() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let r = repo(mock.clone(), &dir.path().join("x"));
        let _ = r.get_snapshot().await.unwrap();
        let r2 = repo(mock.clone(), &dir.path().join("x"));
        assert!(r2.get_snapshot().await.is_ok());
        assert_eq!(mock.groups.load(Ordering::Relaxed), 1);
    }
    #[tokio::test]
    async fn t3b_deduplicates_groups() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let r = repo(mock.clone(), &dir.path().join("x"));
        r.get_snapshot().await.unwrap();
        let m = mock.members.lock().unwrap();
        assert_eq!(m["A"].load(Ordering::Relaxed), 1);
        assert_eq!(m["B"].load(Ordering::Relaxed), 1);
    }
    #[tokio::test]
    async fn t4_concurrent_single_flight() {
        let mock = Arc::new(Mock {
            delay: Duration::from_millis(20),
            ..Default::default()
        });
        let dir = tempfile::tempdir().unwrap();
        let r = Arc::new(repo(mock.clone(), &dir.path().join("x")));
        let mut tasks = Vec::new();
        for _ in 0..5 {
            let r = Arc::clone(&r);
            tasks.push(tokio::spawn(async move {
                r.get_snapshot().await.unwrap().revision
            }));
        }
        for t in tasks {
            t.await.unwrap();
        }
        assert_eq!(mock.groups.load(Ordering::Relaxed), 1);
    }
    #[tokio::test]
    async fn t5_corrupt_l2_replaced() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x");
        std::fs::write(&path, b"bad").unwrap();
        repo(mock.clone(), &path).get_snapshot().await.unwrap();
        assert_eq!(mock.groups.load(Ordering::Relaxed), 1);
        assert!(StaticMetadataSnapshot::load(&path, &scope("scope-a")).is_some());
    }
    #[tokio::test]
    async fn t6_wrong_scope_ignored() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x");
        repo(mock.clone(), &path).get_snapshot().await.unwrap();
        let other = OpenDStaticMetadataRepository::new(mock.clone(), path, scope("scope-b"));
        other.get_snapshot().await.unwrap();
        assert_eq!(mock.groups.load(Ordering::Relaxed), 2);
    }
    #[tokio::test]
    async fn t7_persist_failure_keeps_l1() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let r = repo(mock.clone(), &dir.path().join("x"));
        r.inject_persist_failure(true);
        assert!(r.get_snapshot().await.is_ok());
        assert!(r.state_is_ready().await);
    }
    #[tokio::test]
    async fn t8_failure_is_sticky() {
        let mock = Arc::new(Mock {
            fail: AtomicBool::new(true),
            ..Default::default()
        });
        let dir = tempfile::tempdir().unwrap();
        let r = repo(mock.clone(), &dir.path().join("x"));
        assert!(r.get_snapshot().await.is_err());
        assert!(r.get_snapshot().await.is_err());
        assert_eq!(mock.groups.load(Ordering::Relaxed), 1);
    }

    // V3 — metadata unavailable: service boundary propagates error, no action.
    #[tokio::test]
    async fn v3_metadata_unavailable_errors_with_no_direct_read() {
        let mock = Arc::new(Mock {
            fail: AtomicBool::new(true),
            ..Default::default()
        });
        let dir = tempfile::tempdir().unwrap();
        let r = repo(mock.clone(), &dir.path().join("x"));
        // FailedNoCache -> get_snapshot errors; the only read is the failed bootstrap.
        assert!(r.get_snapshot().await.is_err());
        assert_eq!(mock.groups.load(Ordering::Relaxed), 1);
    }

    // V4 — one snapshot per operation: repeated get_snapshot reuses the same Arc and
    // performs a single OpenD read (L1 hit), so a multi-validation operation
    // reusing one snapshot costs zero additional reads.
    #[tokio::test]
    async fn v4_one_snapshot_per_operation_reuses_arc() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let r = repo(mock.clone(), &dir.path().join("x"));
        let a = r.get_snapshot().await.unwrap();
        assert_eq!(mock.groups.load(Ordering::Relaxed), 1);
        let b = r.get_snapshot().await.unwrap();
        // L1 hit -> no further OpenD read.
        assert_eq!(mock.groups.load(Ordering::Relaxed), 1);
        assert!(Arc::ptr_eq(&a, &b));
    }

    // O6 — one reorder operation acquires the snapshot once: the repository
    // L1 path serves the exact same Arc for a single operation's preflight.
    #[tokio::test]
    async fn o6_snapshot_acquired_once_per_operation() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let r = repo(mock.clone(), &dir.path().join("x"));
        let snap = r.get_snapshot().await.unwrap();
        assert_eq!(mock.groups.load(Ordering::Relaxed), 1);
        // The reorder preflight reuses the same snapshot Arc with zero extra reads.
        let reused = r.get_snapshot().await.unwrap();
        assert_eq!(mock.groups.load(Ordering::Relaxed), 1);
        assert!(Arc::ptr_eq(&snap, &reused));
    }

    // O5 — repository unavailable (FailedNoCache): preflight cannot proceed,
    // only the single failed bootstrap read occurs, zero additional reads.
    #[tokio::test]
    async fn o5_repository_unavailable_blocks_preflight() {
        let mock = Arc::new(Mock {
            fail: AtomicBool::new(true),
            ..Default::default()
        });
        let dir = tempfile::tempdir().unwrap();
        let r = repo(mock.clone(), &dir.path().join("x"));
        assert!(r.get_snapshot().await.is_err());
        assert_eq!(mock.groups.load(Ordering::Relaxed), 1);
    }

    fn membership_codes(snap: &StaticMetadataSnapshot, group: &str) -> Vec<String> {
        snap.members_by_group
            .get(group)
            .map(|r| {
                r.securities
                    .iter()
                    .map(|i| i.security.code.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    // M1 — add member reconciles L1 and L2, revision +1, no post-write READ.
    #[tokio::test]
    async fn m1_add_member_reconciles() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let r = repo(mock.clone(), &dir.path().join("x"));
        let base = r.get_snapshot().await.unwrap();
        let rev0 = base.revision;
        let added = r
            .apply_mutation(
                base.revision,
                StaticMetadataMutation::AddMember {
                    group_name: "A".into(),
                    symbols: vec![Security::new(moo::Market::Us, "ZZ")],
                },
            )
            .await
            .unwrap();
        assert_eq!(added.revision, rev0 + 1);
        assert!(membership_codes(&added, "A").iter().any(|c| c == "ZZ"));
        // L1 reflects it.
        let l1 = r.get_snapshot().await.unwrap();
        assert!(membership_codes(&l1, "A").iter().any(|c| c == "ZZ"));
        // L2 persists the same revision + member.
        let l2 = StaticMetadataSnapshot::load(&dir.path().join("x"), &scope("scope-a")).unwrap();
        assert_eq!(l2.revision, rev0 + 1);
        assert!(membership_codes(&l2, "A").iter().any(|c| c == "ZZ"));
    }

    // M2 — remove member reconciles L1 and L2, revision +1.
    #[tokio::test]
    async fn m2_remove_member_reconciles() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let r = repo(mock.clone(), &dir.path().join("x"));
        let base = r.get_snapshot().await.unwrap();
        let rev0 = base.revision;
        let removed = r
            .apply_mutation(
                base.revision,
                StaticMetadataMutation::RemoveMember {
                    group_name: "A".into(),
                    symbols: vec![Security::new(moo::Market::Us, "A")],
                },
            )
            .await
            .unwrap();
        assert_eq!(removed.revision, rev0 + 1);
        assert!(!membership_codes(&removed, "A").iter().any(|c| c == "A"));
        let l1 = r.get_snapshot().await.unwrap();
        assert!(membership_codes(&l1, "A").is_empty());
        let l2 = StaticMetadataSnapshot::load(&dir.path().join("x"), &scope("scope-a")).unwrap();
        assert_eq!(l2.revision, rev0 + 1);
        assert!(membership_codes(&l2, "A").is_empty());
    }

    // M3 — replace members reconciles to the exact deterministic target, revision +1 once.
    #[tokio::test]
    async fn m3_replace_members_reconciles() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let r = repo(mock.clone(), &dir.path().join("x"));
        let base = r.get_snapshot().await.unwrap();
        let rev0 = base.revision;
        let replaced = r
            .apply_mutation(
                base.revision,
                StaticMetadataMutation::ReplaceMembers {
                    group_name: "A".into(),
                    symbols: vec![
                        Security::new(moo::Market::Us, "X"),
                        Security::new(moo::Market::Us, "Y"),
                    ],
                },
            )
            .await
            .unwrap();
        assert_eq!(replaced.revision, rev0 + 1);
        assert_eq!(
            membership_codes(&replaced, "A"),
            vec!["X".to_string(), "Y".to_string()]
        );
        let l2 = StaticMetadataSnapshot::load(&dir.path().join("x"), &scope("scope-a")).unwrap();
        assert_eq!(
            membership_codes(&l2, "A"),
            vec!["X".to_string(), "Y".to_string()]
        );
    }

    // M4/M5 — create/delete/rename group are not supported in this codebase
    // (no such OpenD mutation API exists). ReplaceMembers covers deterministic
    // set membership; the group-list map is unchanged by these mutation types.

    // M6 — reorder reconciles repository order exactly once.
    #[tokio::test]
    async fn m6_reorder_reconciles() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let r = repo(mock.clone(), &dir.path().join("x"));
        let base = r.get_snapshot().await.unwrap();
        let _ = r
            .apply_mutation(
                base.revision,
                StaticMetadataMutation::ReplaceMembers {
                    group_name: "A".into(),
                    symbols: vec![
                        Security::new(moo::Market::Us, "A"),
                        Security::new(moo::Market::Us, "B"),
                        Security::new(moo::Market::Us, "C"),
                    ],
                },
            )
            .await
            .unwrap();
        let cur = r.get_snapshot().await.unwrap();
        let reordered = r
            .apply_mutation(
                cur.revision,
                StaticMetadataMutation::ReorderGroup {
                    group_name: "A".into(),
                    order: vec![
                        Security::new(moo::Market::Us, "B"),
                        Security::new(moo::Market::Us, "A"),
                        Security::new(moo::Market::Us, "C"),
                    ],
                },
            )
            .await
            .unwrap();
        assert_eq!(
            membership_codes(&reordered, "A"),
            vec!["B".to_string(), "A".to_string(), "C".to_string()]
        );
        let l2 = StaticMetadataSnapshot::load(&dir.path().join("x"), &scope("scope-a")).unwrap();
        assert_eq!(
            membership_codes(&l2, "A"),
            vec!["B".to_string(), "A".to_string(), "C".to_string()]
        );
    }

    // M8 — partial/unknown final state: repository marked refresh-required.
    #[tokio::test]
    async fn m8_partial_failure_marks_stale() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let r = repo(mock.clone(), &dir.path().join("x"));
        let base = r.get_snapshot().await.unwrap();
        r.mark_metadata_stale().await.unwrap();
        // Consumers can still read the last good snapshot...
        let l1 = r.get_snapshot().await.unwrap();
        assert_eq!(l1.revision, base.revision);
        // ...but mutation reconcile is refused until refresh.
        assert!(r
            .apply_mutation(
                base.revision,
                StaticMetadataMutation::AddMember {
                    group_name: "A".into(),
                    symbols: vec![Security::new(moo::Market::Us, "ZZ")],
                },
            )
            .await
            .is_err());
    }

    // M9 — persistence failure after reconcile keeps L1 and advances revision.
    #[tokio::test]
    async fn m9_persist_failure_keeps_l1() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let r = repo(mock.clone(), &dir.path().join("x"));
        let base = r.get_snapshot().await.unwrap();
        r.inject_persist_failure(true);
        let res = r
            .apply_mutation(
                base.revision,
                StaticMetadataMutation::AddMember {
                    group_name: "A".into(),
                    symbols: vec![Security::new(moo::Market::Us, "ZZ")],
                },
            )
            .await;
        // L1 reconcile succeeds and revision advances even though L2 persist failed.
        let snap = res.unwrap();
        assert_eq!(snap.revision, base.revision + 1);
        let l1 = r.get_snapshot().await.unwrap();
        assert_eq!(l1.revision, base.revision + 1);
    }

    // B5 — ReadyButRefreshRequired: bootstrap uses the last good snapshot,
    // does not READ OpenD, does not hang.
    #[tokio::test]
    async fn b5_stale_returns_last_good_snapshot() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let r = repo(mock.clone(), &dir.path().join("x"));
        let base = r.get_snapshot().await.unwrap();
        let reads = mock.groups.load(Ordering::Relaxed);
        r.mark_metadata_stale().await.unwrap();
        let still = r.get_snapshot().await.unwrap();
        assert_eq!(still.revision, base.revision);
        assert_eq!(mock.groups.load(Ordering::Relaxed), reads);
    }

    // B6 — FailedNoCache: bootstrap terminates with an explicit error, no retry.
    #[tokio::test]
    async fn b6_failed_no_cache_terminal_error() {
        let mock = Arc::new(Mock {
            fail: AtomicBool::new(true),
            ..Default::default()
        });
        let dir = tempfile::tempdir().unwrap();
        let r = repo(mock.clone(), &dir.path().join("x"));
        assert!(r.get_snapshot().await.is_err());
        assert!(r.get_snapshot().await.is_err());
        // Failures are sticky; exactly one bootstrap read, never re-loops.
        assert_eq!(mock.groups.load(Ordering::Relaxed), 1);
    }

    // P194-S-producer — `is_stale()` reflects the `ReadyButRefreshRequired`
    // transition and a successful refresh clears it.
    #[tokio::test]
    async fn p194_is_stale_reflects_transition_and_refresh() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let r = repo(mock.clone(), &dir.path().join("x"));
        let _ = r.get_snapshot().await.unwrap();
        assert!(!r.is_stale().await, "Ready is not stale");
        r.mark_metadata_stale().await.unwrap();
        assert!(r.is_stale().await, "ReadyButRefreshRequired is stale");
        // Successful explicit refresh clears stale.
        let res = r.refresh_static_metadata().await;
        assert!(matches!(res.outcome, StaticMetadataRefreshOutcome::Success));
        assert!(
            !r.is_stale().await,
            "refresh reaches Ready and clears stale"
        );
    }

    // P194-S8-daemon — L2 persistence failure does NOT imply stale: the
    // repository stays `Ready` and `is_stale()` stays false (P195 owns
    // persistence health). No OpenD re-read on the persist-failed path.
    #[tokio::test]
    async fn p194_persist_failure_not_stale() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let r = repo(mock.clone(), &dir.path().join("x"));
        let base = r.get_snapshot().await.unwrap();
        let reads_before = mock.groups.load(Ordering::Relaxed);
        r.inject_persist_failure(true);
        let res = r
            .apply_mutation(
                base.revision,
                StaticMetadataMutation::AddMember {
                    group_name: "A".into(),
                    symbols: vec![Security::new(moo::Market::Us, "ZZ")],
                },
            )
            .await
            .unwrap();
        assert_eq!(res.revision, base.revision + 1);
        assert!(
            !r.is_stale().await,
            "persistence failure alone must not mark metadata stale"
        );
        assert_eq!(
            mock.groups.load(Ordering::Relaxed),
            reads_before,
            "no OpenD re-read on persist-failed reconcile"
        );
    }

    // H1 — L2 hydration initializes Healthy with matching runtime/persisted revision.
    #[tokio::test]
    async fn h1_l2_hydration_healthy() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x");
        let r1 = repo(mock.clone(), &path);
        let _ = r1.get_snapshot().await.unwrap(); // cold bootstrap persists rev 1
        assert_eq!(mock.groups.load(Ordering::Relaxed), 1);
        let r2 = repo(mock.clone(), &path);
        let snap = r2.get_snapshot().await.unwrap();
        let h = r2.persistence_health().await;
        assert!(h.healthy);
        assert_eq!(h.runtime_revision, snap.revision);
        assert_eq!(h.persisted_revision, Some(snap.revision));
        assert_eq!(
            mock.groups.load(Ordering::Relaxed),
            1,
            "hydration does no OpenD read"
        );
    }

    // H2 — mutation persist success advances both revisions and stays Healthy.
    #[tokio::test]
    async fn h2_mutation_persist_success() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let r = repo(mock.clone(), &dir.path().join("x"));
        let base = r.get_snapshot().await.unwrap();
        let res = r
            .apply_mutation(
                base.revision,
                StaticMetadataMutation::AddMember {
                    group_name: "A".into(),
                    symbols: vec![Security::new(moo::Market::Us, "ZZ")],
                },
            )
            .await
            .unwrap();
        let h = r.persistence_health().await;
        assert_eq!(h.runtime_revision, res.revision);
        assert_eq!(h.persisted_revision, Some(res.revision));
        assert!(h.healthy);
    }

    // H3 — mutation persist failure keeps fresh L1 authoritative and PersistFailed.
    #[tokio::test]
    async fn h3_mutation_persist_failure() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let r = repo(mock.clone(), &dir.path().join("x"));
        let base = r.get_snapshot().await.unwrap();
        let reads_before = mock.groups.load(Ordering::Relaxed);
        r.inject_persist_failure(true);
        r.apply_mutation(
            base.revision,
            StaticMetadataMutation::AddMember {
                group_name: "A".into(),
                symbols: vec![Security::new(moo::Market::Us, "ZZ")],
            },
        )
        .await
        .unwrap();
        let h = r.persistence_health().await;
        assert_eq!(h.runtime_revision, base.revision + 1);
        assert_eq!(h.persisted_revision, Some(base.revision), "L2 stays at N");
        assert!(!h.healthy);
        // Business snapshot contains the N+1 mutation (last-good is fresh L1).
        let snap = r.get_snapshot().await.unwrap();
        assert!(
            membership_codes(&snap, "A").contains(&"ZZ".to_string()),
            "L1 carries the N+1 mutation"
        );
        assert_eq!(
            mock.groups.load(Ordering::Relaxed),
            reads_before,
            "no OpenD read-after-write"
        );
    }

    // H4 — refresh persist failure: fresh L1, no rollback, no extra READ, PersistFailed.
    #[tokio::test]
    async fn h4_refresh_persist_failure() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let r = repo(mock.clone(), &dir.path().join("x"));
        let base = r.get_snapshot().await.unwrap();
        let reads_before = mock.groups.load(Ordering::Relaxed);
        r.clear_refresh_cooldown().await;
        r.inject_persist_failure(true);
        let res = r.refresh_static_metadata().await;
        assert!(matches!(res.outcome, StaticMetadataRefreshOutcome::Success));
        assert_eq!(res.revision, base.revision + 1);
        let h = r.persistence_health().await;
        assert_eq!(h.runtime_revision, res.revision);
        assert_eq!(h.persisted_revision, Some(base.revision));
        assert!(!h.healthy);
        // Refresh carried the one OpenD transaction; no read-after-write.
        assert_eq!(
            mock.groups.load(Ordering::Relaxed),
            reads_before + 1,
            "only the one refresh group-list transaction"
        );
    }

    // H5 — a later successful persistence recovers health and clears the error.
    #[tokio::test]
    async fn h5_recovery_after_later_persist_success() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let r = repo(mock.clone(), &dir.path().join("x"));
        let base = r.get_snapshot().await.unwrap();
        r.inject_persist_failure(true);
        let failing = r
            .apply_mutation(
                base.revision,
                StaticMetadataMutation::AddMember {
                    group_name: "A".into(),
                    symbols: vec![Security::new(moo::Market::Us, "ZZ")],
                },
            )
            .await
            .unwrap();
        assert!(!r.persistence_health().await.healthy);
        r.inject_persist_failure(false);
        let recovered = r
            .apply_mutation(
                failing.revision,
                StaticMetadataMutation::AddMember {
                    group_name: "A".into(),
                    symbols: vec![Security::new(moo::Market::Us, "YY")],
                },
            )
            .await
            .unwrap();
        let h = r.persistence_health().await;
        assert_eq!(h.persisted_revision, Some(recovered.revision));
        assert!(h.healthy);
        assert!(h.last_failure_at.is_none());
        assert!(h.failure_kind.is_none());
    }

    // H6 — status/health queries never touch disk or OpenD.
    #[tokio::test]
    async fn h6_status_queries_do_not_touch_disk_or_opend() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let r = repo(mock.clone(), &dir.path().join("x"));
        let _ = r.get_snapshot().await.unwrap();
        let reads_before = mock.groups.load(Ordering::Relaxed);
        for _ in 0..50 {
            let _ = r.persistence_health().await;
        }
        assert_eq!(mock.groups.load(Ordering::Relaxed), reads_before);
    }

    // H7-daemon — stale and PersistFailed can coexist orthogonally.
    #[tokio::test]
    async fn h7_stale_and_persist_failed_orthogonal() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let r = repo(mock.clone(), &dir.path().join("x"));
        let base = r.get_snapshot().await.unwrap();
        r.inject_persist_failure(true);
        let _ = r
            .apply_mutation(
                base.revision,
                StaticMetadataMutation::AddMember {
                    group_name: "A".into(),
                    symbols: vec![Security::new(moo::Market::Us, "ZZ")],
                },
            )
            .await
            .unwrap();
        r.mark_metadata_stale().await.unwrap();
        r.clear_refresh_cooldown().await;
        assert!(r.is_stale().await);
        assert!(!r.persistence_health().await.healthy);
    }

    // H10 — restart from older L2: new daemon hydrates N, healthy, and the
    // N+1 runtime-only state is explicitly not durable.
    #[tokio::test]
    async fn h10_restart_from_older_l2() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x");
        let r1 = repo(mock.clone(), &path);
        let base = r1.get_snapshot().await.unwrap(); // persist rev 1
        r1.inject_persist_failure(true);
        let _ = r1
            .apply_mutation(
                base.revision,
                StaticMetadataMutation::AddMember {
                    group_name: "A".into(),
                    symbols: vec![Security::new(moo::Market::Us, "ZZ")],
                },
            )
            .await
            .unwrap(); // runtime rev 2, L2 stays rev 1
        assert_eq!(r1.persistence_health().await.runtime_revision, 2);
        let r2 = repo(mock.clone(), &path);
        // get_snapshot hydrates L2 rev 1 before reading health.
        let snap = r2.get_snapshot().await.unwrap();
        let h = r2.persistence_health().await;
        assert_eq!(snap.revision, 1, "runtime-only rev 2 was not durable");
        assert_eq!(h.runtime_revision, 1);
        assert_eq!(h.persisted_revision, Some(1));
        assert!(h.healthy, "healthy for what is actually persisted");
        assert_eq!(mock.groups.load(Ordering::Relaxed), 1, "no OpenD read");
    }

    // H12 — no automatic OpenD recovery on a persist-failed state.
    #[tokio::test]
    async fn h12_no_automatic_opend_recovery() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let r = repo(mock.clone(), &dir.path().join("x"));
        let base = r.get_snapshot().await.unwrap();
        r.inject_persist_failure(true);
        let _ = r
            .apply_mutation(
                base.revision,
                StaticMetadataMutation::AddMember {
                    group_name: "A".into(),
                    symbols: vec![Security::new(moo::Market::Us, "ZZ")],
                },
            )
            .await
            .unwrap();
        let reads_before = mock.groups.load(Ordering::Relaxed);
        // Query status/health and re-read the business snapshot repeatedly.
        for _ in 0..10 {
            let _ = r.persistence_health().await;
            let _ = r.get_snapshot().await.unwrap();
        }
        assert_eq!(mock.groups.load(Ordering::Relaxed), reads_before);
    }

    // T1 — default scope canonicalizes/serializes to the string "default".
    #[test]
    fn t1_default_scope_canonical() {
        let s = StaticMetadataScope::default_profile();
        assert_eq!(s.as_str(), "default");
        assert_eq!(serde_json::to_string(&s).unwrap(), "\"default\"");
        assert_eq!(
            StaticMetadataScope::parse("").unwrap_err(),
            "static metadata scope must not be empty"
        );
    }

    // T2+T3 — existing/new L2 stays `"scope":"default"`; hydration works with
    // zero OpenD reads; persisted JSON is byte-compatible with the old form.
    #[tokio::test]
    async fn t3_default_scope_l2_round_trip() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x");
        // Cold bootstrap with the typed default scope persists L2 (rev 1).
        let r1 = default_repo(mock.clone(), &path);
        let snap = r1.get_snapshot().await.unwrap();
        assert_eq!(snap.scope(), &StaticMetadataScope::default_profile());
        assert_eq!(mock.groups.load(Ordering::Relaxed), 1);

        // The on-disk representation is the plain string "default", matching
        // the pre-P196 format (no migration).
        let raw = std::fs::read_to_string(&path).unwrap();
        assert!(raw.contains("\"scope\": \"default\""), "{raw}");

        // A fresh default-scope repository hydrates from L2 with zero OpenD reads.
        let r2 = default_repo(mock.clone(), &path);
        let snap2 = r2.get_snapshot().await.unwrap();
        assert_eq!(snap2.revision, snap.revision);
        assert_eq!(snap2.scope(), &StaticMetadataScope::default_profile());
        assert_eq!(
            mock.groups.load(Ordering::Relaxed),
            1,
            "hydration adds no OpenD read"
        );
    }

    // T4 — scope mismatch rejects L2 and follows the existing cold-bootstrap path.
    #[tokio::test]
    async fn t4_scope_mismatch_rejects_and_bootstraps() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x");
        let r1 = default_repo(mock.clone(), &path);
        let _ = r1.get_snapshot().await.unwrap(); // L2 now has scope default, rev 1
        assert_eq!(mock.groups.load(Ordering::Relaxed), 1);
        // A different-scope repository must NOT hydrate the default L2.
        let r2 = repo(mock.clone(), &path); // scope-a
        let snap = r2.get_snapshot().await.unwrap();
        assert_eq!(snap.scope(), &scope("scope-a"));
        assert_eq!(
            mock.groups.load(Ordering::Relaxed),
            2,
            "mismatch forces a cold bootstrap with one extra read"
        );
    }

    // T6 — cold bootstrap produces a snapshot with the typed default scope.
    #[tokio::test]
    async fn t6_cold_bootstrap_preserves_scope() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let r = default_repo(mock.clone(), &dir.path().join("x"));
        let snap = r.get_snapshot().await.unwrap();
        assert_eq!(snap.scope(), &StaticMetadataScope::default_profile());
        assert_eq!(mock.groups.load(Ordering::Relaxed), 1); // theoretical minimum
    }

    // T7 — explicit refresh preserves the typed scope.
    #[tokio::test]
    async fn t7_refresh_preserves_scope() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let r = default_repo(mock.clone(), &dir.path().join("x"));
        let base = r.get_snapshot().await.unwrap();
        r.clear_refresh_cooldown().await;
        let res = r.refresh_static_metadata().await;
        assert!(matches!(res.outcome, StaticMetadataRefreshOutcome::Success));
        let after = r.get_snapshot().await.unwrap();
        assert_eq!(after.scope(), &StaticMetadataScope::default_profile());
        assert_eq!(after.revision, base.revision + 1);
    }

    // T8 — mutation reconcile preserves the typed scope.
    #[tokio::test]
    async fn t8_mutation_preserves_scope() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let r = default_repo(mock.clone(), &dir.path().join("x"));
        let base = r.get_snapshot().await.unwrap();
        let res = r
            .apply_mutation(
                base.revision,
                StaticMetadataMutation::AddMember {
                    group_name: "A".into(),
                    symbols: vec![Security::new(moo::Market::Us, "ZZ")],
                },
            )
            .await
            .unwrap();
        assert_eq!(res.scope(), &StaticMetadataScope::default_profile());
        assert_eq!(res.revision, base.revision + 1);
    }

    // T5 — production Repository construction configures the centralized typed
    // default scope (no scattered bare "default" in the production config path).
    #[test]
    fn t5_config_uses_centralized_default_scope() {
        let cfg = crate::daemon::service::StaticMetadataRepositoryConfig::from_persistence_path(
            "/tmp/p196/data/subscriptions.json",
        );
        assert_eq!(cfg.scope, StaticMetadataScope::default_profile());
        assert!(cfg.cache_path.ends_with("static-metadata.json"));
    }

    // S1 — snapshot contains both Custom and System groups with correct type.
    #[tokio::test]
    async fn s1_snapshot_contains_both_group_types() {
        let mock = Arc::new(Mock::default().with_system(&["SYS1", "SYS2"]));
        let dir = tempfile::tempdir().unwrap();
        let r = default_repo(mock, &dir.path().join("x"));
        let snap = r.get_snapshot().await.unwrap();
        let custom: std::collections::HashSet<String> = snap
            .groups
            .iter()
            .filter(|g| g.group_type == WatchlistGroupType::Custom)
            .map(|g| g.name.clone())
            .collect();
        let system: std::collections::HashSet<String> = snap
            .groups
            .iter()
            .filter(|g| g.group_type == WatchlistGroupType::System)
            .map(|g| g.name.clone())
            .collect();
        assert_eq!(custom.len(), 2, "distinct custom: A, B");
        assert_eq!(system.len(), 2, "distinct system: SYS1, SYS2");
        assert!(custom.contains("A") && custom.contains("B"));
        assert!(system.contains("SYS1") && system.contains("SYS2"));
    }

    // S2 — memberships cached for every group of both classes.
    #[tokio::test]
    async fn s2_memberships_for_both_types() {
        let mock = Arc::new(Mock::default().with_system(&["SYS1", "SYS2"]));
        let dir = tempfile::tempdir().unwrap();
        let r = default_repo(mock, &dir.path().join("x"));
        let snap = r.get_snapshot().await.unwrap();
        for group in &snap.groups {
            assert!(
                snap.members_by_group.contains_key(&group.name),
                "missing membership for {}",
                group.name
            );
        }
    }

    // S3 — cold request budget: 1 All group-list + 1 membership per unique group.
    #[tokio::test]
    async fn s3_cold_request_budget() {
        let mock = Arc::new(Mock::default().with_system(&["SYS1", "SYS2"]));
        let dir = tempfile::tempdir().unwrap();
        let r = default_repo(mock.clone(), &dir.path().join("x"));
        let _ = r.get_snapshot().await.unwrap();
        assert_eq!(
            mock.groups.load(Ordering::Relaxed),
            1,
            "one All group-list call"
        );
        let members = mock.members.lock().unwrap();
        assert_eq!(members.len(), 4, "one membership per unique cached group");
        for (name, count) in members.iter() {
            assert_eq!(count.load(Ordering::Relaxed), 1, "dup membership: {name}");
        }
    }

    // S4 — old schema-1 Custom-only L2 is NOT treated as complete; one cold
    // bootstrap builds and persists a new complete schema-2 full-group L2.
    #[tokio::test]
    async fn s4_old_custom_only_l2_migrates() {
        let mock = Arc::new(Mock::default().with_system(&["SYS1"]));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x");
        let old = StaticMetadataSnapshot {
            schema_version: 1,
            scope: StaticMetadataScope::default_profile(),
            revision: 1,
            created_at: "0".into(),
            refreshed_at: "0".into(),
            source: StaticMetadataSource::PersistentCache,
            groups: vec![group("A")],
            members_by_group: HashMap::from([(
                "A".to_string(),
                GetWatchlistSecuritiesResult {
                    group_name: moo::WatchlistGroupName::new("A").unwrap(),
                    securities: vec![item("A")],
                },
            )]),
        };
        old.persist_atomic(&path).unwrap();
        let r = default_repo(mock.clone(), &path);
        let snap = r.get_snapshot().await.unwrap();
        assert_eq!(snap.schema_version, STATIC_METADATA_SCHEMA_VERSION);
        assert!(
            snap.groups
                .iter()
                .any(|g| g.group_type == WatchlistGroupType::System),
            "system groups bootstrapped after migration"
        );
        assert_eq!(
            mock.groups.load(Ordering::Relaxed),
            1,
            "one cold bootstrap read"
        );
        let reloaded =
            StaticMetadataSnapshot::load(&path, &StaticMetadataScope::default_profile()).unwrap();
        assert_eq!(reloaded.schema_version, STATIC_METADATA_SCHEMA_VERSION);
        assert!(reloaded
            .groups
            .iter()
            .any(|g| g.group_type == WatchlistGroupType::System));
    }

    // S5 — warm restart of a full-group L2 performs zero static OpenD READ.
    #[tokio::test]
    async fn s5_warm_restart_full_group_l2_zero_read() {
        let mock = Arc::new(Mock::default().with_system(&["SYS1"]));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x");
        let r1 = default_repo(mock.clone(), &path);
        let _ = r1.get_snapshot().await.unwrap();
        assert_eq!(mock.groups.load(Ordering::Relaxed), 1);
        let r2 = default_repo(mock.clone(), &path);
        let snap = r2.get_snapshot().await.unwrap();
        assert_eq!(
            mock.groups.load(Ordering::Relaxed),
            1,
            "zero static READ on warm restart"
        );
        assert!(snap
            .groups
            .iter()
            .any(|g| g.group_type == WatchlistGroupType::Custom));
        assert!(snap
            .groups
            .iter()
            .any(|g| g.group_type == WatchlistGroupType::System));
    }

    // S6 — full refresh updates both classes with a single revision increment
    // and the L2 matches the new snapshot.
    #[tokio::test]
    async fn s6_full_refresh_single_revision() {
        let mock = Arc::new(Mock::default().with_system(&["SYS1", "SYS2"]));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x");
        let r = default_repo(mock.clone(), &path);
        let base = r.get_snapshot().await.unwrap();
        r.clear_refresh_cooldown().await;
        let res = r.refresh_static_metadata().await;
        assert!(matches!(res.outcome, StaticMetadataRefreshOutcome::Success));
        assert_eq!(res.revision, base.revision + 1, "one revision increment");
        let after = r.get_snapshot().await.unwrap();
        assert_eq!(after.revision, base.revision + 1);
        assert!(after
            .groups
            .iter()
            .any(|g| g.group_type == WatchlistGroupType::System));
        assert!(after
            .groups
            .iter()
            .any(|g| g.group_type == WatchlistGroupType::Custom));
        let l2 =
            StaticMetadataSnapshot::load(&path, &StaticMetadataScope::default_profile()).unwrap();
        assert_eq!(l2.revision, after.revision, "L2 matches refreshed snapshot");
    }

    // S7 — a System group is served from the Repository snapshot with zero OpenD
    // static reads after hydration.
    #[tokio::test]
    async fn s7_system_group_read_zero_read() {
        let mock = Arc::new(Mock::default().with_system(&["SYS1", "SYS2"]));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x");
        let r1 = default_repo(mock.clone(), &path);
        let _ = r1.get_snapshot().await.unwrap();
        let reads_before = mock.groups.load(Ordering::Relaxed);
        let r2 = default_repo(mock.clone(), &path);
        let snap = r2.get_snapshot().await.unwrap();
        let sys = snap
            .groups
            .iter()
            .find(|g| g.group_type == WatchlistGroupType::System && g.name == "SYS1")
            .unwrap()
            .clone();
        let members = snap.members_by_group.get(&sys.name).unwrap();
        assert!(!members.securities.is_empty());
        assert_eq!(
            mock.groups.load(Ordering::Relaxed),
            reads_before,
            "no OpenD read"
        );
    }

    // S8 — unsupported mutation against a System group is rejected with a
    // clear read-only error, no reconcile, no OpenD read fallback.
    #[tokio::test]
    async fn s8_system_mutation_rejected() {
        let mock = Arc::new(Mock::default().with_system(&["SYS1"]));
        let dir = tempfile::tempdir().unwrap();
        let r = default_repo(mock.clone(), &dir.path().join("x"));
        let base = r.get_snapshot().await.unwrap();
        let reads_before = mock.groups.load(Ordering::Relaxed);
        let err = r
            .apply_mutation(
                base.revision,
                StaticMetadataMutation::AddMember {
                    group_name: "SYS1".into(),
                    symbols: vec![Security::new(moo::Market::Us, "X")],
                },
            )
            .await
            .unwrap_err();
        let text = format!("{err:?}");
        assert!(text.contains("read-only"), "{text}");
        assert_eq!(
            mock.groups.load(Ordering::Relaxed),
            reads_before,
            "no OpenD read"
        );
        let still = r.get_snapshot().await.unwrap();
        assert_eq!(still.revision, base.revision, "no reconcile");
        assert!(!still.members_by_group["SYS1"]
            .securities
            .iter()
            .any(|i| i.security.code == "X"));
    }

    // S9 — Custom mutation reconcile remains correct with a System group present.
    #[tokio::test]
    async fn s9_custom_mutation_ignores_system() {
        let mock = Arc::new(Mock::default().with_system(&["SYS1"]));
        let dir = tempfile::tempdir().unwrap();
        let r = default_repo(mock, &dir.path().join("x"));
        let base = r.get_snapshot().await.unwrap();
        let res = r
            .apply_mutation(
                base.revision,
                StaticMetadataMutation::AddMember {
                    group_name: "A".into(),
                    symbols: vec![Security::new(moo::Market::Us, "ZZ")],
                },
            )
            .await
            .unwrap();
        assert_eq!(res.revision, base.revision + 1);
        assert!(res.members_by_group["A"]
            .securities
            .iter()
            .any(|i| i.security.code == "ZZ"));
    }

    // S12 — full (Custom+System) snapshot remains readable while stale.
    #[tokio::test]
    async fn s12_stale_full_snapshot_readable() {
        let mock = Arc::new(Mock::default().with_system(&["SYS1"]));
        let dir = tempfile::tempdir().unwrap();
        let r = default_repo(mock.clone(), &dir.path().join("x"));
        let snap = r.get_snapshot().await.unwrap();
        let reads_before = mock.groups.load(Ordering::Relaxed);
        r.mark_metadata_stale().await.unwrap();
        assert!(r.is_stale().await);
        let still = r.get_snapshot().await.unwrap();
        assert_eq!(still.revision, snap.revision);
        assert!(still
            .groups
            .iter()
            .any(|g| g.group_type == WatchlistGroupType::System));
        assert_eq!(
            mock.groups.load(Ordering::Relaxed),
            reads_before,
            "last-good served"
        );
    }

    // S13 — persist-failure health remains correct for a full Custom+System snapshot.
    #[tokio::test]
    async fn s13_persist_failure_full_snapshot() {
        let mock = Arc::new(Mock::default().with_system(&["SYS1"]));
        let dir = tempfile::tempdir().unwrap();
        let r = default_repo(mock.clone(), &dir.path().join("x"));
        let base = r.get_snapshot().await.unwrap();
        r.inject_persist_failure(true);
        let res = r
            .apply_mutation(
                base.revision,
                StaticMetadataMutation::AddMember {
                    group_name: "A".into(),
                    symbols: vec![Security::new(moo::Market::Us, "ZZ")],
                },
            )
            .await
            .unwrap();
        let h = r.persistence_health().await;
        assert_eq!(h.runtime_revision, res.revision);
        assert_eq!(h.persisted_revision, Some(base.revision));
        assert!(!h.healthy);
        // Full snapshot still authoritative in L1.
        let after = r.get_snapshot().await.unwrap();
        assert!(after
            .groups
            .iter()
            .any(|g| g.group_type == WatchlistGroupType::System));
    }

    // M10 — concurrent/sequential mutation safety: a stale base revision is
    // rejected (never silently overwrites a newer revision).
    #[tokio::test]
    async fn m10_stale_base_reconcile_rejected() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let r = repo(mock.clone(), &dir.path().join("x"));
        let base = r.get_snapshot().await.unwrap();
        let rev0 = base.revision;
        let _ = r
            .apply_mutation(
                base.revision,
                StaticMetadataMutation::AddMember {
                    group_name: "A".into(),
                    symbols: vec![Security::new(moo::Market::Us, "ZZ")],
                },
            )
            .await
            .unwrap();
        // A second reconcile against the stale rev0 is explicitly rejected.
        assert!(r
            .apply_mutation(
                rev0,
                StaticMetadataMutation::AddMember {
                    group_name: "A".into(),
                    symbols: vec![Security::new(moo::Market::Us, "WW")],
                },
            )
            .await
            .is_err());
        // And the newer revision is preserved.
        let l1 = r.get_snapshot().await.unwrap();
        assert_eq!(l1.revision, rev0 + 1);
    }

    // R1 — successful refresh installs rev N+1 in L1 and L2.
    #[tokio::test]
    async fn r1_successful_refresh() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let r = repo(mock.clone(), &dir.path().join("x"));
        let base = r.get_snapshot().await.unwrap();
        let rev0 = base.revision;
        let res = r.refresh_static_metadata().await;
        assert!(matches!(res.outcome, StaticMetadataRefreshOutcome::Success));
        assert_eq!(res.revision, rev0 + 1);
        assert!(res.refresh_required_cleared);
        let l1 = r.get_snapshot().await.unwrap();
        assert_eq!(l1.revision, rev0 + 1);
        let l2 = StaticMetadataSnapshot::load(&dir.path().join("x"), &scope("scope-a")).unwrap();
        assert_eq!(l2.revision, rev0 + 1);
    }

    // R2 — refresh failure keeps the last good snapshot, no retry.
    #[tokio::test]
    async fn r2_refresh_failure_keeps_last_good() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let r = repo(mock.clone(), &dir.path().join("x"));
        let base = r.get_snapshot().await.unwrap();
        let rev0 = base.revision;
        mock.fail.store(true, Ordering::Relaxed);
        let res = r.refresh_static_metadata().await;
        assert!(matches!(
            res.outcome,
            StaticMetadataRefreshOutcome::Failed { .. }
        ));
        assert_eq!(res.revision, rev0, "revision unchanged on failure");
        let l1 = r.get_snapshot().await.unwrap();
        assert_eq!(l1.revision, rev0, "last good L1 preserved");
        // L2 unchanged (still rev0 from cold bootstrap).
        let l2 = StaticMetadataSnapshot::load(&dir.path().join("x"), &scope("scope-a")).unwrap();
        assert_eq!(l2.revision, rev0);
    }

    // R3 — FailedNoCache recovers through explicit refresh.
    #[tokio::test]
    async fn r3_failed_no_cache_recovers() {
        let mock = Arc::new(Mock {
            fail: AtomicBool::new(true),
            delay: Duration::ZERO,
            ..Default::default()
        });
        let dir = tempfile::tempdir().unwrap();
        let r = repo(mock.clone(), &dir.path().join("x"));
        assert!(r.get_snapshot().await.is_err());
        // Now the remote becomes available; explicit refresh recovers.
        mock.fail.store(false, Ordering::Relaxed);
        let res = r.refresh_static_metadata().await;
        assert!(matches!(res.outcome, StaticMetadataRefreshOutcome::Success));
        let l1 = r.get_snapshot().await.unwrap();
        assert_eq!(l1.revision, 1);
        let l2 = StaticMetadataSnapshot::load(&dir.path().join("x"), &scope("scope-a")).unwrap();
        assert_eq!(l2.revision, 1);
    }

    // R4 — stale-state (ReadyButRefreshRequired) clears after refresh.
    #[tokio::test]
    async fn r4_stale_state_recovers() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let r = repo(mock.clone(), &dir.path().join("x"));
        let base = r.get_snapshot().await.unwrap();
        let rev0 = base.revision;
        r.mark_metadata_stale().await.unwrap();
        let res = r.refresh_static_metadata().await;
        assert!(matches!(res.outcome, StaticMetadataRefreshOutcome::Success));
        assert!(res.refresh_required_cleared);
        assert!(r.state_is_ready().await, "stale flag cleared -> Ready");
        let l1 = r.get_snapshot().await.unwrap();
        assert_eq!(l1.revision, rev0 + 1);
    }

    // R5 — single-flight: concurrent refreshes collapse to one OpenD transaction.
    #[tokio::test]
    async fn r5_single_flight() {
        let mock = Arc::new(Mock {
            delay: Duration::from_millis(60),
            ..Default::default()
        });
        let dir = tempfile::tempdir().unwrap();
        let r = Arc::new(repo(mock.clone(), &dir.path().join("x")));
        let _ = r.get_snapshot().await.unwrap();
        let groups_before = mock.groups.load(Ordering::Relaxed);
        let mut handles = Vec::new();
        for _ in 0..5 {
            let r = Arc::clone(&r);
            handles.push(tokio::spawn(
                async move { r.refresh_static_metadata().await },
            ));
        }
        // All tasks are concurrent (spawned); sequential awaits preserve that.
        for h in handles {
            let res = h.await.unwrap();
            assert!(matches!(res.outcome, StaticMetadataRefreshOutcome::Success));
        }
        let groups_after = mock.groups.load(Ordering::Relaxed);
        assert_eq!(
            groups_after - groups_before,
            1,
            "exactly one refresh OpenD transaction for 5 concurrent requests"
        );
    }

    // R6 — cooldown: a second refresh inside cooldown is RateLimited with no OpenD.
    #[tokio::test]
    async fn r6_cooldown_rate_limits() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let r = repo(mock.clone(), &dir.path().join("x"));
        let _ = r.get_snapshot().await.unwrap();
        let groups_before = mock.groups.load(Ordering::Relaxed);
        let first = r.refresh_static_metadata().await;
        assert!(matches!(
            first.outcome,
            StaticMetadataRefreshOutcome::Success
        ));
        let groups_after_first = mock.groups.load(Ordering::Relaxed);
        let second = r.refresh_static_metadata().await;
        assert!(matches!(
            second.outcome,
            StaticMetadataRefreshOutcome::RateLimited { .. }
        ));
        assert_eq!(
            mock.groups.load(Ordering::Relaxed),
            groups_after_first,
            "cooldown must reject without additional OpenD traffic"
        );
        let _ = groups_before;
    }

    // R7 — in-flight beats cooldown: a waiter joins the active refresh, not RateLimited.
    #[tokio::test]
    async fn r7_in_flight_beats_cooldown() {
        let mock = Arc::new(Mock {
            delay: Duration::from_millis(120),
            ..Default::default()
        });
        let dir = tempfile::tempdir().unwrap();
        let r = Arc::new(repo(mock.clone(), &dir.path().join("x")));
        let _ = r.get_snapshot().await.unwrap();
        let groups_before = mock.groups.load(Ordering::Relaxed);
        let r1 = Arc::clone(&r);
        let a = tokio::spawn(async move { r1.refresh_static_metadata().await });
        // While A is still in-flight (delayed fetch), start B.
        let r2 = Arc::clone(&r);
        let b = tokio::spawn(async move { r2.refresh_static_metadata().await });
        let ra = a.await.unwrap();
        let rb = b.await.unwrap();
        assert!(matches!(ra.outcome, StaticMetadataRefreshOutcome::Success));
        assert!(
            matches!(rb.outcome, StaticMetadataRefreshOutcome::Success),
            "joiner must not be RateLimited while a refresh is in flight"
        );
        assert_eq!(mock.groups.load(Ordering::Relaxed) - groups_before, 1);
        // After success, cooldown engages; a later request is RateLimited.
        let r3 = r;
        let third = r3.refresh_static_metadata().await;
        assert!(matches!(
            third.outcome,
            StaticMetadataRefreshOutcome::RateLimited { .. }
        ));
    }

    // R8 — refresh is custom-group scope only.
    #[tokio::test]
    async fn r8_full_group_fetch() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let r = repo(mock.clone(), &dir.path().join("x"));
        let _ = r.get_snapshot().await.unwrap();
        r.clear_refresh_cooldown().await;
        let _ = r.refresh_static_metadata().await;
        let filters = mock.filters.lock().unwrap().clone();
        assert!(!filters.is_empty());
        assert!(
            filters.iter().all(|f| *f == WatchlistGroupTypeFilter::All),
            "full-group fetch must request Custom + System via All: {:?}",
            filters
        );
    }

    // R9 — quota-minimum transaction: 1 group list + 1 membership per unique group.
    #[tokio::test]
    async fn r9_quota_minimum() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let r = repo(mock.clone(), &dir.path().join("x"));
        let _ = r.get_snapshot().await.unwrap();
        r.clear_refresh_cooldown().await;
        let groups_before = mock.groups.load(Ordering::Relaxed);
        let before_total: usize = mock
            .members
            .lock()
            .unwrap()
            .values()
            .map(|c| c.load(Ordering::Relaxed))
            .sum();
        r.clear_refresh_cooldown().await;
        let res = r.refresh_static_metadata().await;
        assert!(matches!(res.outcome, StaticMetadataRefreshOutcome::Success));
        let groups_after = mock.groups.load(Ordering::Relaxed);
        // One fresh group-list request for the refresh.
        assert_eq!(groups_after - groups_before, 1);
        // Membership per unique group (Mock returns A, B, A -> unique {A,B}).
        let after_total: usize = mock
            .members
            .lock()
            .unwrap()
            .values()
            .map(|c| c.load(Ordering::Relaxed))
            .sum();
        assert_eq!(after_total - before_total, 2);
    }

    #[tokio::test]
    async fn gov053_d0_second_mutation_waits_for_persistence_barrier() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let repo = Arc::new(repo(mock, &dir.path().join("x")));
        let initial = repo.get_snapshot().await.unwrap();
        let initial_revision = initial.revision;
        let barrier = Arc::new(PersistenceBarrier::new());
        repo.set_persistence_barrier(barrier.clone());
        let arrived = barrier.arrived.notified();
        let first_repo = Arc::clone(&repo);
        let first = tokio::spawn(async move {
            first_repo
                .apply_mutation(
                    initial_revision,
                    StaticMetadataMutation::AddMember {
                        group_name: "A".into(),
                        symbols: vec![Security::new(moo::Market::Us, "FIRST")],
                    },
                )
                .await
                .unwrap()
        });
        arrived.await;
        let second_repo = Arc::clone(&repo);
        let second = tokio::spawn(async move {
            second_repo
                .apply_mutation(
                    initial.revision + 1,
                    StaticMetadataMutation::AddMember {
                        group_name: "A".into(),
                        symbols: vec![Security::new(moo::Market::Us, "SECOND")],
                    },
                )
                .await
                .unwrap()
        });
        tokio::task::yield_now().await;
        assert!(
            !second.is_finished(),
            "D0 state lock blocks second mutation"
        );
        barrier.release.notify_one();
        first.await.unwrap();
        second.await.unwrap();
        let final_snapshot = repo.get_snapshot().await.unwrap();
        assert_eq!(final_snapshot.revision, initial_revision + 2);
        assert!(membership_codes(&final_snapshot, "A")
            .iter()
            .any(|c| c == "SECOND"));
    }

    // GOV-051: stale attempt is fenced and the same owner refetches once.
    #[tokio::test]
    async fn gov051_stale_refresh_refetches_after_newer_mutation() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let repo = Arc::new(repo(mock.clone(), &dir.path().join("x")));
        let initial = repo.get_snapshot().await.unwrap();
        repo.clear_refresh_cooldown().await;
        let barrier = Arc::new(RefreshFetchBarrier::new());
        repo.set_refresh_fetch_barrier(barrier.clone());
        let fetched = barrier.fetched.notified();
        let refresh_repo = Arc::clone(&repo);
        let refresh = tokio::spawn(async move { refresh_repo.refresh_static_metadata().await });
        fetched.await;
        let mutated = repo
            .apply_mutation(
                initial.revision,
                StaticMetadataMutation::AddMember {
                    group_name: "A".into(),
                    symbols: vec![Security::new(moo::Market::Us, "LOCAL")],
                },
            )
            .await
            .unwrap();
        assert_eq!(mutated.revision, initial.revision + 1);
        assert!(membership_codes(&mutated, "A")
            .iter()
            .any(|code| code == "LOCAL"));
        barrier.resume.notify_one();
        let refresh_result = refresh.await.unwrap();
        assert_eq!(refresh_result.revision, initial.revision + 2);
        assert_eq!(
            mock.groups.load(Ordering::Relaxed),
            3,
            "bootstrap + two refresh fetches"
        );
        let final_snapshot = repo.get_snapshot().await.unwrap();
        assert_eq!(final_snapshot.revision, initial.revision + 2);
        assert!(
            !membership_codes(&final_snapshot, "A")
                .iter()
                .any(|code| code == "LOCAL"),
            "remote refetch may replace local content, but attempt 1 must not commit"
        );
    }

    #[tokio::test]
    async fn gov051_second_conflict_preserves_latest_mutation_and_bounds_fetches() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let repo = Arc::new(repo(mock.clone(), &dir.path().join("x")));
        let initial = repo.get_snapshot().await.unwrap();
        repo.clear_refresh_cooldown().await;
        let first_barrier = Arc::new(RefreshFetchBarrier::new());
        repo.set_refresh_fetch_barrier(first_barrier.clone());
        let first_fetched = first_barrier.fetched.notified();
        let refresh_repo = Arc::clone(&repo);
        let refresh = tokio::spawn(async move { refresh_repo.refresh_static_metadata().await });
        first_fetched.await;
        let first_mutation = repo
            .apply_mutation(
                initial.revision,
                StaticMetadataMutation::AddMember {
                    group_name: "A".into(),
                    symbols: vec![Security::new(moo::Market::Us, "LOCAL1")],
                },
            )
            .await
            .unwrap();
        let second_barrier = Arc::new(RefreshFetchBarrier::new());
        repo.set_refresh_fetch_barrier(second_barrier.clone());
        first_barrier.resume.notify_one();
        let second_fetched = second_barrier.fetched.notified();
        second_fetched.await;
        let second_mutation = repo
            .apply_mutation(
                first_mutation.revision,
                StaticMetadataMutation::AddMember {
                    group_name: "A".into(),
                    symbols: vec![Security::new(moo::Market::Us, "LOCAL2")],
                },
            )
            .await
            .unwrap();
        second_barrier.resume.notify_one();
        let result = refresh.await.unwrap();
        assert!(matches!(
            result.outcome,
            StaticMetadataRefreshOutcome::Failed { .. }
        ));
        assert_eq!(result.revision, second_mutation.revision);
        assert_eq!(
            mock.groups.load(Ordering::Relaxed),
            3,
            "bootstrap + two refresh fetches"
        );
        let final_snapshot = repo.get_snapshot().await.unwrap();
        assert_eq!(final_snapshot.revision, second_mutation.revision);
        assert!(membership_codes(&final_snapshot, "A")
            .iter()
            .any(|code| code == "LOCAL2"));
    }

    #[tokio::test]
    async fn r10_persist_failure_keeps_fresh_l1() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let r = repo(mock.clone(), &dir.path().join("x"));
        let base = r.get_snapshot().await.unwrap();
        let groups_before = mock.groups.load(Ordering::Relaxed);
        r.inject_persist_failure(true);
        let res = r.refresh_static_metadata().await;
        assert!(matches!(res.outcome, StaticMetadataRefreshOutcome::Success));
        assert_eq!(res.revision, base.revision + 1);
        let l1 = r.get_snapshot().await.unwrap();
        assert_eq!(
            l1.revision,
            base.revision + 1,
            "fresh L1 stays authoritative"
        );
        assert_eq!(
            mock.groups.load(Ordering::Relaxed),
            groups_before + 1,
            "exactly one refresh fetch, no rollback/re-read"
        );
    }

    #[tokio::test]
    async fn gov054_d0_blocking_measurement() {
        let mock = Arc::new(Mock::default());
        let dir = tempfile::tempdir().unwrap();
        let repo = Arc::new(repo(mock, &dir.path().join("blocking.json")));
        let base = repo.get_snapshot().await.unwrap();
        let base_revision = base.revision;
        let barrier = Arc::new(PersistenceBarrier::new());
        repo.set_persistence_barrier(barrier.clone());
        let arrived = barrier.arrived.notified();
        let first_repo = Arc::clone(&repo);
        let first = tokio::spawn(async move {
            first_repo
                .apply_mutation(
                    base_revision,
                    StaticMetadataMutation::AddMember {
                        group_name: "A".into(),
                        symbols: vec![Security::new(moo::Market::Us, "T1")],
                    },
                )
                .await
                .unwrap()
        });
        arrived.await;
        let second_repo = Arc::clone(&repo);
        let second = tokio::spawn(async move {
            second_repo
                .apply_mutation(
                    base_revision + 1,
                    StaticMetadataMutation::AddMember {
                        group_name: "A".into(),
                        symbols: vec![Security::new(moo::Market::Us, "T2")],
                    },
                )
                .await
                .unwrap()
        });
        tokio::task::yield_now().await;
        assert!(!second.is_finished());
        barrier.release.notify_one();
        first.await.unwrap();
        second.await.unwrap();
    }
}

impl OpenDStaticMetadataRepository {
    pub fn new(
        client: Arc<dyn DaemonWatchlistClient>,
        path: PathBuf,
        scope: StaticMetadataScope,
    ) -> Self {
        Self {
            state: Mutex::new(StaticRepositoryState::Empty),
            client,
            path,
            scope,
            refresh_shared: Mutex::new(RefreshSharedState::default()),
            persistence: Mutex::new(StaticMetadataPersistenceHealth::default()),
            // Conservative daemon-side cooldown between user refreshes. The
            // OpenD static window is "Maximum 10 times per 30 seconds"; a
            // refresh uses 1 + N custom membership requests, so a 30s floor is
            // a safe default (configurable via set_refresh_cooldown).
            refresh_cooldown: Duration::from_secs(30),
            #[cfg(test)]
            persist_override: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            #[cfg(test)]
            refresh_fetch_barrier: std::sync::Mutex::new(None),
            #[cfg(test)]
            persistence_barrier: std::sync::Mutex::new(None),
        }
    }
    pub fn path(&self) -> &Path {
        &self.path
    }

    #[cfg(test)]
    pub async fn clear_refresh_cooldown(&self) {
        self.refresh_shared.lock().await.cooldown_until = None;
    }

    #[cfg(test)]
    pub async fn force_cooldown_active(&self) {
        self.refresh_shared.lock().await.cooldown_until =
            Some(Instant::now() + Duration::from_secs(3600));
    }

    #[cfg(test)]
    pub fn inject_persist_failure(&self, enabled: bool) {
        self.persist_override.store(enabled, Ordering::Relaxed);
    }

    #[cfg(test)]
    pub(crate) fn set_refresh_fetch_barrier(&self, barrier: Arc<RefreshFetchBarrier>) {
        *self.refresh_fetch_barrier.lock().unwrap() = Some(barrier);
    }

    #[cfg(test)]
    pub(crate) fn set_persistence_barrier(&self, barrier: Arc<PersistenceBarrier>) {
        *self.persistence_barrier.lock().unwrap() = Some(barrier);
    }

    #[cfg(test)]
    async fn await_persistence_barrier(&self) {
        let barrier = self.persistence_barrier.lock().unwrap().take();
        if let Some(barrier) = barrier {
            barrier.arrived.notify_waiters();
            barrier.release.notified().await;
        }
    }

    #[cfg(test)]
    pub async fn state_is_ready(&self) -> bool {
        matches!(*self.state.lock().await, StaticRepositoryState::Ready(_))
    }
    /// P194: is the repository in `ReadyButRefreshRequired` (last-good served
    /// but external OpenD truth may have diverged)? Pure local read: no lock
    /// is held after returning, and no repository snapshot is cloned.
    pub async fn is_stale(&self) -> bool {
        matches!(
            *self.state.lock().await,
            StaticRepositoryState::ReadyButRefreshRequired(_)
        )
    }

    /// P195 — record the outcome of an L2 persist attempt for the given
    /// authoritative runtime revision. Success clears prior failure state and
    /// advances `last_known_persisted_revision`; failure sets `PersistFailed`
    /// without disturbing L1. May be called while the state lock is held (the
    /// health accessor never holds `persistence` while acquiring `state`).
    async fn apply_persist_result(&self, revision: u64, result: std::io::Result<()>) {
        let mut health = self.persistence.lock().await;
        let was_healthy = health.healthy();
        let now = StaticMetadataSnapshot::now();
        match result {
            Ok(()) => {
                health.last_known_persisted_revision = Some(revision);
                health.last_success_at = Some(now);
                health.last_failure_at = None;
                health.failure_kind = None;
                if !was_healthy {
                    tracing::info!(
                        target = "static_cache",
                        stage = "STATIC_METADATA_PERSIST_RECOVERED",
                        revision,
                        "STATIC_METADATA_PERSIST_RECOVERED"
                    );
                }
                tracing::info!(
                    target = "static_cache",
                    stage = "STATIC_METADATA_PERSIST_SUCCESS",
                    revision,
                    "STATIC_METADATA_PERSIST_SUCCESS"
                );
            }
            Err(error) => {
                health.last_failure_at = Some(now);
                health.failure_kind = Some(classify_persist_error(&error));
                tracing::warn!(
                    target = "static_cache",
                    stage = "STATIC_METADATA_PERSIST_FAILURE",
                    runtime_revision = revision,
                    persisted_revision = ?health.last_known_persisted_revision,
                    kind = ?health.failure_kind.map(|k| k.as_str()),
                    error = %error,
                    "STATIC_METADATA_PERSIST_FAILURE"
                );
            }
        }
    }

    /// P195 — L2 hydration at startup: the loaded snapshot is healthy and its
    /// revision is both the runtime and the last known persisted revision.
    async fn mark_hydrated(&self, revision: u64) {
        let mut health = self.persistence.lock().await;
        health.last_known_persisted_revision = Some(revision);
        health.last_success_at = None; // unknown when the snapshot was written
        health.last_failure_at = None;
        health.failure_kind = None;
    }

    /// P195 — non-blocking health snapshot for daemon status. Never reads L2
    /// from disk and never touches OpenD. Lock order: `persistence` is dropped
    /// before `state` is read, so no deadlock with persist-site recorders.
    pub async fn persistence_health(&self) -> PersistenceHealthSnapshot {
        let health = { self.persistence.lock().await.clone() };
        let runtime_revision = self.current_revision().await;
        PersistenceHealthSnapshot {
            healthy: health.healthy(),
            runtime_revision,
            persisted_revision: health.last_known_persisted_revision,
            last_success_at: health.last_success_at,
            last_failure_at: health.last_failure_at,
            failure_kind: health.failure_kind.map(|k| k.as_str().to_string()),
        }
    }

    pub async fn get_snapshot(&self) -> Result<Arc<StaticMetadataSnapshot>, MooError> {
        loop {
            let owner = {
                let mut state = self.state.lock().await;
                match &*state {
                    StaticRepositoryState::Ready(snapshot)
                    | StaticRepositoryState::ReadyButRefreshRequired(snapshot) => {
                        tracing::debug!(
                            target = "static_cache",
                            stage = "STATIC_REPO_L1_HIT",
                            "STATIC_REPO_L1_HIT"
                        );
                        return Ok(snapshot.clone());
                    }
                    StaticRepositoryState::Loading(waiter) => Some((false, waiter.clone())),
                    StaticRepositoryState::FailedNoCache(error) => {
                        return Err(MooError::Internal(error.clone()))
                    }
                    StaticRepositoryState::Empty => {
                        if let Some(snapshot) =
                            StaticMetadataSnapshot::load(&self.path, &self.scope)
                        {
                            let snapshot = Arc::new(snapshot);
                            tracing::info!(
                                target = "static_cache",
                                stage = "STATIC_REPO_L2_HIT",
                                revision = snapshot.revision,
                                "STATIC_REPO_L2_HIT"
                            );
                            // P195: hydration initializes persistence health
                            // Healthy with matching runtime/persisted revision.
                            self.mark_hydrated(snapshot.revision).await;
                            *state = StaticRepositoryState::Ready(snapshot.clone());
                            return Ok(snapshot);
                        }
                        let notify = Arc::new(Notify::new());
                        *state = StaticRepositoryState::Loading(notify.clone());
                        Some((true, notify))
                    }
                }
            };
            let (is_owner, waiter) = owner.expect("repository state branch");
            if !is_owner {
                waiter.notified().await;
                continue;
            }
            tracing::info!(
                target = "static_cache",
                stage = "STATIC_REPO_COLD_OWNER",
                "STATIC_REPO_COLD_OWNER"
            );
            let result = self.cold_bootstrap().await;
            let mut state = self.state.lock().await;
            let notify = match &*state {
                StaticRepositoryState::Loading(n) => n.clone(),
                _ => Arc::new(Notify::new()),
            };
            match result {
                Ok(snapshot) => {
                    let snapshot = Arc::new(snapshot);
                    #[cfg(test)]
                    self.await_persistence_barrier().await;
                    #[cfg(test)]
                    let persist_result = if self.persist_override.load(Ordering::Relaxed) {
                        Err(std::io::Error::other("injected persist failure"))
                    } else {
                        snapshot.persist_atomic(&self.path)
                    };
                    #[cfg(not(test))]
                    let persist_result = snapshot.persist_atomic(&self.path);
                    self.apply_persist_result(snapshot.revision, persist_result)
                        .await;
                    *state = StaticRepositoryState::Ready(snapshot.clone());
                    notify.notify_waiters();
                    tracing::info!(
                        target = "static_cache",
                        stage = "STATIC_REPO_READY",
                        revision = snapshot.revision,
                        "STATIC_REPO_READY"
                    );
                    return Ok(snapshot);
                }
                Err(error) => {
                    *state = StaticRepositoryState::FailedNoCache(error.to_string());
                    notify.notify_waiters();
                    tracing::warn!(target="static_cache", stage="STATIC_REPO_FAILED", error=%error, "STATIC_REPO_FAILED");
                    return Err(error);
                }
            }
        }
    }
    /// One quota-efficient fresh custom-group static metadata transaction.
    /// Returns a base snapshot (revision 0); callers set the revision.
    async fn fetch_group_metadata(&self) -> Result<StaticMetadataSnapshot, MooError> {
        tracing::info!(
            target = "static_cache",
            stage = "STATIC_REPO_FETCH_BEGIN",
            "STATIC_REPO_FETCH_BEGIN"
        );
        // P196A: `All` returns both Custom and System quasi-static groups in one
        // group-list call; one membership call is then issued per unique group.
        let all = self
            .client
            .get_user_security_groups_by_type(WatchlistGroupTypeFilter::All)
            .await?;
        // Cache only Custom + System groups. Exclude the special All/Unknown
        // aggregate types, which are not per-group quasi-static metadata.
        let groups: Vec<_> = all
            .into_iter()
            .filter(|g| {
                matches!(
                    g.group_type,
                    WatchlistGroupType::Custom | WatchlistGroupType::System
                )
            })
            .collect();
        let mut members_by_group = HashMap::new();
        let mut seen = std::collections::HashSet::new();
        for group in &groups {
            if !seen.insert(group.name.clone()) {
                continue;
            }
            let items = self.client.get_user_securities(&group.name).await?;
            members_by_group.insert(
                group.name.clone(),
                GetWatchlistSecuritiesResult {
                    group_name: moo::WatchlistGroupName::new(group.name.clone())
                        .map_err(|e| MooError::InvalidConfig(e.to_string()))?,
                    securities: items,
                },
            );
        }
        let now = StaticMetadataSnapshot::now();
        tracing::info!(
            target = "static_cache",
            stage = "OPEND_STATIC_FETCH_ACTUAL",
            groups = groups.len(),
            memberships = members_by_group.len(),
            custom = groups
                .iter()
                .filter(|g| g.group_type == WatchlistGroupType::Custom)
                .count(),
            system = groups
                .iter()
                .filter(|g| g.group_type == WatchlistGroupType::System)
                .count(),
            "OPEND_STATIC_FETCH_ACTUAL"
        );
        Ok(StaticMetadataSnapshot {
            schema_version: STATIC_METADATA_SCHEMA_VERSION,
            scope: self.scope.clone(),
            revision: 0,
            created_at: now.clone(),
            refreshed_at: now,
            source: StaticMetadataSource::OpenDBootstrap,
            groups,
            members_by_group,
        })
    }

    async fn cold_bootstrap(&self) -> Result<StaticMetadataSnapshot, MooError> {
        tracing::info!(
            target = "static_cache",
            stage = "STATIC_REPO_COLD_BOOTSTRAP_BEGIN",
            "STATIC_REPO_COLD_BOOTSTRAP_BEGIN"
        );
        let mut snap = self.fetch_group_metadata().await?;
        snap.revision = 1;
        Ok(snap)
    }

    /// Current L1 revision, or 0 if none is installed.
    async fn current_revision(&self) -> u64 {
        let state = self.state.lock().await;
        match &*state {
            StaticRepositoryState::Ready(s) | StaticRepositoryState::ReadyButRefreshRequired(s) => {
                s.revision
            }
            _ => 0,
        }
    }

    /// Perform the actual OpenD fetch + atomic install (no cooldown/single-flight logic).
    async fn perform_refresh(&self) -> StaticMetadataRefreshResult {
        for attempt in 0..2 {
            let base_revision = self.current_revision().await;
            let candidate = match self.fetch_group_metadata().await {
                Ok(c) => c,
                Err(e) => {
                    tracing::warn!(
                        target = "static_cache",
                        stage = "STATIC_REFRESH_FAILURE",
                        kind = "fetch",
                        "STATIC_REFRESH_FAILURE"
                    );
                    return StaticMetadataRefreshResult {
                        revision: self.current_revision().await,
                        refresh_required_cleared: false,
                        outcome: StaticMetadataRefreshOutcome::Failed {
                            kind: format!("fetch: {e}"),
                        },
                    };
                }
            };
            #[cfg(test)]
            let refresh_fetch_barrier = self.refresh_fetch_barrier.lock().unwrap().take();
            #[cfg(test)]
            if let Some(barrier) = refresh_fetch_barrier {
                barrier.fetched.notify_waiters();
                barrier.resume.notified().await;
            }
            let mut state = self.state.lock().await;
            let (current_revision, old_created_at) = match &*state {
                StaticRepositoryState::Ready(s)
                | StaticRepositoryState::ReadyButRefreshRequired(s) => {
                    (s.revision, Some(s.created_at.clone()))
                }
                _ => (0, None),
            };
            if current_revision != base_revision {
                drop(state);
                if attempt == 0 {
                    continue;
                }
                return StaticMetadataRefreshResult {
                    revision: current_revision,
                    refresh_required_cleared: false,
                    outcome: StaticMetadataRefreshOutcome::Failed {
                        kind: "refresh conflict: canonical revision changed".into(),
                    },
                };
            }
            let mut snap = candidate;
            snap.revision = current_revision + 1;
            if let Some(created_at) = old_created_at {
                snap.created_at = created_at;
            }
            let snap = Arc::new(snap);
            #[cfg(test)]
            self.await_persistence_barrier().await;
            let persist_result = {
                #[cfg(test)]
                let p = if self.persist_override.load(Ordering::Relaxed) {
                    Err(std::io::Error::other("injected persist failure"))
                } else {
                    snap.persist_atomic(&self.path)
                };
                #[cfg(not(test))]
                let p = snap.persist_atomic(&self.path);
                p
            };
            *state = StaticRepositoryState::Ready(snap.clone());
            self.apply_persist_result(snap.revision, persist_result)
                .await;
            tracing::info!(
                target = "static_cache",
                stage = "STATIC_REFRESH_SUCCESS",
                revision = snap.revision,
                attempt,
                "STATIC_REFRESH_SUCCESS"
            );
            return StaticMetadataRefreshResult {
                revision: snap.revision,
                refresh_required_cleared: true,
                outcome: StaticMetadataRefreshOutcome::Success,
            };
        }
        unreachable!("refresh attempts are bounded")
    }

    /// Explicit user-driven static metadata refresh (authored by the TUI via
    /// IPC). Single-flight over concurrent requests, cooldown-guarded, never
    /// automatic. Uses one custom-group quota-minimum transaction.
    pub async fn refresh_static_metadata(&self) -> StaticMetadataRefreshResult {
        let mut shared = self.refresh_shared.lock().await;
        // 1) In-flight already running -> join single-flight.
        if let Some(notify) = shared.in_flight.clone() {
            drop(shared);
            notify.notified().await;
            let shared = self.refresh_shared.lock().await;
            return shared
                .last_result
                .clone()
                .unwrap_or_else(|| StaticMetadataRefreshResult {
                    revision: 0,
                    refresh_required_cleared: false,
                    outcome: StaticMetadataRefreshOutcome::Failed {
                        kind: "unknown in-flight outcome".into(),
                    },
                });
        }
        // 2) Cooldown active and no refresh running -> RateLimited (no OpenD).
        if let Some(until) = shared.cooldown_until {
            if let Some(remaining) = until.checked_duration_since(Instant::now()) {
                let retry = remaining.as_millis() as u64;
                tracing::info!(
                    target = "static_cache",
                    stage = "STATIC_REFRESH_RATE_LIMITED",
                    retry_after_ms = retry,
                    "STATIC_REFRESH_RATE_LIMITED"
                );
                return StaticMetadataRefreshResult {
                    revision: self.current_revision().await,
                    refresh_required_cleared: false,
                    outcome: StaticMetadataRefreshOutcome::RateLimited {
                        retry_after_ms: retry,
                    },
                };
            }
        }
        // 3) Start a fresh refresh.
        let notify = Arc::new(Notify::new());
        shared.in_flight = Some(notify.clone());
        drop(shared);
        let rev_now = self.current_revision().await;
        tracing::info!(
            target = "static_cache",
            stage = "STATIC_REFRESH_START",
            revision = rev_now,
            "STATIC_REFRESH_START"
        );
        let result = self.perform_refresh().await;
        let mut shared = self.refresh_shared.lock().await;
        shared.in_flight = None;
        if matches!(result.outcome, StaticMetadataRefreshOutcome::Success) {
            shared.cooldown_until = Some(Instant::now() + self.refresh_cooldown);
        }
        shared.last_result = Some(result.clone());
        notify.notify_waiters();
        result
    }

    /// Mark the repository as Ready-but-stale (partial mutation where the final
    /// remote result is not deterministically known). Consumers keep the last
    /// good snapshot; mutation reconcile is refused until an explicit refresh.
    pub async fn mark_metadata_stale(&self) -> Result<(), MooError> {
        let mut state = self.state.lock().await;
        let snapshot = match &*state {
            StaticRepositoryState::Ready(s) => s.clone(),
            _ => return Err(MooError::Internal("no ready metadata to mark stale".into())),
        };
        *state = StaticRepositoryState::ReadyButRefreshRequired(snapshot.clone());
        tracing::warn!(
            target = "static_cache",
            stage = "STATIC_REPO_REFRESH_REQUIRED",
            revision = snapshot.revision,
            "STATIC_REPO_REFRESH_REQUIRED"
        );
        Ok(())
    }

    /// Apply a deterministic mutation reconcile to the Repository.
    ///
    /// Serialized via the state lock. Requires the current L1 revision to equal
    /// `base_revision` (prevents lost updates when another mutation advanced the
    /// repository). On success: builds a new immutable snapshot, increments the
    /// revision exactly once, atomically installs L1, and best-effort persists L2
    /// (a persist failure keeps L1 and is surfaced as a diagnostic only).
    pub async fn apply_mutation(
        &self,
        base_revision: u64,
        mutation: StaticMetadataMutation,
    ) -> Result<Arc<StaticMetadataSnapshot>, MooError> {
        let mut state = self.state.lock().await;
        let current = match &*state {
            StaticRepositoryState::Ready(s) => s.clone(),
            StaticRepositoryState::ReadyButRefreshRequired(_) => {
                return Err(MooError::Internal(
                    "metadata refresh required before mutation reconcile".into(),
                ))
            }
            _ => return Err(MooError::Internal("metadata not ready for mutation".into())),
        };
        // Prevent lost updates: never overwrite a newer revision.
        if current.revision != base_revision {
            return Err(MooError::Internal(format!(
                "metadata reconcile conflict: expected revision {base_revision}, current {}",
                current.revision
            )));
        }
        let mut updated = (*current).clone();
        apply_metadata_mutation(&mut updated, mutation)?;
        updated.revision += 1;
        updated.refreshed_at = StaticMetadataSnapshot::now();
        updated.source = StaticMetadataSource::ManualRefresh;
        let updated = Arc::new(updated);
        #[cfg(test)]
        self.await_persistence_barrier().await;
        #[cfg(test)]
        let persist_result = if self.persist_override.load(Ordering::Relaxed) {
            Err(std::io::Error::other("injected persist failure"))
        } else {
            updated.persist_atomic(&self.path)
        };
        #[cfg(not(test))]
        let persist_result = updated.persist_atomic(&self.path);
        if let Err(error) = &persist_result {
            tracing::warn!(
                target = "static_cache",
                stage = "STATIC_REPO_RECONCILE_PERSIST_FAILED",
                revision = updated.revision,
                error = %error,
                "STATIC_REPO_RECONCILE_PERSIST_FAILED"
            );
        }
        *state = StaticRepositoryState::Ready(updated.clone());
        self.apply_persist_result(updated.revision, persist_result)
            .await;
        tracing::info!(
            target = "static_cache",
            stage = "STATIC_REPO_RECONCILED",
            revision = updated.revision,
            "STATIC_REPO_RECONCILED"
        );
        Ok(updated)
    }
}
