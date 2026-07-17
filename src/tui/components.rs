use ratatui::{
    text::Line,
    widgets::{Block, Borders, Cell, Row},
};

use crate::tui::theme::{BorderRole, TextRole, TuiTheme};

/// Standard titled panel with all borders.
pub(crate) fn panel_block(
    theme: &TuiTheme,
    title: impl Into<String>,
    border: BorderRole,
) -> Block<'static> {
    titled_block(theme, title, TextRole::Title, border)
}

/// Standard popup: title emphasis plus focused border.
pub(crate) fn popup_block(theme: &TuiTheme, title: impl Into<String>) -> Block<'static> {
    panel_block(theme, title, BorderRole::Focused)
}

/// Standard all-border component without a title.
pub(crate) fn bordered_block() -> Block<'static> {
    Block::default().borders(Borders::ALL)
}

/// Standard divider used between vertically stacked component sections.
pub(crate) fn bottom_rule() -> Block<'static> {
    Block::default().borders(Borders::BOTTOM)
}

/// Standard table header row.
pub(crate) fn table_header<'a, I, T>(theme: &TuiTheme, cells: I) -> Row<'a>
where
    I: IntoIterator<Item = T>,
    T: Into<Cell<'a>>,
{
    Row::new(cells).style(theme.text_style(TextRole::Header))
}

/// Titled panel variant for components whose title de-emphasizes when inactive.
pub(crate) fn titled_block(
    theme: &TuiTheme,
    title: impl Into<String>,
    title_role: TextRole,
    border: BorderRole,
) -> Block<'static> {
    Block::default()
        .title(Line::from(title.into()).style(theme.text_style(title_role)))
        .borders(Borders::ALL)
        .border_style(theme.border_style(border))
}
