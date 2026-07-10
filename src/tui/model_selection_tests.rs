use super::*;

#[test]
fn watchlist_selection_initial_state_is_zero() {
    let selection = WatchlistSelection::default();
    assert_eq!(selection.index(), 0);
}

#[test]
fn watchlist_selection_moves_within_bounds() {
    let mut selection = WatchlistSelection::default();

    assert!(selection.move_next(3));
    assert_eq!(selection.index(), 1);
    assert!(selection.move_next(3));
    assert_eq!(selection.index(), 2);
    assert!(!selection.move_next(3));
    assert_eq!(selection.index(), 2);

    assert!(selection.move_previous(3));
    assert_eq!(selection.index(), 1);
    assert!(selection.move_previous(3));
    assert_eq!(selection.index(), 0);
    assert!(!selection.move_previous(3));
    assert_eq!(selection.index(), 0);
}

#[test]
fn watchlist_selection_pages_and_boundaries() {
    let mut selection = WatchlistSelection::default();

    assert!(selection.move_page_down(10, 12));
    assert_eq!(selection.index(), 10);
    assert!(selection.move_page_down(10, 12));
    assert_eq!(selection.index(), 11);
    assert!(selection.move_first(12));
    assert_eq!(selection.index(), 0);
    assert!(selection.move_last(12));
    assert_eq!(selection.index(), 11);
    assert!(selection.move_page_up(10, 12));
    assert_eq!(selection.index(), 1);
    assert!(selection.move_page_up(10, 12));
    assert_eq!(selection.index(), 0);
}

#[test]
fn watchlist_selection_clamps_to_shorter_visible_len() {
    let mut selection = WatchlistSelection::default();
    assert!(selection.move_to(8, 10));

    assert!(selection.clamp_to_len(3));
    assert_eq!(selection.index(), 2);
    assert!(!selection.clamp_to_len(3));
    assert_eq!(selection.index(), 2);
    assert!(selection.clamp_to_len(0));
    assert_eq!(selection.index(), 0);
}

#[test]
fn watchlist_context_defaults_to_primary_focus() {
    let context = WatchlistContext::default();
    assert_eq!(context.active_focus(), WatchlistFocus::Primary);
    assert_eq!(context.selected_index(), 0);
}

#[test]
fn watchlist_context_moves_active_primary_selection() {
    let mut context = WatchlistContext::default();

    assert!(context.move_active_next(3));
    assert_eq!(context.selected_index(), 1);
    assert!(context.move_active_page_down(10, 12));
    assert_eq!(context.selected_index(), 11);
    assert!(context.move_active_first(12));
    assert_eq!(context.selected_index(), 0);
    assert!(context.move_active_last(12));
    assert_eq!(context.selected_index(), 11);
}

#[test]
fn watchlist_context_focus_change_is_idempotent() {
    let mut context = WatchlistContext::default();
    assert!(!context.set_active_focus(WatchlistFocus::Primary));
    assert_eq!(context.active_focus(), WatchlistFocus::Primary);
}

#[test]
fn watchlist_context_toggle_switches_between_logical_watchlists() {
    let mut context = WatchlistContext::default();

    assert!(context.toggle_active_focus());
    assert_eq!(context.active_focus(), WatchlistFocus::Secondary);
    assert!(context.toggle_active_focus());
    assert_eq!(context.active_focus(), WatchlistFocus::Primary);
}

#[test]
fn watchlist_context_can_switch_to_secondary_focus() {
    let mut context = WatchlistContext::default();

    assert!(context.set_active_focus(WatchlistFocus::Secondary));
    assert_eq!(context.active_focus(), WatchlistFocus::Secondary);
    assert_eq!(context.selected_index(), 0);
    assert!(!context.set_active_focus(WatchlistFocus::Secondary));
}

#[test]
fn watchlist_context_keeps_independent_selection_per_focus() {
    let mut context = WatchlistContext::default();

    assert!(context.move_active_page_down(5, 10));
    assert_eq!(context.selected_index_for(WatchlistFocus::Primary), 5);
    assert_eq!(context.selected_index_for(WatchlistFocus::Secondary), 0);

    assert!(context.set_active_focus(WatchlistFocus::Secondary));
    assert!(context.move_active_next(3));
    assert_eq!(context.selected_index_for(WatchlistFocus::Primary), 5);
    assert_eq!(context.selected_index_for(WatchlistFocus::Secondary), 1);

    assert!(context.set_active_focus(WatchlistFocus::Primary));
    assert_eq!(context.selected_index(), 5);
}

#[test]
fn watchlist_context_can_clamp_or_reset_specific_focus() {
    let mut context = WatchlistContext::default();

    assert!(context.move_active_page_down(8, 10));
    assert!(context.set_active_focus(WatchlistFocus::Secondary));
    assert!(context.move_active_page_down(4, 10));

    assert!(context.clamp_selection_for_to_len(WatchlistFocus::Primary, 3));
    assert_eq!(context.selected_index_for(WatchlistFocus::Primary), 2);
    assert_eq!(context.selected_index_for(WatchlistFocus::Secondary), 4);

    assert!(context.reset_selection_for(WatchlistFocus::Secondary));
    assert_eq!(context.selected_index_for(WatchlistFocus::Secondary), 0);
}

#[test]
fn watchlist_selection_ignores_empty_len_moves() {
    let mut selection = WatchlistSelection::default();

    assert!(!selection.move_next(0));
    assert!(!selection.move_previous(0));
    assert!(!selection.move_page_down(10, 0));
    assert!(!selection.move_page_up(10, 0));
    assert!(!selection.move_last(0));
    assert_eq!(selection.index(), 0);
}
