use ratatui::text::{Line, Span};

use super::{market_text, price_flash, selection, spacing};
use crate::tui::{price_flash::PriceFlashDirection, theme::TuiTheme};

/// Width of the single separator column between fields.
pub(crate) const FIELD_SEPARATOR_WIDTH: usize = 1;
/// Standard visible width reserved for the watchlist symbol cell.
pub(crate) const WATCHLIST_SYMBOL_VISIBLE_WIDTH: usize = 4;

/// P207/P213 — shared Watchlist column layout (one source of truth for column
/// starts). P213 makes the widths responsive to the bordered inner width so the
/// total never exceeds it (Change% keeps visible space).
///
/// Invariant: `marker + symbol + 1 + price + 1 + change <= inner_width`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct WatchlistColumns {
    pub marker_width: usize,
    pub symbol_width: usize,
    pub price_width: usize,
    pub change_width: usize,
    /// R3M-005 — Rolling 3-Minute cell width: 6 when the inner width supports
    /// it, 0 when the column must be omitted (first column dropped under
    /// width pressure).
    pub rolling_3m_width: usize,
}

impl WatchlistColumns {
    /// P213 — allocate columns within a given usable inner width. Priority:
    /// 1) marker, 2) Change% minimum, 3) Price minimum, 4) Symbol gets the
    ///    remainder (Symbol shrinks first, Price next, Change% last).
    pub(crate) fn for_width(inner_width: usize) -> Self {
        const CHANGE_MIN: usize = 7; // fits "+12.34%"
        const PRICE_MIN: usize = 7; // fits "1234.56"
                                    // R3M-005 — the Rolling 3m% cell is the FIRST column omitted under
                                    // width pressure. It is shown only when every established column keeps
                                    // its existing minimum AND the Symbol column retains a readable floor:
                                    //
                                    //   marker(2) + symbol(>=3) + gap(1) + price(7) + gap(1)
                                    //     + change(7) + gap(1) + r3m(6) >= 28
                                    //
                                    // so the visibility threshold is inner_width >= R3M_MIN_INNER_WIDTH.
        const R3M_CELL: usize = crate::tui::presentation::rolling_3m::ROLLING_3M_CELL_WIDTH;
        const SYMBOL_FLOOR_WITH_R3M: usize = WATCHLIST_SYMBOL_VISIBLE_WIDTH;
        const R3M_MIN_INNER_WIDTH: usize = selection::MARKER_WIDTH
            + SYMBOL_FLOOR_WITH_R3M
            + FIELD_SEPARATOR_WIDTH
            + PRICE_MIN
            + FIELD_SEPARATOR_WIDTH
            + CHANGE_MIN
            + FIELD_SEPARATOR_WIDTH
            + R3M_CELL;

        let marker = selection::MARKER_WIDTH;
        let r3m_on = inner_width >= R3M_MIN_INNER_WIDTH;
        let separators = 2 * FIELD_SEPARATOR_WIDTH + if r3m_on { FIELD_SEPARATOR_WIDTH } else { 0 };
        let inner = inner_width.max(marker + separators + WATCHLIST_SYMBOL_VISIBLE_WIDTH);
        let avail = inner - marker - separators;
        let r3m_cell = if r3m_on { R3M_CELL } else { 0 };
        let symbol = WATCHLIST_SYMBOL_VISIBLE_WIDTH;
        let data_width = avail - symbol;
        let change = CHANGE_MIN.min(data_width);
        let price = PRICE_MIN.min(data_width - change);
        let symbol = avail - price - change - r3m_cell;
        Self {
            marker_width: marker,
            symbol_width: symbol,
            price_width: price,
            change_width: change,
            rolling_3m_width: r3m_cell,
        }
    }
    /// X offset (in characters) where the Price field begins.
    pub(crate) const fn price_start(&self) -> usize {
        self.marker_width + self.symbol_width + FIELD_SEPARATOR_WIDTH
    }
    /// X offset where the Change field begins.
    pub(crate) const fn change_start(&self) -> usize {
        self.price_start() + self.price_width + FIELD_SEPARATOR_WIDTH
    }
    /// X offset where the optional Rolling 3m% field begins (only meaningful
    /// when `rolling_3m_width > 0`).
    pub(crate) const fn rolling_3m_start(&self) -> usize {
        self.change_start() + self.change_width + FIELD_SEPARATOR_WIDTH
    }

    /// P213 — total padded width consumed by the fields + separators.
    pub(crate) fn total_width(&self) -> usize {
        self.marker_width
            + self.symbol_width
            + FIELD_SEPARATOR_WIDTH
            + self.price_width
            + FIELD_SEPARATOR_WIDTH
            + self.change_width
            + if self.rolling_3m_width > 0 {
                FIELD_SEPARATOR_WIDTH + self.rolling_3m_width
            } else {
                0
            }
    }
}

