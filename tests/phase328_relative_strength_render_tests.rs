use moo::tui::{relative_strength::RelativeStrengthWindows, theme};

#[test]
fn relative_strength_uses_fable_semantic_direction_styles() {
    let palette = theme::active_theme();
    assert_eq!(palette.change_style(Some(1.0)).fg, Some(palette.positive));
    assert_eq!(palette.change_style(Some(-1.0)).fg, Some(palette.negative));
    assert_eq!(palette.change_style(None).fg, Some(palette.warning));
    let windows = RelativeStrengthWindows::default();
    assert!(windows.current_pp.is_none());
}
