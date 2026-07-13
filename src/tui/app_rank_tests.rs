use std::time::Instant;

use super::{app_test_fixtures::membership_result, App, MainPanelFocus, PeriodRankPanelState};
use crate::{
    tui::{input::Action, ipc::TuiIpcClient},
    Market, PeriodRankEntry, PeriodRankResult, Security,
};

fn result(all_count: u32, entries: &[(Market, &str, u32)]) -> PeriodRankResult {
    PeriodRankResult {
        all_count,
        entries: entries
            .iter()
            .map(|(market, code, rank)| PeriodRankEntry {
                rank: *rank,
                security: Security::new(market.clone(), *code),
                name: String::new(),
                current_price: 1.0,
                change_ratio: 1.0,
            })
            .collect(),
    }
}
fn app() -> App {
    App::new(TuiIpcClient::new("/tmp/phase300-test.sock"))
}

#[test]
fn rank_selection_follows_security_across_reorder() {
    let mut app = app();
    app.commit_period_rank_success(
        result(2, &[(Market::Us, "A", 1), (Market::Us, "B", 2)]),
        Instant::now(),
    );
    app.move_rank_selection_next();
    app.commit_period_rank_success(
        result(2, &[(Market::Us, "B", 1), (Market::Us, "A", 2)]),
        Instant::now(),
    );
    assert_eq!(app.period_rank_selected(), Some(0));
    assert_eq!(app.selected_rank_security().unwrap().code, "B");
}

#[test]
fn rank_selection_clamps_when_selected_security_disappears() {
    let mut app = app();
    app.commit_period_rank_success(
        result(
            3,
            &[
                (Market::Us, "A", 1),
                (Market::Us, "B", 2),
                (Market::Us, "C", 3),
            ],
        ),
        Instant::now(),
    );
    app.move_rank_selection_next();
    app.commit_period_rank_success(
        result(2, &[(Market::Us, "A", 1), (Market::Us, "C", 2)]),
        Instant::now(),
    );
    assert_eq!(app.period_rank_selected(), Some(1));
    assert_eq!(app.selected_rank_security().unwrap().code, "C");
}

#[test]
fn rank_selection_clears_on_successful_empty_result() {
    let mut app = app();
    app.commit_period_rank_success(result(7, &[(Market::Us, "A", 1)]), Instant::now());
    app.commit_period_rank_success(result(7, &[]), Instant::now());
    assert_eq!(app.period_rank_selected(), None);
    assert_eq!(app.selected_rank_security(), None);
    assert!(matches!(
        app.period_rank(),
        PeriodRankPanelState::Ready { .. }
    ));
    let title = app.period_rank_title_suffix(Instant::now());
    assert!(title.contains("Updated:"));
    assert!(title.contains("Next:"));
    assert!(!title.contains("Showing:"));
}

#[test]
fn rank_selection_uses_full_market_qualified_security_identity() {
    let mut app = app();
    app.commit_period_rank_success(
        result(2, &[(Market::Us, "ABC", 1), (Market::Hk, "ABC", 2)]),
        Instant::now(),
    );
    app.move_rank_selection_next();
    app.commit_period_rank_success(
        result(2, &[(Market::Hk, "ABC", 1), (Market::Us, "ABC", 2)]),
        Instant::now(),
    );
    assert_eq!(app.period_rank_selected(), Some(0));
    assert_eq!(app.selected_rank_security().unwrap().market, Market::Hk);
}

#[test]
fn accepted_rank_success_commits_entries_count_selection_and_status_together() {
    let mut app = app();
    app.commit_period_rank_success(result(99, &[(Market::Us, "A", 1)]), Instant::now());
    let result = app.period_rank().result().unwrap();
    assert_eq!(result.all_count, 99);
    assert_eq!(result.entries.len(), 1);
    assert_eq!(
        app.selected_rank_security(),
        Some(Security::new(Market::Us, "A"))
    );
    assert!(matches!(
        app.period_rank(),
        PeriodRankPanelState::Ready { .. }
    ));
}

#[test]
fn rank_error_preserves_last_success_selection_count_and_timestamp() {
    let mut app = app();
    app.commit_period_rank_success(result(99, &[(Market::Us, "A", 1)]), Instant::now());
    let before = app.period_rank().clone();
    app.period_rank.record_error("temporary".into());
    let (before_time, after_time) = match (before, app.period_rank()) {
        (
            PeriodRankPanelState::Ready {
                updated_unix_secs: a,
                ..
            },
            PeriodRankPanelState::Stale {
                updated_unix_secs: b,
                result,
                ..
            },
        ) => (a, (*b, result.all_count)),
        other => panic!("unexpected states: {other:?}"),
    };
    assert_eq!(after_time, (before_time, 99));
    assert_eq!(app.selected_rank_security().unwrap().code, "A");
}

#[test]
fn success_after_error_clears_error_and_reconciles_selection() {
    let mut app = app();
    app.commit_period_rank_success(
        result(2, &[(Market::Us, "A", 1), (Market::Us, "B", 2)]),
        Instant::now(),
    );
    app.period_rank.record_error("temporary".into());
    app.commit_period_rank_success(
        result(2, &[(Market::Us, "B", 1), (Market::Us, "A", 2)]),
        Instant::now(),
    );
    assert!(matches!(
        app.period_rank(),
        PeriodRankPanelState::Ready { .. }
    ));
    assert_eq!(app.selected_rank_security().unwrap().code, "A");
    assert_eq!(app.period_rank_selected(), Some(1));
}

#[test]
fn rank_add_uses_current_selected_security_after_reorder() {
    let mut app = app();
    app.commit_period_rank_success(
        result(2, &[(Market::Us, "A", 1), (Market::Us, "B", 2)]),
        Instant::now(),
    );
    app.move_rank_selection_next();
    app.commit_period_rank_success(
        result(2, &[(Market::Us, "B", 1), (Market::Us, "A", 2)]),
        Instant::now(),
    );
    assert_eq!(
        app.selected_rank_security(),
        Some(Security::new(Market::Us, "B"))
    );
}

#[test]
fn rank_add_never_uses_stale_pre_refresh_index() {
    let mut app = app();
    app.commit_period_rank_success(
        result(2, &[(Market::Us, "A", 1), (Market::Us, "B", 2)]),
        Instant::now(),
    );
    app.commit_period_rank_success(result(1, &[(Market::Us, "B", 1)]), Instant::now());
    assert_eq!(app.period_rank_selected(), Some(0));
    assert_eq!(
        app.selected_rank_security(),
        Some(Security::new(Market::Us, "B"))
    );
}

#[test]
fn rank_add_rejects_when_no_rank_selection_exists() {
    let mut app = app();
    app.apply_membership_result(
        Ok(membership_result(&["A"], Some("Test"))),
        Some("Test".into()),
    );
    app.main_panel_focus = MainPanelFocus::PeriodRank;
    app.commit_period_rank_success(result(0, &[]), Instant::now());
    app.apply(Action::AddSelectedRankToWatchlist);
    assert_eq!(app.last_error(), Some("No selected rank symbol to add"));
}
