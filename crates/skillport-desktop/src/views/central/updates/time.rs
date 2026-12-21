//! Localized formatting for Update Center's `last refreshed` timestamp.

use chrono::{DateTime, TimeZone};
use std::fmt::Display;

/// Format an RFC3339 inventory `generated_at` timestamp into a short local
/// `YYYY-MM-DD HH:mm` string. Returns the original input unchanged if parsing
/// fails so the UI never displays an empty timestamp label.
pub fn format_last_refreshed(raw: &str) -> String {
    format_last_refreshed_in_tz(raw, &chrono::Local)
}

fn format_last_refreshed_in_tz<Tz: TimeZone>(raw: &str, tz: &Tz) -> String
where
    Tz::Offset: Display,
{
    DateTime::parse_from_rfc3339(raw)
        .map(|dt| dt.with_timezone(tz).format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_else(|_| raw.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    #[test]
    fn formats_rfc3339_with_nanoseconds_utc_and_offsets_into_target_timezone() {
        let plus_eight = FixedOffset::east_opt(8 * 3600).unwrap();
        let minus_five = FixedOffset::west_opt(5 * 3600).unwrap();

        // UTC with 9-digit nanoseconds and explicit +00:00 offset
        assert_eq!(
            format_last_refreshed_in_tz("2026-12-21T10:49:12.618168200+00:00", &plus_eight),
            "2026-12-21 18:49"
        );
        assert_eq!(
            format_last_refreshed_in_tz("2026-12-21T10:49:12.618168200+00:00", &minus_five),
            "2026-12-21 05:49"
        );

        // Trailing Z crossing midnight into the next local calendar day
        assert_eq!(
            format_last_refreshed_in_tz("2026-12-21T23:30:00Z", &plus_eight),
            "2026-12-22 07:30"
        );

        // Positive offset and negative half-hour offset with fractional seconds
        assert_eq!(
            format_last_refreshed_in_tz("2026-12-21T18:49:12+08:00", &minus_five),
            "2026-12-21 05:49"
        );
        assert_eq!(
            format_last_refreshed_in_tz("2026-12-21T05:19:12.123-05:30", &plus_eight),
            "2026-12-21 18:49"
        );
    }

    #[test]
    fn public_formatter_outputs_short_local_format_and_falls_back_on_invalid_input() {
        let valid = "2026-12-21T10:49:12.618168200+00:00";
        let formatted = format_last_refreshed(valid);
        assert_eq!(
            formatted.len(),
            16,
            "expected YYYY-MM-DD HH:mm, got {formatted:?}"
        );
        assert_eq!(&formatted[4..5], "-");
        assert_eq!(&formatted[7..8], "-");
        assert_eq!(&formatted[10..11], " ");
        assert_eq!(&formatted[13..14], ":");
        assert!(
            formatted
                .chars()
                .enumerate()
                .all(|(idx, ch)| matches!(idx, 4 | 7 | 10 | 13) || ch.is_ascii_digit()),
            "expected digits outside separators, got {formatted:?}"
        );
        assert_ne!(formatted, valid);

        assert_eq!(format_last_refreshed("2026-01-02"), "2026-01-02");
        assert_eq!(format_last_refreshed("not-a-timestamp"), "not-a-timestamp");
        assert_eq!(format_last_refreshed(""), "");
    }
}
