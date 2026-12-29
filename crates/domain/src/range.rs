use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::error::DomainError;

/// Inclusive range of calendar dates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct DateRange {
    start: NaiveDate,
    end: NaiveDate,
}

impl DateRange {
    pub fn new(start: NaiveDate, end: NaiveDate) -> Result<Self, DomainError> {
        if start > end {
            return Err(DomainError::InvalidDateRange { start, end });
        }
        Ok(Self { start, end })
    }

    pub fn single(date: NaiveDate) -> Self {
        Self {
            start: date,
            end: date,
        }
    }

    /// Range covering a whole calendar month.
    pub fn month(year: i32, month: u32) -> Result<Self, DomainError> {
        let start =
            NaiveDate::from_ymd_opt(year, month, 1).ok_or(DomainError::InvalidDateRange {
                start: NaiveDate::MIN,
                end: NaiveDate::MAX,
            })?;
        let end = if month == 12 {
            NaiveDate::from_ymd_opt(year + 1, 1, 1)
        } else {
            NaiveDate::from_ymd_opt(year, month + 1, 1)
        }
        .and_then(|first_of_next| first_of_next.pred_opt())
        .ok_or(DomainError::InvalidDateRange {
            start,
            end: NaiveDate::MAX,
        })?;
        Self::new(start, end)
    }

    #[must_use]
    pub const fn start(self) -> NaiveDate {
        self.start
    }

    #[must_use]
    pub const fn end(self) -> NaiveDate {
        self.end
    }

    pub fn contains(self, date: NaiveDate) -> bool {
        self.start <= date && date <= self.end
    }

    /// Number of days in the range (both ends included).
    #[must_use]
    pub fn days(self) -> i64 {
        (self.end - self.start).num_days() + 1
    }

    #[must_use = "iterators are lazy and do nothing unless consumed"]
    pub fn iter_dates(self) -> impl Iterator<Item = NaiveDate> {
        self.start
            .iter_days()
            .take_while(move |date| *date <= self.end)
    }
}

#[cfg(test)]
mod tests {
    use chrono::NaiveDate;

    use super::*;

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).expect("valid date")
    }

    #[test]
    fn rejects_inverted_range() {
        let err = DateRange::new(date(2026, 2, 2), date(2026, 2, 1)).unwrap_err();
        assert!(matches!(err, DomainError::InvalidDateRange { .. }));
    }

    #[test]
    fn counts_days_inclusively() {
        let range = DateRange::new(date(2026, 2, 1), date(2026, 2, 3)).unwrap();
        assert_eq!(range.days(), 3);
        assert_eq!(range.iter_dates().count(), 3);
    }

    #[test]
    fn month_range_handles_leap_years_and_december() {
        let feb = DateRange::month(2024, 2).unwrap();
        assert_eq!(feb.days(), 29);
        assert_eq!(feb.end(), date(2024, 2, 29));

        let dec = DateRange::month(2026, 12).unwrap();
        assert_eq!(dec.end(), date(2026, 12, 31));
    }

    #[test]
    fn contains_checks_both_bounds() {
        let range = DateRange::new(date(2026, 2, 1), date(2026, 2, 3)).unwrap();
        assert!(range.contains(date(2026, 2, 1)));
        assert!(range.contains(date(2026, 2, 3)));
        assert!(!range.contains(date(2026, 2, 4)));
    }
}
