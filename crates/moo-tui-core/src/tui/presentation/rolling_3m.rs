//! R3M-005 — shared Rolling 3-Minute presentation semantics.
//!
//! One formatter and one style mapper for every surface that displays the
//! Rolling 3-Minute percentage (watchlist rows and ETF benchmark rows), so
//! text and directional styling cannot drift between them. Pure presentation:
//! input is the already-published `Option<f64>`; never calculated here.

use ratatui::style::Style;

use crate::tui::theme::{TextRole, TuiTheme};

/// Compact fixed cell width: fits `+1.23%`, `-1.23%`, `0.00%`, and the `-`
/// placeholder. Extreme magnitudes truncate via the normal field-padding
/// behavior (no scientific notation).
pub(crate) const ROLLING_3M_CELL_WIDTH: usize = 6;

/// ETF-panel visibility threshold (inner columns). ETF rows render without a
/// Price field, so their layout needs less room than the watchlist's.
pub(crate) const ROLLING_3M_MIN_INNER_WIDTH_ETF: usize = 20;

/// Text semantics (exact):
/// - `Some(v)` finite → `{v:+.2}%` (`+1.23%`, `-1.23%`; zero → `0.00%`,
///   including `-0.0`);
/// - `None` or non-finite → `-`.
pub(crate) fn format_rolling_3m(pct: Option<f64>) -> String {
    match pct {
        Some(value) if value.is_finite() && value != 0.0 => format!("{value:+.2}%"),
        Some(value) if value.is_finite() => "0.00%".to_string(),
        _ => "-".to_string(),
    }
}

/// Directional style semantics (identical for both surfaces):
/// - `pct > 0` → theme positive;
/// - `pct < 0` → theme negative;
/// - `pct == 0` → neutral secondary text;
/// - `None` → neutral/dim placeholder (same secondary treatment).
pub(crate) fn rolling_3m_style(theme: &TuiTheme, pct: Option<f64>) -> Style {
    match pct {
        Some(value) if value.is_finite() && value != 0.0 => theme.change_style(Some(value)),
        _ => theme.text_style(TextRole::Secondary),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::theme::FABLE;
    use ratatui::style::Color;

    #[test]
    fn positive_formats_with_plus_sign() {
        assert_eq!(format_rolling_3m(Some(1.234)), "+1.23%");
    }

    #[test]
    fn negative_formats_with_minus_sign() {
        assert_eq!(format_rolling_3m(Some(-1.234)), "-1.23%");
    }

    #[test]
    fn zero_formats_neutral_without_plus() {
        assert_eq!(format_rolling_3m(Some(0.0)), "0.00%");
        assert_eq!(format_rolling_3m(Some(-0.0)), "0.00%");
    }

    #[test]
    fn none_formats_placeholder_dash() {
        assert_eq!(format_rolling_3m(None), "-");
    }

    #[test]
    fn non_finite_is_treated_as_unavailable() {
        assert_eq!(format_rolling_3m(Some(f64::NAN)), "-");
        assert_eq!(format_rolling_3m(Some(f64::INFINITY)), "-");
    }

    #[test]
    fn positive_value_uses_theme_positive_style() {
        let style = rolling_3m_style(&FABLE, Some(1.25));
        assert_eq!(style.fg, Some(Color::LightGreen));
    }

    #[test]
    fn negative_value_uses_theme_negative_style() {
        let style = rolling_3m_style(&FABLE, Some(-1.25));
        assert_eq!(style.fg, Some(Color::LightRed));
    }

    #[test]
    fn zero_and_none_use_neutral_secondary_style() {
        let zero = rolling_3m_style(&FABLE, Some(0.0));
        let none = rolling_3m_style(&FABLE, None);
        let expected = FABLE.text_style(TextRole::Secondary);
        assert_eq!(zero, expected);
        assert_eq!(none, expected);
    }
}
