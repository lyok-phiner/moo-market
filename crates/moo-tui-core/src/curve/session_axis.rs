//! RS Curve Visualization — Session Axis.
//!
//! Session date and minute types, conversion helpers.
//! No renderer or TUI dependency.

use crate::curve::CurveProviderError;

/// A trading session date.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SessionDate {
    pub year: i32,
    pub month: u8,
    pub day: u8,
}

/// A minute within the regular trading session (0..389).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SessionMinute(pub u16);

impl SessionMinute {
    pub fn try_new(value: u16) -> Result<Self, CurveProviderError> {
        if value < 390 {
            Ok(Self(value))
        } else {
            Err(CurveProviderError::OutOfRangeSessionIndex(value))
        }
    }
    pub fn as_u16(self) -> u16 {
        self.0
    }
    pub fn as_usize(self) -> usize {
        self.0 as usize
    }
}

/// Convert a wall-clock minute (09:30 → 0, 15:59 → 389) to session index.
pub fn session_index_for_minute(hour: u8, minute: u8) -> Result<u16, CurveProviderError> {
    let total = hour as u16 * 60 + minute as u16;
    if !(570..=959).contains(&total) {
        return Err(CurveProviderError::OutOfRangeSessionIndex(total));
    }
    Ok(total - 570)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nine_thirty_is_zero() {
        assert_eq!(session_index_for_minute(9, 30).unwrap(), 0);
    }
    #[test]
    fn nine_thirty_one_is_one() {
        assert_eq!(session_index_for_minute(9, 31).unwrap(), 1);
    }
    #[test]
    fn noon_is_150() {
        assert_eq!(session_index_for_minute(12, 0).unwrap(), 150);
    }
    #[test]
    fn three_fifty_nine_is_389() {
        assert_eq!(session_index_for_minute(15, 59).unwrap(), 389);
    }
    #[test]
    fn before_open_rejected() {
        assert!(session_index_for_minute(9, 29).is_err());
    }
    #[test]
    fn after_close_rejected() {
        assert!(session_index_for_minute(16, 0).is_err());
    }
    #[test]
    fn valid_range_0_to_389() {
        for i in 0..390u16 {
            assert_eq!(SessionMinute::try_new(i).unwrap().as_u16(), i);
        }
    }
    #[test]
    fn out_of_range_rejected() {
        assert!(SessionMinute::try_new(390).is_err());
    }
}
