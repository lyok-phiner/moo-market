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
fn watchlist_selection_ignores_empty_len_moves() {
    let mut selection = WatchlistSelection::default();

    assert!(!selection.move_next(0));
    assert!(!selection.move_previous(0));
    assert!(!selection.move_page_down(10, 0));
    assert!(!selection.move_page_up(10, 0));
    assert!(!selection.move_last(0));
    assert_eq!(selection.index(), 0);
}
