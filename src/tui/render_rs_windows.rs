use crate::tui::relative_strength::RelativeStrengthWindows;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RsWindowColumn {
    One,
    Five,
    Fifteen,
}

impl RsWindowColumn {
    pub fn header(self) -> &'static str {
        match self {
            Self::One => "RS1m",
            Self::Five => "RS5m",
            Self::Fifteen => "RS15m",
        }
    }
    pub fn value(self, windows: RelativeStrengthWindows) -> Option<f64> {
        match self {
            Self::One => windows.rs_1m_pp,
            Self::Five => windows.rs_5m_pp,
            Self::Fifteen => windows.rs_15m_pp,
        }
    }
}

pub(super) fn watchlist_rs_columns(width: u16) -> &'static [RsWindowColumn] {
    use RsWindowColumn::*;
    if width >= super::RS_SHOW_ALL_MIN_WIDTH {
        &[One, Five, Fifteen]
    } else if width >= super::RS_SHOW_5M_15M_MIN_WIDTH {
        &[Five, Fifteen]
    } else if width >= super::RS_SHOW_5M_MIN_WIDTH {
        &[Five]
    } else {
        &[]
    }
}

pub(super) fn format_rs_window(value: Option<f64>) -> String {
    match value.filter(|value| value.is_finite()) {
        Some(value) => format!("{value:+.2}"),
        None => "     --".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn width_degrades_columns_deterministically() {
        assert_eq!(watchlist_rs_columns(80).len(), 3);
        assert_eq!(
            watchlist_rs_columns(68),
            &[RsWindowColumn::Five, RsWindowColumn::Fifteen]
        );
        assert_eq!(watchlist_rs_columns(55), &[RsWindowColumn::Five]);
        assert!(watchlist_rs_columns(54).is_empty());
    }

    #[test]
    fn formatter_handles_sign_zero_and_missing() {
        assert_eq!(format_rs_window(Some(0.12)), "+0.12");
        assert_eq!(format_rs_window(Some(-0.35)), "-0.35");
        assert_eq!(format_rs_window(Some(0.0)), "+0.00");
        assert_eq!(format_rs_window(None), "     --");
    }
}
