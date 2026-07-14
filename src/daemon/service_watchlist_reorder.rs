use std::collections::HashSet;

use crate::{
    MooError, Security, WatchlistGroupTypeFilter, WatchlistModifyOp, WatchlistMoveDirection,
    WatchlistReorderResult,
};

use super::DaemonService;

impl DaemonService {
    pub async fn reorder_configured_custom_group(
        &self,
        group_name: &str,
        security: Security,
        direction: WatchlistMoveDirection,
    ) -> Result<WatchlistReorderResult, MooError> {
        let _transaction = self.watchlist_reorder_lock.lock().await;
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
        let original_items = self.client.get_user_securities(group_name).await?;
        let original: Vec<_> = original_items
            .into_iter()
            .map(|item| item.security)
            .collect();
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
            return Ok(WatchlistReorderResult {
                group_name: crate::WatchlistGroupName::new(group_name)?,
                moved_security: security,
                direction,
                old_index,
                new_index,
                confirmed_order: original,
            });
        }
        let mut target = original.clone();
        target.swap(old_index, new_index);
        // OpenD prepends Add lists in reverse input order. Sending the desired
        // canonical order reversed reproduces the exact desired read-back order.
        self.client
            .modify_user_security(group_name, WatchlistModifyOp::MoveOut, original.clone())
            .await?;
        let mut add_order = target.clone();
        add_order.reverse();
        let forward = self
            .client
            .modify_user_security(group_name, WatchlistModifyOp::Add, add_order)
            .await;
        let confirmed = self
            .read_security_order(group_name)
            .await
            .unwrap_or_default();
        if forward.is_ok() && same_order_and_set(&confirmed, &target) {
            tracing::info!(
                group_name,
                old_index,
                new_index,
                member_count = target.len(),
                "watchlist reorder confirmed"
            );
            return Ok(WatchlistReorderResult {
                group_name: crate::WatchlistGroupName::new(group_name)?,
                moved_security: security,
                direction,
                old_index,
                new_index,
                confirmed_order: confirmed,
            });
        }
        let _ = self
            .client
            .modify_user_security(group_name, WatchlistModifyOp::MoveOut, confirmed)
            .await;
        let mut rollback_order = original.clone();
        rollback_order.reverse();
        let _ = self
            .client
            .modify_user_security(group_name, WatchlistModifyOp::Add, rollback_order)
            .await;
        let rolled_back = self
            .read_security_order(group_name)
            .await
            .unwrap_or_default();
        if same_order_and_set(&rolled_back, &original) {
            Err(MooError::UnexpectedResponse(
                "watchlist reorder failed; original order restored".into(),
            ))
        } else {
            Err(MooError::UnexpectedResponse(
                "watchlist remote order diverged".into(),
            ))
        }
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

fn same_order_and_set(left: &[Security], right: &[Security]) -> bool {
    if left != right {
        return false;
    }
    let left_set: HashSet<_> = left.iter().collect();
    let right_set: HashSet<_> = right.iter().collect();
    left_set == right_set && left_set.len() == left.len() && right_set.len() == right.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Market;

    #[test]
    fn exact_order_and_membership_rejects_duplicates_or_reordering() {
        let a = Security::new(Market::Us, "A");
        let b = Security::new(Market::Us, "B");
        assert!(same_order_and_set(
            &[a.clone(), b.clone()],
            &[a.clone(), b.clone()]
        ));
        assert!(!same_order_and_set(
            &[b.clone(), a.clone()],
            &[a.clone(), b.clone()]
        ));
        assert!(!same_order_and_set(&[a.clone(), a.clone()], &[a, b]));
    }
}
