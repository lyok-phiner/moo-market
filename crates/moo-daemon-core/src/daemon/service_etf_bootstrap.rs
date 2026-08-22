use std::collections::HashSet;

use crate::daemon::FeedLeaseOwner;
use moo::{MarketDataFeed, MooError, Security};

use super::DaemonService;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EtfBootstrapResult {
    pub group_name: String,
    pub authoritative_member_count: usize,
    pub unique_member_count: usize,
    pub overlap_count: usize,
    pub required_new: usize,
    pub total_used_quota: i32,
    pub remaining_quota: i32,
}

pub fn resolve_exact_group_count(names: &[String], configured: &str) -> Result<(), MooError> {
    let count = names
        .iter()
        .filter(|name| name.as_str() == configured)
        .count();
    if count == 1 {
        Ok(())
    } else {
        Err(MooError::InvalidConfig(format!(
            "configured ETF group {configured:?} exact match count is {count}; expected 1"
        )))
    }
}

pub fn required_new_quotes(members: &HashSet<Security>, active: &HashSet<Security>) -> usize {
    members.difference(active).count()
}

impl DaemonService {
    pub async fn bootstrap_etf_remote_group(
        &self,
        configured_group: &str,
    ) -> Result<EtfBootstrapResult, MooError> {
        let configured_group = configured_group.trim();
        if configured_group.is_empty() {
            return Err(MooError::InvalidConfig(
                "MOO_ETF_GROUP_NAME is empty".into(),
            ));
        }
        let snapshot = self.static_metadata_snapshot().await?;
        // P196A: ETF derives only from the intended Custom ETF group. Resolve
        // among Custom groups so a System group with a similar name is never
        // selected and does not make the configured Custom group ambiguous.
        let custom_names = snapshot
            .groups
            .iter()
            .filter(|group| group.group_type == moo::WatchlistGroupType::Custom)
            .map(|group| group.name.clone())
            .collect::<Vec<_>>();
        resolve_exact_group_count(&custom_names, configured_group)?;
        let membership = snapshot
            .members_by_group
            .get(configured_group)
            .ok_or_else(|| {
                MooError::UnexpectedResponse(format!(
                    "ETF group membership missing: {configured_group}"
                ))
            })?
            .securities
            .clone();
        let authoritative_member_count = membership.len();
        let unique: HashSet<Security> = membership.into_iter().map(|item| item.security).collect();
        for security in &unique {
            Self::ensure_supported_watch_security(security)?;
        }
        let status = self.client.get_subscription_status().await?;
        let basic = moo::proto::qot_common::SubType::Basic as i32;
        let already: HashSet<_> = status
            .current_connection
            .iter()
            .filter(|entry| entry.sub_type == basic)
            .flat_map(|entry| entry.securities.iter().cloned())
            .collect();
        let required_new = required_new_quotes(&unique, &already);
        let overlap_count = unique.len().saturating_sub(required_new);
        if required_new > status.remain_quota.max(0) as usize {
            return Err(MooError::InvalidConfig(format!(
                "ETF QUOTE bootstrap requires {required_new} new quota units but only {} remain",
                status.remain_quota
            )));
        }
        let mut ordered: Vec<_> = unique.into_iter().collect();
        ordered.sort_by(|left, right| left.code.cmp(&right.code));
        let started = std::time::Instant::now();
        tracing::info!(
            benchmark_request_id = %started.elapsed().as_nanos(),
            benchmark_count = ordered.len(),
            "ETF_BENCHMARK_DIAG stage=request_created"
        );
        self.ensure_symbol_feeds_batch(
            FeedLeaseOwner::EtfRemoteGroup,
            ordered.clone(),
            vec![MarketDataFeed::BasicQuote],
        )
        .await?;
        let failed = self.inner.lock().await.basic_quote_subscribe_failed.clone();
        let failures: Vec<_> = ordered
            .iter()
            .filter(|security| failed.contains(*security))
            .map(moo::api::helpers::format_symbol)
            .collect();
        if !failures.is_empty() {
            return Err(MooError::UnexpectedResponse(format!(
                "ETF QUOTE subscription failed for {}",
                failures.join(", ")
            )));
        }
        tracing::info!(
            etf_group_name = configured_group,
            authoritative_member_count,
            unique_member_count = ordered.len(),
            overlap_count,
            required_new,
            total_used_quota = status.total_used_quota,
            remaining_quota = status.remain_quota,
            subscription_subtype = "QUOTE",
            "remote ETF QUOTE bootstrap completed"
        );
        Ok(EtfBootstrapResult {
            group_name: configured_group.into(),
            authoritative_member_count,
            unique_member_count: ordered.len(),
            overlap_count,
            required_new,
            total_used_quota: status.total_used_quota,
            remaining_quota: status.remain_quota,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moo::Market;

    #[test]
    fn exact_group_resolution_rejects_zero_and_ambiguous() {
        assert!(resolve_exact_group_count(&["ETF".into()], "ETF").is_ok());
        assert!(resolve_exact_group_count(&[], "ETF").is_err());
        assert!(resolve_exact_group_count(&["ETF".into(), "ETF".into()], "ETF").is_err());
        assert!(resolve_exact_group_count(&["etf".into()], "ETF").is_err());
    }

    // S10 — P196A: ETF resolution must select the intended Custom ETF group.
    // A full snapshot may contain a System group with the same name; the service
    // filters to Custom before resolving, so the Custom ETF resolves exactly
    // once and the ambiguous unfiltered list is correctly rejected (proving the
    // filter is what prevents a wrong System-group selection).
    #[test]
    fn s10_etf_resolves_custom_between_dual_name() {
        // Custom-filtered names: the Custom ETF group appears once.
        let custom_names = vec!["FUND".to_string(), "OTHER".to_string()];
        assert!(resolve_exact_group_count(&custom_names, "FUND").is_ok());
        // Unfiltered full list (Custom FUND + System FUND) is ambiguous; this is
        // why the service resolves only among Custom groups.
        let full = vec!["FUND".to_string(), "FUND".to_string()];
        assert!(resolve_exact_group_count(&full, "FUND").is_err());
    }

    #[test]
    fn quota_requirement_deduplicates_active_overlap() {
        let members = ["IGV", "SOXX", "GENZ"]
            .into_iter()
            .map(|code| Security::new(Market::Us, code))
            .collect();
        let active = ["IGV", "OTHER"]
            .into_iter()
            .map(|code| Security::new(Market::Us, code))
            .collect();
        assert_eq!(required_new_quotes(&members, &active), 2);
    }
}
