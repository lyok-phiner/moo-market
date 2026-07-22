use crate::tui::relative_strength::RelativeStrengthWindows;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RsWindowColumn {
    Current,
    One,
    Five,
    Fifteen,
    Thirty,
    Sixty,
}

impl RsWindowColumn {
    pub fn header(self) -> &'static str {
        match self {
            Self::Current => "RS",
            Self::One => "1m",
            Self::Five => "5m",
            Self::Fifteen => "15m",
            Self::Thirty => "30m",
            Self::Sixty => "60m",
        }
    }
    pub fn value(self, values: RelativeStrengthWindows) -> Option<f64> {
        match self {
            Self::Current => values.current_pp,
            Self::One => values.rs_1m_pp,
            Self::Five => values.rs_5m_pp,
            Self::Fifteen => values.rs_15m_pp,
            Self::Thirty => values.rs_30m_pp,
            Self::Sixty => values.rs_60m_pp,
        }
    }
}

pub(super) fn watchlist_rs_columns(width: u16) -> &'static [RsWindowColumn] {
    use RsWindowColumn::*;
    if width >= super::render_layout::RS_SHOW_ALL_MIN_WIDTH {
        &[Current, One, Five, Fifteen, Thirty, Sixty]
    } else if width >= super::render_layout::RS_SHOW_THROUGH_30M_MIN_WIDTH {
        &[Current, One, Five, Fifteen, Thirty]
    } else if width >= super::render_layout::RS_SHOW_THROUGH_15M_MIN_WIDTH {
        &[Current, One, Five, Fifteen]
    } else if width >= super::render_layout::RS_SHOW_THROUGH_5M_MIN_WIDTH {
        &[Current, One, Five]
    } else if width >= super::render_layout::RS_SHOW_CURRENT_1M_MIN_WIDTH {
        &[Current, One]
    } else if width >= super::render_layout::RS_SHOW_CURRENT_MIN_WIDTH {
        &[Current]
    } else {
        &[]
    }
}

pub(super) fn format_rs_benchmark(security: Option<&crate::Security>) -> String {
    security
        .map(|security| security.code.clone())
        .unwrap_or_else(|| "-".into())
}

pub(super) fn format_rs_window(value: Option<f64>) -> String {
    match value.filter(|value| value.is_finite()) {
        Some(value) if value > 0.0 => format!("{value:+.2}"),
        Some(value) if value < 0.0 => format!("{value:.2}"),
        Some(_) => " 0.00".into(),
        None => "   --".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn width_degradation_hides_sixty_fifteen_thirty_five_one_then_current() {
        use RsWindowColumn::*;
        assert_eq!(
            watchlist_rs_columns(super::super::render_layout::RS_SHOW_ALL_MIN_WIDTH),
            &[Current, One, Five, Fifteen, Thirty, Sixty]
        );
        assert_eq!(
            watchlist_rs_columns(super::super::render_layout::RS_SHOW_THROUGH_30M_MIN_WIDTH),
            &[Current, One, Five, Fifteen, Thirty]
        );
        assert_eq!(
            watchlist_rs_columns(super::super::render_layout::RS_SHOW_THROUGH_15M_MIN_WIDTH),
            &[Current, One, Five, Fifteen]
        );
        assert_eq!(
            watchlist_rs_columns(super::super::render_layout::RS_SHOW_THROUGH_5M_MIN_WIDTH),
            &[Current, One, Five]
        );
        assert_eq!(
            watchlist_rs_columns(super::super::render_layout::RS_SHOW_CURRENT_1M_MIN_WIDTH),
            &[Current, One]
        );
        assert_eq!(
            watchlist_rs_columns(super::super::render_layout::RS_SHOW_CURRENT_MIN_WIDTH),
            &[Current]
        );
        assert!(
            watchlist_rs_columns(super::super::render_layout::RS_SHOW_CURRENT_MIN_WIDTH - 1)
                .is_empty()
        );
    }

    #[test]
    fn headers_and_values_follow_required_order() {
        let columns = watchlist_rs_columns(super::super::render_layout::RS_SHOW_ALL_MIN_WIDTH);
        assert_eq!(
            columns
                .iter()
                .map(|column| column.header())
                .collect::<Vec<_>>(),
            ["RS", "1m", "5m", "15m", "30m", "60m"]
        );
        let values = RelativeStrengthWindows {
            current_pp: Some(1.0),
            rs_1m_pp: Some(2.0),
            rs_5m_pp: Some(3.0),
            rs_15m_pp: Some(4.0),
            rs_30m_pp: Some(5.0),
            rs_60m_pp: Some(6.0),
        };
        assert_eq!(
            columns
                .iter()
                .map(|column| column.value(values))
                .collect::<Vec<_>>(),
            [
                Some(1.0),
                Some(2.0),
                Some(3.0),
                Some(4.0),
                Some(5.0),
                Some(6.0),
            ]
        );
    }

    #[test]
    fn benchmark_formatter_uses_symbol_only_and_dash_for_missing() {
        assert_eq!(
            format_rs_benchmark(Some(&crate::Security::new(crate::Market::Us, "SMH"))),
            "SMH"
        );
        assert_eq!(format_rs_benchmark(None), "-");
    }

    #[test]
    fn formatter_handles_sign_zero_and_missing() {
        assert_eq!(format_rs_window(Some(0.12)), "+0.12");
        assert_eq!(format_rs_window(Some(-0.35)), "-0.35");
        assert_eq!(format_rs_window(Some(0.0)), " 0.00");
        assert_eq!(format_rs_window(None), "   --");
    }
}
