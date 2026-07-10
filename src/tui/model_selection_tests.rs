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
fn watchlist_selection_ignores_empty_len_moves() {
    let mut selection = WatchlistSelection::default();

    assert!(!selection.move_next(0));
    assert!(!selection.move_previous(0));
    assert!(!selection.move_page_down(10, 0));
    assert!(!selection.move_page_up(10, 0));
    assert!(!selection.move_last(0));
    assert_eq!(selection.index(), 0);
}
