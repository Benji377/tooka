//! Date parsing utilities for Tooka.
//!
//! Supports both absolute dates (RFC3339 format) and relative dates
//! like "now", "-7d", "+2w", etc.

use jiff::{
    SignedDuration, Timestamp, ZonedDateTime,
    civil::{Date, DateTime, Time},
    fmt::temporal::Pieces,
    tz::Offset,
};

/// Parses a date string that can be either:
/// - RFC3339 format (e.g., "2025-06-20T00:00:00Z")
/// - ISO 8601 date format (e.g., "2025-06-20")
/// - Relative format (e.g., "now", "-7d", "+2w", "-1m", "+3y")
///
/// The result is in UTC. It is a [`DateTime`] and not a [`Timestamp`] because
/// timestamps end at 9999-12-30, which would reject the common "no end date"
/// value 9999-12-31.
pub fn parse_date(date_str: &str) -> Result<DateTime, String> {
    let date_str = date_str.trim();

    // Handle "now" keyword
    if date_str.eq_ignore_ascii_case("now") {
        return Ok(now_utc());
    }

    // Try to parse as RFC3339 first
    if let Some(dt) = parse_rfc3339_utc(date_str) {
        return Ok(dt);
    }

    // Try to parse as ISO 8601 date (YYYY-MM-DD)
    if let Ok(date) = Date::strptime("%Y-%m-%d", date_str) {
        return Ok(date.to_datetime(Time::midnight()));
    }

    // Try to parse as relative date
    if let Ok(dt) = parse_relative_date(date_str) {
        return Ok(dt);
    }

    Err(format!(
        "Invalid date format: '{date_str}'. Expected RFC3339, ISO 8601 (YYYY-MM-DD), or relative format (e.g., 'now', '-7d', '+2w')"
    ))
}

/// Formats a point in time as RFC 3339 with its UTC offset, without the
/// `[Europe/Berlin]` suffix that jiff's `Display` adds.
pub(crate) fn to_rfc3339(time: &ZonedDateTime) -> String {
    time.timestamp()
        .display_with_offset(time.offset())
        .to_string()
}

fn now_utc() -> DateTime {
    Offset::UTC.to_datetime(Timestamp::now())
}

/// Parses a date and time with a UTC offset and converts it to UTC.
fn parse_rfc3339_utc(date_str: &str) -> Option<DateTime> {
    let pieces = Pieces::parse(date_str).ok()?;
    let offset = pieces.to_numeric_offset()?;
    let local = pieces.date().to_datetime(pieces.time()?);
    Some(local.saturating_sub(SignedDuration::from_secs(offset.seconds().into())))
}

/// Parses relative date formats like "-7d", "+2w", "-1m", "+3y"
fn parse_relative_date(date_str: &str) -> Result<DateTime, String> {
    const HOUR: i64 = 60 * 60;
    const DAY: i64 = 24 * HOUR;

    let date_str = date_str.trim();

    // Must start with + or - for relative dates
    let (is_negative, rest) = if let Some(rest) = date_str.strip_prefix('+') {
        (false, rest)
    } else if let Some(rest) = date_str.strip_prefix('-') {
        (true, rest)
    } else {
        return Err("Relative dates must start with + or -".to_string());
    };

    // Parse the number and unit
    let mut chars = rest.chars();
    let Some(unit_char) = chars.next_back() else {
        return Err("Empty relative date".to_string());
    };
    let number_str = chars.as_str();

    let number: i64 = number_str
        .parse()
        .map_err(|_| format!("Invalid number in relative date: '{number_str}'"))?;

    let unit_seconds = match unit_char.to_ascii_lowercase() {
        'd' => DAY,
        'w' => 7 * DAY,
        'm' => 30 * DAY,  // Approximate month as 30 days
        'y' => 365 * DAY, // Approximate year as 365 days
        'h' => HOUR,
        's' => 1,
        _ => {
            return Err(format!(
                "Invalid time unit '{unit_char}'. Supported units: d (days), w (weeks), m (months), y (years), h (hours), s (seconds)"
            ));
        }
    };

    number
        .checked_mul(if is_negative {
            -unit_seconds
        } else {
            unit_seconds
        })
        .and_then(|secs| now_utc().checked_add(SignedDuration::from_secs(secs)).ok())
        .ok_or_else(|| format!("Relative date out of range: '{date_str}'"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Asserts that `input` means "now plus `days` days".
    fn assert_days_from_now(input: &str, days: i64) {
        let expected = now_utc()
            .checked_add(SignedDuration::from_hours(24 * days))
            .unwrap();
        let difference = parse_date(input).unwrap().duration_since(expected);
        // Allow for small time differences due to test execution time
        assert!(difference.abs() < SignedDuration::from_secs(2));
    }

    #[test]
    fn test_parse_rfc3339() {
        let result = parse_date("2025-06-20T12:00:00Z");
        assert!(result.is_ok());
        let dt = result.unwrap();
        assert_eq!(dt.year(), 2025);
        assert_eq!(dt.month(), 6);
        assert_eq!(dt.day(), 20);
    }

    #[test]
    fn test_parse_iso_date() {
        let result = parse_date("2025-06-20");
        assert!(result.is_ok());
        let dt = result.unwrap();
        assert_eq!(dt.year(), 2025);
        assert_eq!(dt.month(), 6);
        assert_eq!(dt.day(), 20);
        assert_eq!(dt.hour(), 0);
        assert_eq!(dt.minute(), 0);
        assert_eq!(dt.second(), 0);
    }

    #[test]
    fn test_parse_now() {
        let result = parse_date("now");
        assert!(result.is_ok());

        let result = parse_date("NOW");
        assert!(result.is_ok());
    }

    #[test]
    fn test_parse_relative_days() {
        assert_days_from_now("-7d", -7);
    }

    #[test]
    fn test_parse_relative_weeks() {
        assert_days_from_now("+2w", 14);
    }

    #[test]
    fn test_parse_relative_months() {
        assert_days_from_now("-1m", -30);
    }

    #[test]
    fn test_parse_relative_years() {
        assert_days_from_now("+1y", 365);
    }

    #[test]
    fn test_invalid_formats() {
        assert!(parse_date("invalid").is_err());
        assert!(parse_date("7d").is_err()); // Missing sign
        assert!(parse_date("-7x").is_err()); // Invalid unit
        assert!(parse_date("-").is_err()); // Missing number and unit
        assert!(parse_date("-abc").is_err()); // Invalid number
    }

    #[test]
    fn offsets_are_converted_to_utc() {
        let dt = parse_date("2025-06-20T01:30:00+02:00").unwrap();
        assert_eq!(dt.to_string(), "2025-06-19T23:30:00");
    }

    #[test]
    fn the_last_supported_day_is_a_valid_date() {
        for input in ["9999-12-31", "9999-12-31T23:59:59Z"] {
            assert_eq!(parse_date(input).unwrap().day(), 31, "{input}");
        }
    }

    #[test]
    fn a_date_and_time_needs_an_offset() {
        assert!(parse_date("2025-06-20T12:00:00").is_err());
    }

    #[test]
    fn odd_relative_dates_are_errors_and_do_not_panic() {
        for input in ["-7µ", "+99999999y", "-9223372036854775807w"] {
            assert!(parse_date(input).is_err(), "{input}");
        }
    }
}
