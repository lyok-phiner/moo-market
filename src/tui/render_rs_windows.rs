use crate::tui::relative_strength::RelativeStrengthWindows;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RsWindowColumn {
    Current,
    One,
    Five,
}

impl RsWindowColumn {
    pub fn header(self) -> &'static str {
        match self {
            Self::Current => "RS",
            Self::One => "1m",
            Self::Five => "5m",
        }
    }
    pub fn value(self, values: RelativeStrengthWindows) -> Option<f64> {
        match self {
            Self::Current => values.current_pp,
            Self::One => values.rs_1m_pp,
            Self::Five => values.rs_5m_pp,
        }
    }
}

pub(super) fn watchlist_rs_columns(width: u16) -> &'static [RsWindowColumn] {
    use RsWindowColumn::*;
    if width >= super::RS_SHOW_ALL_MIN_WIDTH {
        &[Current, One, Five]
    } else if width >= super::RS_SHOW_CURRENT_1M_MIN_WIDTH {
        &[Current, One]
    } else if width >= super::RS_SHOW_CURRENT_MIN_WIDTH {
        &[Current]
    } else {
        &[]
    }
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
    fn width_degradation_hides_five_then_one_then_current() {
        use RsWindowColumn::*;
        assert_eq!(
            watchlist_rs_columns(super::super::RS_SHOW_ALL_MIN_WIDTH),
            &[Current, One, Five]
        );
        assert_eq!(
            watchlist_rs_columns(super::super::RS_SHOW_CURRENT_1M_MIN_WIDTH),
            &[Current, One]
        );
        assert_eq!(
            watchlist_rs_columns(super::super::RS_SHOW_CURRENT_MIN_WIDTH),
            &[Current]
        );
        assert!(watchlist_rs_columns(super::super::RS_SHOW_CURRENT_MIN_WIDTH - 1).is_empty());
    }

    #[test]
    fn headers_and_values_follow_required_order() {
        let columns = watchlist_rs_columns(super::super::RS_SHOW_ALL_MIN_WIDTH);
        assert_eq!(
            columns
                .iter()
                .map(|column| column.header())
                .collect::<Vec<_>>(),
            ["RS", "1m", "5m"]
        );
        let values = RelativeStrengthWindows {
            current_pp: Some(1.0),
            rs_1m_pp: Some(2.0),
            rs_5m_pp: Some(3.0),
            rs_15m_pp: Some(4.0),
            rs_60m_pp: Some(5.0),
        };
        assert_eq!(
            columns
                .iter()
                .map(|column| column.value(values))
                .collect::<Vec<_>>(),
            [Some(1.0), Some(2.0), Some(3.0)]
        );
    }

    #[test]
    fn formatter_handles_sign_zero_and_missing() {
        assert_eq!(format_rs_window(Some(0.12)), "+0.12");
        assert_eq!(format_rs_window(Some(-0.35)), "-0.35");
        assert_eq!(format_rs_window(Some(0.0)), " 0.00");
        assert_eq!(format_rs_window(None), "   --");
    }
}
