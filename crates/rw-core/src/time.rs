//! Timestamps, as RFC 3339 text in UTC: `2026-12-05T18:04:11Z`.
//!
//! RW writes the time into maps, brains, comments and its log. It needs only
//! this one form, so it carries no date library.

use std::time::{SystemTime, UNIX_EPOCH};

/// The time now.
pub fn now() -> String {
    rfc3339(SystemTime::now())
}

/// The time now, to the millisecond: `2026-12-05T18:04:11.250Z`. For things
/// that are listed in the order they were made, such as comments, where two
/// can be made within one second.
pub fn now_to_the_millisecond() -> String {
    let now = SystemTime::now();
    let millis = now.duration_since(UNIX_EPOCH).map_or(0, |since| since.subsec_millis());
    let seconds = rfc3339(now);
    format!("{}.{millis:03}Z", seconds.trim_end_matches('Z'))
}

/// A time as RFC 3339 text in UTC, to the second. A time before 1970 is
/// written as the start of 1970.
pub fn rfc3339(time: SystemTime) -> String {
    let seconds = time.duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs());
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    let (year, month, day) = civil_from_days(days as i64);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// The date a number of days after 1970-01-01, in the Gregorian calendar.
/// This is Howard Hinnant's `civil_from_days`.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * shifted_month + 2) / 5 + 1) as u32;
    let month = if shifted_month < 10 { shifted_month + 3 } else { shifted_month - 9 } as u32;
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn at(seconds: u64) -> String {
        rfc3339(UNIX_EPOCH + Duration::from_secs(seconds))
    }

    #[test]
    fn known_moments_are_written_as_rfc_3339() {
        assert_eq!(at(0), "1970-01-01T00:00:00Z");
        assert_eq!(at(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(at(1_700_000_000), "2023-11-14T22:13:20Z");
        assert_eq!(at(1_709_251_199), "2024-02-29T23:59:59Z");
        assert_eq!(at(1_709_251_200), "2024-03-01T00:00:00Z");
        assert_eq!(at(1_796_493_851), "2026-12-05T18:04:11Z");
        assert_eq!(at(4_102_444_800), "2100-01-01T00:00:00Z");
        assert_eq!(at(4_107_542_400), "2100-03-01T00:00:00Z");
    }

    #[test]
    fn a_time_to_the_millisecond_sorts_as_text_in_the_order_it_was_taken() {
        let first = now_to_the_millisecond();
        std::thread::sleep(Duration::from_millis(3));
        let second = now_to_the_millisecond();
        assert_eq!(first.len(), 24, "{first}");
        assert!(first.ends_with('Z') && first.as_bytes()[19] == b'.', "{first}");
        assert!(first < second, "{first} then {second}");
    }

    #[test]
    fn now_has_the_same_shape() {
        let now = now();
        assert_eq!(now.len(), 20);
        assert!(now.ends_with('Z') && now.as_bytes()[10] == b'T', "{now}");
    }
}
