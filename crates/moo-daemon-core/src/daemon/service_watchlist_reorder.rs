use std::{
    collections::HashSet,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::Instant,
};

use moo::{
    MooError, Security, WatchlistModifyOp, WatchlistMoveDirection, WatchlistReorderOutcome,
    WatchlistReorderResult,
};

use super::DaemonService;
use crate::daemon::{
    static_metadata::{
        OpenDStaticMetadataRepository, StaticMetadataMutation, StaticMetadataSnapshot,
    },
    DaemonWatchlistClient,
};

static NEXT_TRANSACTION_ID: AtomicU64 = AtomicU64::new(1);

#[cfg(test)]
#[derive(Debug)]
pub(super) struct ReorderReconcileBarrierEvidence {
    pub(super) barrier_id: u64,
}

#[cfg(test)]
pub(super) struct ReorderReconcileTestBarrier {
    pub(super) barrier_id: u64,
    pub(super) entered_tx: tokio::sync::oneshot::Sender<ReorderReconcileBarrierEvidence>,
    pub(super) release_rx: tokio::sync::oneshot::Receiver<()>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TxnState {
    Preflight,
    RemovingOriginal,
    Succeeded,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
enum RemoteState {
    ExactOriginal,
    ExactTarget,
    Empty,
    PartialSubset,
    DuplicateOrMalformed,
    UnexpectedMembership,
    UnexpectedOrder,
}

impl DaemonService {
    pub async fn reorder_configured_custom_group(
        &self,
        group_name: &str,
        security: Security,
        direction: WatchlistMoveDirection,
    ) -> Result<WatchlistReorderResult, MooError> {
        let result = self
            .reorder_configured_custom_group_transaction(group_name, security, direction)
            .await?;
        if !result.confirmed_order.is_empty()
            && !matches!(result.outcome, WatchlistReorderOutcome::FailedUnavailable)
        {
            let current = self.watchlist_membership_publication().await;
            let source = match result.outcome {
                WatchlistReorderOutcome::Succeeded
                | WatchlistReorderOutcome::SucceededAfterReconnectVerification => {
                    crate::daemon::watchlist_version::WatchlistPublicationSource::Reorder
                }
                WatchlistReorderOutcome::FailedRolledBack
                | WatchlistReorderOutcome::FailedUnchanged => {
                    crate::daemon::watchlist_version::WatchlistPublicationSource::Rollback
                }
                WatchlistReorderOutcome::FailedRemoteDiverged => {
                    crate::daemon::watchlist_version::WatchlistPublicationSource::Divergence
                }
                WatchlistReorderOutcome::FailedUnavailable => unreachable!(),
            };
            self.commit_configured_watchlist_membership(
                current.version,
                result.group_name.clone(),
                result.confirmed_order.clone(),
                result
                    .confirmed_connection_generation
                    .unwrap_or(current.connection_generation),
                source,
            )
            .await?;
        }
        Ok(result)
    }

    #[cfg(test)]
    pub(super) fn install_reconcile_barrier(&self, barrier: ReorderReconcileTestBarrier) {
        let mut slot = self.reorder_reconcile_barrier.lock().unwrap();
        assert!(slot.is_none(), "reconcile barrier already installed");
        *slot = Some(barrier);
    }

    async fn reorder_configured_custom_group_transaction(
        &self,
        group_name: &str,
        security: Security,
        direction: WatchlistMoveDirection,
    ) -> Result<WatchlistReorderResult, MooError> {
        // Phase 471 §4.4: per-group serialization. Briefly hold the
        // `watchlist_reorder_locks` map to look up (or create) the
        // per-group lock; release the map before any slow OpenD I/O. The
        // per-group lock is then held for the rest of the transaction to
        // serialize concurrent reorders on the same group, matching the
        // prior global-lock semantics. Reorders on different groups do
        // not block each other.
        let group_lock = {
            let mut map = self.watchlist_reorder_locks.lock().await;
            map.entry(group_name.to_string())
                .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
                .clone()
        };
        let _transaction = group_lock.lock().await;
        let transaction_id = NEXT_TRANSACTION_ID.fetch_add(1, Ordering::Relaxed);
        let started = Instant::now();
        let start_generation = self.client.connection_generation().await;
        log_state(transaction_id, TxnState::Preflight, start_generation, 0, 0);

        // Acquire the daemon-owned repository snapshot exactly once per operation
        // and reuse it for the whole reorder preflight (no OpenD static READ).
        let snapshot = self.static_metadata_snapshot().await?;

        let plan = prepare_reorder(&snapshot, group_name, &security, direction)?;
        let original = plan.original;
        let old_index = plan.old_index;
        let new_index = plan.new_index;
        if let Some(target) = plan.target {
            // Mutation WRITE (remove-all then add in target order). No post-write READ.
            log_state(
                transaction_id,
                TxnState::RemovingOriginal,
                start_generation,
                0,
                0,
            );
            #[cfg(test)]
            let reconcile_barrier = self.reorder_reconcile_barrier.lock().unwrap().take();
            #[cfg(not(test))]
            let reconcile_barrier = None;
            match execute_reorder_writes(
                &self.static_metadata,
                &snapshot,
                self.client.as_ref(),
                group_name,
                &original,
                &target,
                reconcile_barrier,
            )
            .await
            {
                Ok((confirmed_order, writes)) => {
                    // This is the lifecycle generation current at local
                    // confirmation/publication, not a shared generation for
                    // every independent remote write.
                    log_final(
                        transaction_id,
                        TxnState::Succeeded,
                        WatchlistReorderOutcome::Succeeded,
                        0,
                        writes,
                        started,
                    );
                    Ok(result(
                        transaction_id,
                        group_name,
                        security,
                        direction,
                        old_index,
                        new_index,
                        WatchlistReorderOutcome::Succeeded,
                        confirmed_order,
                        self.client.connection_generation().await,
                        0,
                        writes,
                        None,
                    ))
                }
                Err(e) => {
                    log_final(
                        transaction_id,
                        TxnState::Failed,
                        WatchlistReorderOutcome::FailedUnavailable,
                        0,
                        self.transaction_write_count(&e),
                        started,
                    );
                    // P194: a partial remote mutation failure marks the
                    // repository `ReadyButRefreshRequired`. Push status so a
                    // connected TUI shows the persistent stale indicator.
                    if self.static_metadata.is_stale().await {
                        self.broadcast_status().await;
                    }
                    Err(e)
                }
            }
        } else {
            // No movement required.
            log_final(
                transaction_id,
                TxnState::Succeeded,
                WatchlistReorderOutcome::Succeeded,
                0,
                0,
                started,
            );
            Ok(result(
                transaction_id,
                group_name,
                security,
                direction,
                old_index,
                new_index,
                WatchlistReorderOutcome::Succeeded,
                original,
                start_generation,
                0,
                0,
                None,
            ))
        }
    }

    fn transaction_write_count(&self, _err: &MooError) -> u32 {
        1
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
struct ReorderPlan {
    original: Vec<Security>,
    old_index: usize,
    new_index: usize,
    target: Option<Vec<Security>>,
}

/// Pure, I/O-free reorder preflight over an already-acquired metadata snapshot.
fn prepare_reorder(
    snapshot: &crate::daemon::static_metadata::StaticMetadataSnapshot,
    group_name: &str,
    security: &Security,
    direction: WatchlistMoveDirection,
) -> Result<ReorderPlan, MooError> {
    let matching: Vec<_> = snapshot
        .groups
        .iter()
        .filter(|group| group.name == group_name)
        .collect();
    if matching.len() != 1 || matching[0].group_type != moo::WatchlistGroupType::Custom {
        return Err(MooError::UnexpectedResponse(
            "watchlist reorder requires one unambiguous custom group".into(),
        ));
    }
    let original: Vec<Security> = snapshot
        .members_by_group
        .get(group_name)
        .map(|r| {
            r.securities
                .iter()
                .map(|item| item.security.clone())
                .collect()
        })
        .unwrap_or_default();
    let old_index = original
        .iter()
        .position(|item| item == security)
        .ok_or_else(|| MooError::UnexpectedResponse("selected security is not in group".into()))?;
    let new_index = match direction {
        WatchlistMoveDirection::Up => old_index.saturating_sub(1),
        WatchlistMoveDirection::Down => (old_index + 1).min(original.len().saturating_sub(1)),
    };
    let target = if old_index == new_index {
        None
    } else {
        let mut target = original.clone();
        target.swap(old_index, new_index);
        Some(target)
    };
    Ok(ReorderPlan {
        original,
        old_index,
        new_index,
        target,
    })
}

/// Performs the reorder mutation WRITEs (remove-all then add in target order).
/// Returns the confirmed order and the number of writes issued. No reads.
#[cfg(test)]
type ReconcileBarrierArg = Option<ReorderReconcileTestBarrier>;
#[cfg(not(test))]
type ReconcileBarrierArg = Option<()>;

async fn execute_reorder_writes(
    repo: &std::sync::Arc<OpenDStaticMetadataRepository>,
    base: &StaticMetadataSnapshot,
    client: &dyn DaemonWatchlistClient,
    group_name: &str,
    original: &[Security],
    target: &[Security],
    reconcile_barrier: ReconcileBarrierArg,
) -> Result<(Vec<Security>, u32), MooError> {
    // WRITE 1: remove-all original.
    client
        .modify_user_security(group_name, WatchlistModifyOp::MoveOut, original.to_vec())
        .await?;
    let mut add_order = target.to_vec();
    add_order.reverse();
    if let Err(e) = client
        .modify_user_security(group_name, WatchlistModifyOp::Add, add_order)
        .await
    {
        // Partial remote mutation: remove applied, add failed. Final remote
        // state is not deterministically known. Mark metadata stale/refresh
        // required; do not fabricate a target, do not auto-read.
        let _ = repo.mark_metadata_stale().await;
        return Err(MooError::Internal(format!(
            "reorder partial remote failure: remove applied, add failed on {group_name} ({e}); metadata refresh required"
        )));
    }
    // Both WRITEs succeeded: deterministically reconcile the accepted order.
    #[cfg(not(test))]
    let _ = reconcile_barrier;
    #[cfg(test)]
    if let Some(barrier) = reconcile_barrier {
        barrier
            .entered_tx
            .send(ReorderReconcileBarrierEvidence {
                barrier_id: barrier.barrier_id,
            })
            .expect("reconcile barrier receiver dropped");
        barrier
            .release_rx
            .await
            .expect("reconcile barrier release dropped");
    }
    let reconciled = match repo
        .apply_mutation(
            base.revision,
            StaticMetadataMutation::ReorderGroup {
                group_name: group_name.to_string(),
                order: target.to_vec(),
            },
        )
        .await
    {
        Ok(reconciled) => reconciled,
        Err(error) => {
            let _ = repo.mark_metadata_stale().await;
            return Err(error);
        }
    };
    let confirmed: Vec<Security> = reconciled
        .members_by_group
        .get(group_name)
        .map(|r| r.securities.iter().map(|i| i.security.clone()).collect())
        .unwrap_or_else(|| target.to_vec());
    Ok((confirmed, 2))
}

#[allow(dead_code)]
fn classify(actual: &[Security], original: &[Security], target: &[Security]) -> RemoteState {
    if exact(actual, original) {
        return RemoteState::ExactOriginal;
    }
    if exact(actual, target) {
        return RemoteState::ExactTarget;
    }
    if actual.is_empty() {
        return RemoteState::Empty;
    }
    let set: HashSet<_> = actual.iter().collect();
    if set.len() != actual.len() {
        return RemoteState::DuplicateOrMalformed;
    }
    let expected: HashSet<_> = original.iter().collect();
    if set == expected {
        return RemoteState::UnexpectedOrder;
    }
    if set.is_subset(&expected) {
        RemoteState::PartialSubset
    } else {
        RemoteState::UnexpectedMembership
    }
}
#[allow(dead_code)]
fn exact(left: &[Security], right: &[Security]) -> bool {
    left == right && left.iter().collect::<HashSet<_>>().len() == left.len()
}
#[allow(clippy::too_many_arguments)]
fn result(
    id: u64,
    group: &str,
    moved: Security,
    direction: WatchlistMoveDirection,
    old: usize,
    new: usize,
    outcome: WatchlistReorderOutcome,
    order: Vec<Security>,
    generation: Option<u64>,
    reads: u32,
    writes: u32,
    error: Option<String>,
) -> WatchlistReorderResult {
    WatchlistReorderResult {
        transaction_id: id,
        group_name: moo::WatchlistGroupName::new(group).expect("validated group"),
        moved_security: moved,
        direction,
        old_index: old,
        new_index: new,
        outcome,
        confirmed_order: order,
        confirmed_connection_generation: generation,
        read_request_count: reads,
        write_request_count: writes,
        error_category: error,
    }
}
fn log_state(id: u64, state: TxnState, generation: Option<u64>, reads: u32, writes: u32) {
    tracing::info!(
        transaction_id = id,
        ?state,
        ?generation,
        reads,
        writes,
        "watchlist reorder transaction state"
    );
}
fn log_final(
    id: u64,
    state: TxnState,
    outcome: WatchlistReorderOutcome,
    reads: u32,
    writes: u32,
    started: Instant,
) {
    tracing::info!(
        transaction_id = id,
        ?state,
        ?outcome,
        reads,
        writes,
        duration_ms = started.elapsed().as_millis(),
        "watchlist reorder transaction completed"
    );
}

#[cfg(test)]
#[path = "service_watchlist_reorder_tests.rs"]
mod tests;
