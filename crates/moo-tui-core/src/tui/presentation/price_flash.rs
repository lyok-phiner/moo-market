use crate::tui::{price_flash::PriceFlashDirection, theme::TuiTheme};

pub(crate) fn style(
    theme: &TuiTheme,
    value: &str,
    direction: Option<PriceFlashDirection>,
) -> ratatui::style::Style {
    theme.price_flash_style(value, direction)
}
