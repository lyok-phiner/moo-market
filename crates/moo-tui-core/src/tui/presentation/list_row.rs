use ratatui::text::{Line, Span};

use super::{market_text, price_flash, selection, spacing};
use crate::tui::{price_flash::PriceFlashDirection, theme::TuiTheme};

#[derive(Debug, Clone, Copy)]
pub(crate) struct MarketListRow<'a> {
    pub selected: bool,
    pub focused: bool,
    pub symbol: &'a str,
    pub last_price: Option<&'a str>,
    pub change_text: Option<&'a str>,
    pub flash_direction: Option<PriceFlashDirection>,
}

impl<'a> MarketListRow<'a> {
    pub(crate) fn line(self, theme: &TuiTheme) -> Line<'a> {
        let mut spans = vec![Span::styled(
            selection::marker(self.selected, self.focused),
            selection::marker_style(theme),
        )];
        spans.push(Span::styled(
            self.symbol.to_string(),
            market_text::symbol_style(theme),
        ));
        if let Some(price) = self.last_price {
            spans.push(Span::raw(spacing::FIELD_SEPARATOR));
            spans.push(Span::styled(
                price.to_string(),
                price_flash::style(theme, price, self.flash_direction),
            ));
        }
        if let Some(change) = self.change_text {
            spans.push(Span::raw(spacing::FIELD_SEPARATOR));
            spans.push(Span::styled(
                change.to_string(),
                market_text::change_style(theme, change),
            ));
        }
        Line::from(spans)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::theme::FABLE;

    #[test]
    fn optional_fields_have_stable_marker_and_spacing() {
        let symbol = MarketListRow {
            selected: false,
            focused: false,
            symbol: "SPY",
            last_price: None,
            change_text: None,
            flash_direction: None,
        }
        .line(&FABLE);
        let full = MarketListRow {
            selected: false,
            focused: false,
            symbol: "SPY",
            last_price: Some("1.00"),
            change_text: Some("+1.00%"),
            flash_direction: None,
        }
        .line(&FABLE);
        assert_eq!(symbol.spans[0].content, "  ");
        assert_eq!(full.spans[0].content, "  ");
    }
}
