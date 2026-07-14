use std::{
    collections::HashSet,
    sync::atomic::{AtomicU64, Ordering},
    time::Instant,
};

use crate::{
    MooError, Security, WatchlistGroupTypeFilter, WatchlistModifyOp, WatchlistMoveDirection,
    WatchlistReorderOutcome, WatchlistReorderResult,
};

use super::DaemonService;

static NEXT_TRANSACTION_ID: AtomicU64 = AtomicU64::new(1);
const MAX_RECONCILE_READS: u32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TxnState {
    Preflight,
    RemovingOriginal,
    AddingTarget,
    VerifyingTarget,
    RollingBack,
    VerifyingRollback,
    Succeeded,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

    async fn reorder_configured_custom_group_transaction(
        &self,
        group_name: &str,
        security: Security,
        direction: WatchlistMoveDirection,
    ) -> Result<WatchlistReorderResult, MooError> {
        let _transaction = self.watchlist_reorder_lock.lock().await;
        let transaction_id = NEXT_TRANSACTION_ID.fetch_add(1, Ordering::Relaxed);
        let started = Instant::now();
        let start_generation = self.client.connection_generation().await;
        log_state(transaction_id, TxnState::Preflight, start_generation, 0, 0);
        let groups = self
            .client
            .get_user_security_groups_by_type(WatchlistGroupTypeFilter::All)
            .await?;
        let matching: Vec<_> = groups
            .iter()
            .filter(|group| group.name == group_name)
            .collect();
        if matching.len() != 1 || matching[0].group_type != crate::WatchlistGroupType::Custom {
            return Err(MooError::UnexpectedResponse(
                "watchlist reorder requires one unambiguous custom group".into(),
            ));
        }
        let original = self.read_security_order(group_name).await?;
        let old_index = original
            .iter()
            .position(|item| item == &security)
            .ok_or_else(|| {
                MooError::UnexpectedResponse("selected security is not in group".into())
            })?;
        let new_index = match direction {
            WatchlistMoveDirection::Up => old_index.saturating_sub(1),
            WatchlistMoveDirection::Down => (old_index + 1).min(original.len().saturating_sub(1)),
        };
        if old_index == new_index {
            return Ok(result(
                transaction_id,
                group_name,
                security,
                direction,
                old_index,
                new_index,
                WatchlistReorderOutcome::Succeeded,
                original,
                start_generation,
                1,
                0,
                None,
            ));
        }
        let mut target = original.clone();
        target.swap(old_index, new_index);
        let mut reads = 1;
        let mut writes = 0;
        log_state(
            transaction_id,
            TxnState::RemovingOriginal,
            start_generation,
            reads,
            writes,
        );
        let remove_result = self
            .client
            .modify_user_security(group_name, WatchlistModifyOp::MoveOut, original.clone())
            .await;
        writes += 1;
        if remove_result.is_ok() {
            log_state(
                transaction_id,
                TxnState::AddingTarget,
                start_generation,
                reads,
                writes,
            );
            let mut add_order = target.clone();
            add_order.reverse();
            let _ = self
                .client
                .modify_user_security(group_name, WatchlistModifyOp::Add, add_order)
                .await;
            writes += 1;
        }
        log_state(
            transaction_id,
            TxnState::VerifyingTarget,
            self.client.connection_generation().await,
            reads,
            writes,
        );
        let observed = self.read_with_budget(group_name, &mut reads).await;
        if let Some(order) = observed.as_ref() {
            if classify(order, &original, &target) == RemoteState::ExactTarget {
                let outcome = if start_generation == self.client.connection_generation().await
                    && remove_result.is_ok()
                {
                    WatchlistReorderOutcome::Succeeded
                } else {
                    WatchlistReorderOutcome::SucceededAfterReconnectVerification
                };
                log_final(
                    transaction_id,
                    TxnState::Succeeded,
                    outcome,
                    reads,
                    writes,
                    started,
                );
                return Ok(result(
                    transaction_id,
                    group_name,
                    security,
                    direction,
                    old_index,
                    new_index,
                    outcome,
                    order.clone(),
                    self.client.connection_generation().await,
                    reads,
                    writes,
                    None,
                ));
            }
            if classify(order, &original, &target) == RemoteState::ExactOriginal {
                let outcome = WatchlistReorderOutcome::FailedUnchanged;
                log_final(
                    transaction_id,
                    TxnState::Failed,
                    outcome,
                    reads,
                    writes,
                    started,
                );
                return Ok(result(
                    transaction_id,
                    group_name,
                    security,
                    direction,
                    old_index,
                    new_index,
                    outcome,
                    order.clone(),
                    self.client.connection_generation().await,
                    reads,
                    writes,
                    Some("write_uncertain".into()),
                ));
            }
        }
        self.rollback(
            group_name,
            observed.unwrap_or_default(),
            &original,
            &target,
            transaction_id,
            &mut reads,
            &mut writes,
            started,
            security,
            direction,
            old_index,
            new_index,
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn rollback(
        &self,
        group_name: &str,
        observed: Vec<Security>,
        original: &[Security],
        target: &[Security],
        transaction_id: u64,
        reads: &mut u32,
        writes: &mut u32,
        started: Instant,
        security: Security,
        direction: WatchlistMoveDirection,
        old_index: usize,
        new_index: usize,
    ) -> Result<WatchlistReorderResult, MooError> {
        log_state(
            transaction_id,
            TxnState::RollingBack,
            self.client.connection_generation().await,
            *reads,
            *writes,
        );
        if !observed.is_empty() {
            let _ = self
                .client
                .modify_user_security(group_name, WatchlistModifyOp::MoveOut, observed)
                .await;
            *writes += 1;
        }
        let mut rollback = original.to_vec();
        rollback.reverse();
        let _ = self
            .client
            .modify_user_security(group_name, WatchlistModifyOp::Add, rollback)
            .await;
        *writes += 1;
        log_state(
            transaction_id,
            TxnState::VerifyingRollback,
            self.client.connection_generation().await,
            *reads,
            *writes,
        );
        let confirmed = self.read_with_budget(group_name, reads).await;
        let (outcome, order, error) = match confirmed {
            Some(order) if classify(&order, original, target) == RemoteState::ExactOriginal => (
                WatchlistReorderOutcome::FailedRolledBack,
                order,
                Some("original_restored".into()),
            ),
            Some(order) if classify(&order, original, target) == RemoteState::ExactTarget => (
                WatchlistReorderOutcome::SucceededAfterReconnectVerification,
                order,
                None,
            ),
            Some(order) => (
                WatchlistReorderOutcome::FailedRemoteDiverged,
                order,
                Some("remote_diverged".into()),
            ),
            None => (
                WatchlistReorderOutcome::FailedUnavailable,
                Vec::new(),
                Some("opend_unavailable".into()),
            ),
        };
        log_final(
            transaction_id,
            if matches!(
                outcome,
                WatchlistReorderOutcome::SucceededAfterReconnectVerification
            ) {
                TxnState::Succeeded
            } else {
                TxnState::Failed
            },
            outcome,
            *reads,
            *writes,
            started,
        );
        Ok(result(
            transaction_id,
            group_name,
            security,
            direction,
            old_index,
            new_index,
            outcome,
            order,
            self.client.connection_generation().await,
            *reads,
            *writes,
            error,
        ))
    }

    async fn read_with_budget(&self, group_name: &str, reads: &mut u32) -> Option<Vec<Security>> {
        while *reads < MAX_RECONCILE_READS {
            *reads += 1;
            if let Ok(order) = self.read_security_order(group_name).await {
                return Some(order);
            }
        }
        None
    }
    async fn read_security_order(&self, group_name: &str) -> Result<Vec<Security>, MooError> {
        Ok(self
            .client
            .get_user_securities(group_name)
            .await?
            .into_iter()
            .map(|item| item.security)
            .collect())
    }
}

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
        group_name: crate::WatchlistGroupName::new(group).expect("validated group"),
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
