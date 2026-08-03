use crate::tui::theme::{SelectionRole, TuiTheme};

pub(crate) const MARKER_WIDTH: usize = 2;
const SELECTED: &str = "● ";
const UNSELECTED: &str = "  ";

pub(crate) fn marker(selected: bool, focused: bool) -> &'static str {
    if selected && focused {
        SELECTED
    } else {
        UNSELECTED
    }
}

pub(crate) fn marker_style(theme: &TuiTheme) -> ratatui::style::Style {
    theme.selection_style(SelectionRole::Marker)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn marker_width_is_stable() {
        assert_eq!(marker(true, true).chars().count(), MARKER_WIDTH);
        assert_eq!(marker(true, false).chars().count(), MARKER_WIDTH);
        assert_eq!(marker(false, true).chars().count(), MARKER_WIDTH);
    }
}
