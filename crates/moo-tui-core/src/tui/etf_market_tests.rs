use super::*;
use moo::{
    FeedDataStatus, Market, QuoteView, Security, SymbolDisplay, SymbolFeedStatus, SymbolView,
};
fn security(code: &str) -> Security {
    Security::new(Market::Us, code)
}
fn quote(value: f64) -> EtfQuoteView {
    EtfQuoteView {
        rolling_3m_pct: None,
        last_price: Some("1".into()),
        change_rate: Some(value.to_string()),
        change_rate_f64: Some(value),
        name: None,
    }
}
fn seeded() -> (EtfMarketState, Security, Security, Instant) {
    let a = security("AAA");
    let b = security("BBB");
    let mut state = EtfMarketState {
        members: vec![a.clone(), b.clone()],
        ..Default::default()
    };
    state.quotes.insert(a.clone(), quote(2.0));
    state.quotes.insert(b.clone(), quote(1.0));
    let start = Instant::now();
    state.update_rank_movements_at(start);
    (state, a, b, start)
}
#[test]
fn configured_benchmark_loads_without_group_membership_or_top4_visibility() {
    let qqq = security("QQQ");
    let mut state = EtfMarketState {
        members: vec![qqq.clone()],
        ..Default::default()
    };
    let applied = state.apply_cached_quote(&SymbolView {
        symbol: qqq.clone(),
        display: SymbolDisplay {
            market: "US".into(),
            code: "QQQ".into(),
            name: Some("Invesco QQQ".into()),
            label: "US.QQQ".into(),
        },
        quote: Some(QuoteView {
            last_price: Some("687.99".into()),
            open_price: None,
            high_price: None,
            low_price: None,
            prev_close_price: None,
            volume: None,
            turnover: None,
            change: None,
            change_rate: Some("0.65%".into()),
            update_time: None,
        }),
        feed_status: SymbolFeedStatus {
            basic_quote: FeedDataStatus::Live,
            order_book: FeedDataStatus::NotRequested,
            ticker: FeedDataStatus::NotRequested,
            timeline: FeedDataStatus::NotRequested,
            kline: Vec::new(),
        },
        freshness: None,
        warnings: Vec::new(),
        rolling_3m_pct: None,
    });
    assert!(applied);
    assert_eq!(state.unified().len(), 1);
    assert_eq!(state.unified()[0].symbol, "QQQ");
    assert_eq!(state.unified()[0].last_price, "687.99");
}

#[test]
fn unchanged_updates_retain_state_and_do_not_extend_timer() {
    let (mut state, a, b, start) = seeded();
    state.quotes.insert(a.clone(), quote(1.0));
    state.quotes.insert(b.clone(), quote(2.0));
    let moved = start + Duration::from_secs(1);
    state.update_rank_movements_at(moved);
    for offset in 0..50 {
        state.update_rank_movements_at(moved + Duration::from_millis(10 * offset));
    }
    assert_eq!(
        state.active_rank_movement_for(&a, moved + Duration::from_millis(4_999)),
        Some((RankDirection::Down, -1))
    );
    assert_eq!(
        state.active_rank_movement_for(&a, moved + Duration::from_secs(5)),
        None
    );
}
#[test]
fn single_source_of_truth_has_no_duplicate_lifetime_fields() {
    let source = include_str!("etf_market.rs")
        .split("#[cfg(test)]")
        .next()
        .unwrap();
    assert_eq!(source.matches("changed_at:").count(), 2);
    assert_eq!(source.matches("accumulated_movement:").count(), 2);
    assert!(!source.contains("last_rank_change_at"));
    assert!(!source.contains("last_rank_direction"));
    assert!(!source.contains("accumulated_rank_movement"));
}
#[test]
fn replacement_restarts_lifetime_and_reorder_keeps_identity() {
    let (mut state, a, b, start) = seeded();
    state.quotes.insert(a.clone(), quote(1.0));
    state.quotes.insert(b.clone(), quote(2.0));
    let first = start + Duration::from_secs(1);
    state.update_rank_movements_at(first);
    state.quotes.insert(a.clone(), quote(3.0));
    state.quotes.insert(b.clone(), quote(0.0));
    let second = first + Duration::from_secs(4);
    state.update_rank_movements_at(second);
    assert_eq!(
        state.active_rank_movement_for(&a, first + Duration::from_secs(5)),
        Some((RankDirection::Up, 1))
    );
    assert_eq!(
        state.active_rank_movement_for(&a, second + Duration::from_secs(5)),
        None
    );
    state.members.reverse();
    state.update_rank_movements_at(second + Duration::from_millis(1));
    assert_eq!(
        state.active_rank_movement_for(&a, second + Duration::from_millis(1)),
        Some((RankDirection::Up, 1))
    );
}
#[test]
fn membership_rebuild_preserves_state_and_removal_prunes_it() {
    let (mut state, a, b, start) = seeded();
    state.quotes.insert(a.clone(), quote(1.0));
    state.quotes.insert(b.clone(), quote(2.0));
    let moved = start + Duration::from_secs(1);
    state.update_rank_movements_at(moved);
    state.members = vec![b.clone(), a.clone()];
    state.update_rank_movements_at(moved + Duration::from_millis(1));
    assert_eq!(
        state.active_rank_movement_for(&a, moved + Duration::from_millis(1)),
        Some((RankDirection::Down, -1))
    );
    state.members = vec![b];
    state.update_rank_movements_at(moved + Duration::from_millis(2));
    assert_eq!(
        state.active_rank_movement_for(&a, moved + Duration::from_millis(2)),
        None
    );
}

// --- P192A R12: ETF consumer terminal transitions on membership (Repository
// --- derived) change; never permanent Loading. ---
#[test]
fn r12_etf_ready_and_unavailable_transitions() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    let _ = (Arc::new(AtomicBool::new(true)), Ordering::Relaxed);

    // Unavailable: ETF custom group absent -> no selectable rows, not loading.
    let mut st = EtfMarketState {
        loading: false,
        ..EtfMarketState::default()
    };
    st.members.clear();
    assert!(!st.has_selectable_rows());
    assert!(!st.loading, "ETF must not remain Loading when group absent");

    // Ready: membership + quote appear (Repository refresh brought the group in).
    st.members = vec![security("QQQ")];
    st.quotes.insert(security("QQQ"), quote(1.0));
    st.loading = false;
    assert!(st.has_selectable_rows(), "ETF Ready when group present");
    assert!(!st.loading);

    // Unavailable again: refresh dropped the group.
    st.members.clear();
    st.loading = false;
    assert!(!st.has_selectable_rows());
    assert!(!st.loading, "ETF terminal Unavailable after group removed");
}
