//! Encoding of domain values into SQLite-friendly primitives.
//!
//! Dates are stored as `YYYY-MM-DD` (sortable and timezone-free), instants as
//! RFC 3339 with their original offset. Sleep records keep local offsets so
//! that wall-clock times survive DST and timezone changes.

use chrono::{DateTime, FixedOffset, NaiveDate, NaiveTime, SecondsFormat, Utc};
use habits_domain::RepositoryError;

pub(crate) fn date_to_db(value: NaiveDate) -> String {
    value.format("%Y-%m-%d").to_string()
}

pub(crate) fn date_from_db(value: &str) -> Result<NaiveDate, RepositoryError> {
    NaiveDate::parse_from_str(value, "%Y-%m-%d")
        .map_err(|error| RepositoryError::Storage(format!("invalid date {value:?}: {error}")))
}

pub(crate) fn instant_to_db(value: DateTime<Utc>) -> String {
    value.to_rfc3339_opts(SecondsFormat::Millis, true)
}

pub(crate) fn instant_from_db(value: &str) -> Result<DateTime<Utc>, RepositoryError> {
    DateTime::parse_from_rfc3339(value)
        .map(|instant| instant.with_timezone(&Utc))
        .map_err(|error| RepositoryError::Storage(format!("invalid instant {value:?}: {error}")))
}

pub(crate) fn fixed_offset_to_db(value: DateTime<FixedOffset>) -> String {
    value.to_rfc3339_opts(SecondsFormat::Secs, false)
}

pub(crate) fn fixed_offset_from_db(value: &str) -> Result<DateTime<FixedOffset>, RepositoryError> {
    DateTime::parse_from_rfc3339(value)
        .map(|instant| instant.fixed_offset())
        .map_err(|error| RepositoryError::Storage(format!("invalid instant {value:?}: {error}")))
}

pub(crate) fn optional_time_to_db(value: Option<NaiveTime>) -> Option<String> {
    value.map(|time| time.format("%H:%M:%S").to_string())
}

pub(crate) fn optional_time_from_db(
    value: Option<String>,
) -> Result<Option<NaiveTime>, RepositoryError> {
    value
        .map(|time| {
            NaiveTime::parse_from_str(&time, "%H:%M:%S").map_err(|error| {
                RepositoryError::Storage(format!("invalid time {time:?}: {error}"))
            })
        })
        .transpose()
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    #[test]
    fn dates_round_trip() {
        let date = NaiveDate::from_ymd_opt(2026, 2, 28).unwrap();
        assert_eq!(date_from_db(&date_to_db(date)).unwrap(), date);
    }

    #[test]
    fn utc_instants_round_trip() {
        let instant = Utc.with_ymd_and_hms(2026, 2, 28, 23, 59, 59).unwrap();
        let encoded = instant_to_db(instant);
        assert!(encoded.ends_with('Z'));
        assert_eq!(instant_from_db(&encoded).unwrap(), instant);
    }

    #[test]
    fn fixed_offsets_are_preserved() {
        let offset = FixedOffset::east_opt(3 * 3600).unwrap();
        let instant = offset.with_ymd_and_hms(2026, 3, 1, 8, 30, 0).unwrap();
        let decoded = fixed_offset_from_db(&fixed_offset_to_db(instant)).unwrap();
        assert_eq!(decoded.offset().local_minus_utc(), 3 * 3600);
        assert_eq!(decoded.naive_local(), instant.naive_local());
    }

    #[test]
    fn invalid_values_are_reported() {
        assert!(date_from_db("2026-13-01").is_err());
        assert!(instant_from_db("yesterday").is_err());
    }

    #[test]
    fn optional_times_round_trip() {
        let time = NaiveTime::from_hms_opt(20, 15, 0).unwrap();
        let encoded = optional_time_to_db(Some(time));
        assert_eq!(optional_time_from_db(encoded).unwrap(), Some(time));
        assert_eq!(optional_time_from_db(None).unwrap(), None);
    }
}