/// P207 — left-align `value` into a fixed-width presentation field. Padding and
/// truncation are presentation-only; the underlying model strings are untouched.
pub(crate) fn pad_field(value: &str, width: usize) -> String {
    let mut out: String = value.chars().take(width.max(1)).collect();
    while out.chars().count() < width {
        out.push(' ');
    }
    out
}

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
    /// P213 — render one left-aligned row using a width-aware `WatchlistColumns`
    /// (so Price/Change always start at the same x, inside the inner width).
    pub(crate) fn line<'b>(self, theme: &TuiTheme, cols: &WatchlistColumns) -> Line<'b> {
        let mut spans = vec![
            Span::styled(
                selection::marker(self.selected, self.focused),
                selection::marker_style(theme),
            ),
            Span::styled(
                pad_field(self.symbol, cols.symbol_width),
                market_text::symbol_style(theme),
            ),
        ];
        if let Some(price) = self.last_price {
            spans.push(Span::raw(spacing::FIELD_SEPARATOR));
            spans.push(Span::styled(
                pad_field(price, cols.price_width),
                price_flash::style(
                    theme,
                    self.change_text.unwrap_or("--"),
                    self.flash_direction,
                ),
            ));
        }
        if let Some(change) = self.change_text {
            spans.push(Span::raw(spacing::FIELD_SEPARATOR));
            spans.push(Span::styled(
                pad_field(change, cols.change_width),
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

    fn cols() -> WatchlistColumns {
        WatchlistColumns::for_width(30)
    }

    #[test]
    fn price_uses_change_color_not_price_sign() {
        let up = MarketListRow {
            selected: false,
            focused: false,
            symbol: "AAPL",
            last_price: Some("99.00"),
            change_text: Some("+1.00%"),
            flash_direction: None,
        }
        .line(&FABLE, &cols());
        let down = MarketListRow {
            selected: false,
            focused: false,
            symbol: "TSLA",
            last_price: Some("101.00"),
            change_text: Some("-1.00%"),
            flash_direction: None,
        }
        .line(&FABLE, &cols());
        assert_eq!(up.spans[3].style.fg, Some(FABLE.positive));
        assert_eq!(down.spans[3].style.fg, Some(FABLE.negative));
    }

    #[test]
    fn missing_change_uses_neutral_price_style() {
        let line = MarketListRow {
            selected: false,
            focused: false,
            symbol: "AAPL",
            last_price: Some("100.00"),
            change_text: None,
            flash_direction: None,
        }
        .line(&FABLE, &cols());
        assert_eq!(line.spans[3].style.fg, Some(FABLE.warning));
    }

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
        .line(&FABLE, &cols());
        let full = MarketListRow {
            selected: false,
            focused: false,
            symbol: "SPY",
            last_price: Some("1.00"),
            change_text: Some("+1.00%"),
            flash_direction: None,
        }
        .line(&FABLE, &cols());
        assert_eq!(symbol.spans[0].content, "  ");
        assert_eq!(full.spans[0].content, "  ");
    }

    // P206 — row Price and Change% cells are left-aligned (flush spans): the
    // span content equals the exact padded value (no leading padding).
    #[test]
    fn four_character_symbol_is_fully_visible() {
        let cols = cols();
        let row = MarketListRow {
            selected: false,
            focused: false,
            symbol: "ABCD",
            last_price: Some("1.00"),
            change_text: Some("+1.00%"),
            flash_direction: None,
        };
        let symbol = row.line(&FABLE, &cols).spans[1].content.to_string();
        assert_eq!(symbol.chars().take(4).collect::<String>(), "ABCD");
        assert!(cols.symbol_width >= WATCHLIST_SYMBOL_VISIBLE_WIDTH);
    }

    #[test]
    fn short_symbols_keep_alignment_padding() {
        let cols = cols();
        for symbol in ["A", "ABC"] {
            let row = MarketListRow {
                selected: false,
                focused: false,
                symbol,
                last_price: Some("1.00"),
                change_text: Some("+1.00%"),
                flash_direction: None,
            };
            assert_eq!(
                row.line(&FABLE, &cols).spans[1].content.chars().count(),
                cols.symbol_width
            );
        }
    }

    #[test]
    fn row_price_and_change_cells_are_left_aligned_flush() {
        let row = MarketListRow {
            selected: false,
            focused: false,
            symbol: "AAPL",
            last_price: Some("231.50"),
            change_text: Some("+1.25%"),
            flash_direction: None,
        }
        .line(&FABLE, &cols());
        let contents: Vec<String> = row.spans.iter().map(|s| s.content.to_string()).collect();
        assert!(contents[1].starts_with("AAPL"));
        assert!(contents[3].starts_with("231.50"), "Price cell left-aligned");
        assert!(
            contents[5].starts_with("+1.25%"),
            "Change% cell left-aligned"
        );
    }

    // P213 — responsive allocation: total width never exceeds inner width and
    // Change% keeps positive width at supported widths.
    #[test]
    fn columns_fit_within_inner_width() {
        for w in [12u16, 16, 24, 28, 32, 40] {
            let c = WatchlistColumns::for_width(w as usize);
            assert!(
                c.total_width() <= w as usize,
                "inner {w}: total {} <= {w}",
                c.total_width()
            );
            assert!(c.change_width > 0, "Change%% visible at inner {w}");
            // Priority preserved at supported widths.
            if w >= 24 {
                assert!(c.change_width >= 7);
                assert!(c.price_width >= 7);
            }
        }
    }

    // P207 — every row's Price and Change% begin at the SAME columns as each other
    // (shared `WatchlistColumns`), across differing symbol/price lengths.
    #[test]
    fn row_columns_stable_across_lengths() {
        let cols = cols();
        for (sym, price, change) in [
            ("AAPL", "231.50", "+1.25%"),
            ("NVDA", "182.40", "-0.32%"),
            ("US.GTLB", "44.10", "+2.15%"),
            ("HK.00700", "1234.56", "+12.34%"),
            ("MSFT", "1234.56", "-12.34%"),
        ] {
            let row = MarketListRow {
                selected: false,
                focused: false,
                symbol: sym,
                last_price: Some(price),
                change_text: Some(change),
                flash_direction: None,
            }
            .line(&FABLE, &cols);
            let flat: String = row.spans.iter().map(|s| s.content.to_string()).collect();
            assert_eq!(
                flat.find(price),
                Some(cols.price_start()),
                "Price start for {sym}/{price}"
            );
            assert_eq!(
                flat.find(change),
                Some(cols.change_start()),
                "Change start for {sym}/{price}/{change}"
            );
        }
    }

    // P213 — a representative rendered line stays within the inner width.
    #[test]
    fn rendered_line_width_within_inner() {
        let inner = 28usize;
        let c = WatchlistColumns::for_width(inner);
        for (sym, price, change) in [
            ("AAPL", "231.50", "+1.25%"),
            ("NVDA", "182.40", "-0.32%"),
            ("HK.00700", "1234.56", "+12.34%"),
        ] {
            let row = MarketListRow {
                selected: false,
                focused: false,
                symbol: sym,
                last_price: Some(price),
                change_text: Some(change),
                flash_direction: None,
            }
            .line(&FABLE, &c);
            let flat: String = row.spans.iter().map(|s| s.content.to_string()).collect();
            // Marker is 2 ASCII/display-width columns (selection "●" is width 1).
            assert!(flat.chars().count() <= inner, "{flat:?} within {inner}");
            assert!(c.total_width() <= inner);
        }
    }

    // P225 — the actual Watchlist row path: a positive Change% keeps its explicit
    // `+` through the final rendered Line (regression: a local unsigned formatter
    // in app_live produced "1.25%" without the sign).
    #[test]
    fn positive_change_sign_survives_row_rendering() {
        let c = cols();
        let flat = MarketListRow {
            selected: false,
            focused: false,
            symbol: "AAPL",
            last_price: Some("231.50"),
            change_text: Some("+1.25%"),
            flash_direction: None,
        }
        .line(&FABLE, &c)
        .spans
        .iter()
        .map(|s| s.content.to_string())
        .collect::<String>();
        assert!(
            flat.contains("+1.25%"),
            "row text must contain '+1.25%', got {flat:?}"
        );
    }

    // P225 — responsive/truncation must not strip the leading `+` at supported
    // inner widths (the `+` is the first char of the Change% field).
    #[test]
    fn responsive_width_keeps_positive_sign() {
        for inner in [16usize, 20, 24, 28, 40] {
            let c = WatchlistColumns::for_width(inner);
            let row = MarketListRow {
                selected: false,
                focused: false,
                symbol: "NVDA",
                last_price: Some("182.40"),
                change_text: Some("+12.34%"),
                flash_direction: None,
            }
            .line(&FABLE, &c);
            let flat: String = row.spans.iter().map(|s| s.content.to_string()).collect();
            assert!(
                flat.contains("+12.34%"),
                "inner {inner}: '+12.34%' must survive, got {flat:?}"
            );
        }
    }

    // P225 — negative keeps its `-`, zero keeps the neutral "0.00%".
    #[test]
    fn negative_and_zero_signs_regression() {
        let c = cols();
        let flat = |change: &str| {
            MarketListRow {
                selected: false,
                focused: false,
                symbol: "AAPL",
                last_price: Some("100.00"),
                change_text: Some(change),
                flash_direction: None,
            }
            .line(&FABLE, &c)
            .spans
            .iter()
            .map(|s| s.content.to_string())
            .collect::<String>()
        };
        assert!(flat("-1.25%").contains("-1.25%"));
        assert!(flat("0.00%").contains("0.00%"));
        // Exact, not `+0.00%`.
        assert!(!flat("0.00%").contains("+0.00%"));
    }
}
