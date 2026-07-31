use crate::tui::theme::{TextRole, TuiTheme};

pub(crate) fn symbol_style(theme: &TuiTheme) -> ratatui::style::Style {
    theme.text_style(TextRole::Symbol)
}

pub(crate) fn change_style(theme: &TuiTheme, value: &str) -> ratatui::style::Style {
    theme.change_style_from_text(value)
}
