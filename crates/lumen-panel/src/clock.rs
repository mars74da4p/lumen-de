//! Clock formatting and minute-boundary scheduling.

use std::time::{Duration, Instant};

use chrono::format::{Item, StrftimeItems};
use chrono::{DateTime, Local, TimeZone, Timelike};

/// Format used when the configured clock format is empty or invalid.
pub const DEFAULT_FORMAT: &str = "%H:%M";
/// Date format used when `date_format` is invalid.
pub const DEFAULT_DATE_FORMAT: &str = "%d.%m.%Y";

/// Returns `true` when `format` is a non-empty valid `strftime` pattern.
#[must_use]
pub fn is_valid_format(format: &str) -> bool {
    !format.is_empty() && !StrftimeItems::new(format).any(|item| matches!(item, Item::Error))
}

/// Formats `now` with `format`, falling back to `fallback` when the pattern
/// is empty or invalid (avoids chrono panicking on bad user input).
pub fn format_with_fallback<Tz>(now: &DateTime<Tz>, format: &str, fallback: &str) -> String
where
    Tz: TimeZone,
    Tz::Offset: std::fmt::Display,
{
    let format = if is_valid_format(format) {
        format
    } else {
        fallback
    };
    now.format(format).to_string()
}

/// Formats `now` with `format`, falling back to [`DEFAULT_FORMAT`] when the
/// pattern is empty or invalid.
pub fn format_time<Tz>(now: &DateTime<Tz>, format: &str) -> String
where
    Tz: TimeZone,
    Tz::Offset: std::fmt::Display,
{
    format_with_fallback(now, format, DEFAULT_FORMAT)
}

/// Time left until the next whole minute.
#[must_use]
pub fn duration_until_next_minute_at(second: u32, nanosecond: u32) -> Duration {
    let elapsed =
        Duration::from_secs(u64::from(second)) + Duration::from_nanos(u64::from(nanosecond));
    Duration::from_secs(60).saturating_sub(elapsed)
}

/// Time left until the next whole minute of local time.
#[must_use]
pub fn duration_until_next_minute(now: &DateTime<Local>) -> Duration {
    duration_until_next_minute_at(now.second(), now.nanosecond())
}

/// Monotonic deadline for the next minute boundary.
#[must_use]
pub fn next_deadline(now: &DateTime<Local>) -> Instant {
    Instant::now() + duration_until_next_minute(now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    fn fixed_time(second: u32, nanosecond: u32) -> DateTime<FixedOffset> {
        FixedOffset::east_opt(0)
            .unwrap()
            .with_ymd_and_hms(2026, 12, 29, 12, 34, second)
            .single()
            .unwrap()
            .with_nanosecond(nanosecond)
            .unwrap()
    }

    #[test]
    fn formats_configured_pattern() {
        let now = fixed_time(5, 0);
        assert_eq!(format_time(&now, "%H:%M"), "12:34");
        assert_eq!(format_time(&now, "%H:%M:%S"), "12:34:05");
        assert_eq!(format_time(&now, "%d.%m.%Y"), "29.12.2026");
    }

    #[test]
    fn falls_back_on_invalid_or_empty_format() {
        let now = fixed_time(5, 0);
        assert_eq!(format_time(&now, ""), "12:34");
        assert_eq!(format_time(&now, "%Q"), "12:34");
        assert_eq!(
            format_with_fallback(&now, "%Q", DEFAULT_DATE_FORMAT),
            "29.12.2026"
        );
        assert!(!is_valid_format("%Q"));
        assert!(!is_valid_format(""));
        assert!(is_valid_format("%H:%M"));
    }

    #[test]
    fn computes_time_to_next_minute_boundary() {
        assert_eq!(duration_until_next_minute_at(0, 0), Duration::from_secs(60));
        assert_eq!(duration_until_next_minute_at(59, 0), Duration::from_secs(1));
        assert_eq!(
            duration_until_next_minute_at(59, 750_000_000),
            Duration::from_millis(250)
        );
        assert_eq!(
            duration_until_next_minute_at(30, 0),
            Duration::from_secs(30)
        );
    }

    #[test]
    fn local_time_conversion_matches_helper() {
        let now = Local::now();
        let wait = duration_until_next_minute(&now);
        assert!(wait > Duration::ZERO && wait <= Duration::from_secs(60));
    }
}
