use std::collections::HashSet;

use crate::api::{Market, Security, WatchlistIgnoreReason, WatchlistItem};

pub(super) fn ignore_reason(item: &WatchlistItem) -> Option<WatchlistIgnoreReason> {
    if item.security.code.trim().is_empty() {
        Some(WatchlistIgnoreReason::InvalidSecurity)
    } else if item.security.market != Market::Us {
        Some(WatchlistIgnoreReason::NonUsMarket)
    } else if !item.eligible_for_auto_subscribe {
        Some(WatchlistIgnoreReason::UnsupportedSecurityType)
    } else {
        None
    }
}

pub(super) fn dedup_auto_subscribe(items: &[WatchlistItem]) -> Vec<Security> {
    let mut seen = HashSet::new();
    let mut securities = Vec::new();
    for item in items {
        if ignore_reason(item).is_none() && seen.insert(item.security.clone()) {
            securities.push(item.security.clone());
        }
    }
    securities
}
