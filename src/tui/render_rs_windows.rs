use crate::tui::relative_strength::RelativeStrengthWindows;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RsWindowColumn {
    Current,
    One,
    Five,
    Fifteen,
    Sixty,
}

impl RsWindowColumn {
    pub fn header(self) -> &'static str {
        match self {
            Self::Current => "RS",
            Self::One => "RS1m",
            Self::Five => "RS5m",
            Self::Fifteen => "RS15m",
            Self::Sixty => "RS60m",
        }
    }
    pub fn value(self, values: RelativeStrengthWindows) -> Option<f64> {
        match self {
            Self::Current => values.current_pp,
            Self::One => values.rs_1m_pp,
            Self::Five => values.rs_5m_pp,
            Self::Fifteen => values.rs_15m_pp,
            Self::Sixty => values.rs_60m_pp,
        }
    }
}

pub(super) fn watchlist_rs_columns(width: u16) -> &'static [RsWindowColumn] {
    use RsWindowColumn::*;
    if width >= super::RS_SHOW_ALL_MIN_WIDTH {
        &[Current, One, Five, Fifteen, Sixty]
    } else if width >= super::RS_SHOW_CURRENT_5M_15M_60M_MIN_WIDTH {
        &[Current, Five, Fifteen, Sixty]
    } else if width >= super::RS_SHOW_CURRENT_5M_15M_MIN_WIDTH {
        &[Current, Five, Fifteen]
    } else if width >= super::RS_SHOW_CURRENT_5M_MIN_WIDTH {
        &[Current, Five]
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
    fn width_degradation_prioritizes_current_then_five_fifteen_sixty() {
        use RsWindowColumn::*;
        assert_eq!(
            watchlist_rs_columns(super::super::RS_SHOW_ALL_MIN_WIDTH),
            &[Current, One, Five, Fifteen, Sixty]
        );
        assert_eq!(
            watchlist_rs_columns(super::super::RS_SHOW_CURRENT_5M_15M_60M_MIN_WIDTH),
            &[Current, Five, Fifteen, Sixty]
        );
        assert_eq!(
            watchlist_rs_columns(super::super::RS_SHOW_CURRENT_5M_15M_MIN_WIDTH),
            &[Current, Five, Fifteen]
        );
        assert_eq!(
            watchlist_rs_columns(super::super::RS_SHOW_CURRENT_5M_MIN_WIDTH),
            &[Current, Five]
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
            ["RS", "RS1m", "RS5m", "RS15m", "RS60m"]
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
            [Some(1.0), Some(2.0), Some(3.0), Some(4.0), Some(5.0)]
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
