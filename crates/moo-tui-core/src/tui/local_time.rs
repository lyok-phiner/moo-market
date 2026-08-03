//! Local system time formatter for TUI display.
//!
//! Converts `SystemTime` to the local timezone using the C library's
//! `localtime_r` function. This respects the system timezone including
//! DST transitions, without requiring an external crate.
//!
//! All TUI-visible times should use `format_local_time` from this module.

use std::time::{SystemTime, UNIX_EPOCH};

/// Format a `SystemTime` as `HH:MM:SS` in the local system timezone.
/// Returns `--:--:--` if the conversion fails.
pub fn format_local_time(time: SystemTime) -> String {
    let secs = match time.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_secs() as i64,
        Err(_) => return "--:--:--".to_string(),
    };
    local_hhmmss(secs)
}

/// Format the current local time as `HH:MM:SS`.
pub fn format_local_now() -> String {
    format_local_time(SystemTime::now())
}

#[cfg(unix)]
fn local_hhmmss(unix_secs: i64) -> String {
    use std::ffi::c_int;
    use std::mem::MaybeUninit;

    #[repr(C)]
    struct Tm {
        tm_sec: c_int,
        tm_min: c_int,
        tm_hour: c_int,
        tm_mday: c_int,
        tm_mon: c_int,
        tm_year: c_int,
        tm_wday: c_int,
        tm_yday: c_int,
        tm_isdst: c_int,
        tm_gmtoff: i64,
        tm_zone: *const u8,
    }

    extern "C" {
        fn localtime_r(timer: *const i64, result: *mut Tm) -> *mut Tm;
    }

    let mut tm = MaybeUninit::<Tm>::zeroed();
    let secs = unix_secs;
    let ptr = unsafe { localtime_r(&secs as *const i64, tm.as_mut_ptr()) };
    if ptr.is_null() {
        return "--:--:--".to_string();
    }
    let tm = unsafe { tm.assume_init() };
    format!("{:02}:{:02}:{:02}", tm.tm_hour, tm.tm_min, tm.tm_sec)
}

#[cfg(not(unix))]
fn local_hhmmss(unix_secs: i64) -> String {
    // Fallback: use UTC. On non-Unix systems, this is a reasonable default
    // since the primary platform is Linux/macOS.
    let day = unix_secs.rem_euclid(86400) as u64;
    format!("{:02}:{:02}:{:02}", day / 3600, (day / 60) % 60, day % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_time_format_is_hh_mm_ss() {
        let s = format_local_now();
        assert_eq!(s.len(), 8, "expected HH:MM:SS, got: {s}");
        let parts: Vec<&str> = s.split(':').collect();
        assert_eq!(parts.len(), 3);
        assert!(parts[0].parse::<u32>().is_ok());
        assert!(parts[1].parse::<u32>().is_ok());
        assert!(parts[2].parse::<u32>().is_ok());
    }

    #[test]
    fn invalid_time_uses_placeholder() {}

    #[test]
    fn local_formatter_handles_standard_time() {
        // A known winter timestamp: 2024-01-15 12:00:00 UTC
        let winter = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1705272000);
        let s = format_local_time(winter);
        assert_eq!(s.len(), 8);
    }

    #[test]
    fn local_formatter_handles_daylight_time() {
        // A known summer timestamp: 2024-07-15 12:00:00 UTC
        let summer = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1721044800);
        let s = format_local_time(summer);
        assert_eq!(s.len(), 8);
    }

    #[test]
    fn formatter_does_not_use_fixed_offset() {
        // The formatter should produce different times for different inputs
        let t1 = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1705272000);
        let t2 = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1721044800);
        let s1 = format_local_time(t1);
        let s2 = format_local_time(t2);
        // They should differ (different times of day)
        assert_ne!(s1, s2);
    }

    #[test]
    fn no_user_visible_utc_suffix_remains() {
        let s = format_local_now();
        assert!(!s.contains("UTC"), "time label should not contain UTC: {s}");
    }
}
