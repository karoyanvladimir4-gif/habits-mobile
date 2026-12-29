//! Useful / neutral / wasted time tracking.

use std::sync::Arc;

use chrono::NaiveDate;
use habits_analytics::time_distribution::{TimeDistribution, time_distribution};
use habits_domain::ports::{Clock, TimeEntryRepository};
use habits_domain::range::DateRange;
use habits_domain::time_entry::{TimeCategory, TimeEntry};
use habits_domain::values::Minutes;

use crate::error::{AppError, AppResult};

#[derive(Clone)]
pub struct TimeTrackingService {
    entries: Arc<dyn TimeEntryRepository>,
    clock: Arc<dyn Clock>,
}

impl TimeTrackingService {
    #[must_use]
    pub fn new(entries: Arc<dyn TimeEntryRepository>, clock: Arc<dyn Clock>) -> Self {
        Self { entries, clock }
    }

    pub fn log_time(
        &self,
        date: NaiveDate,
        category: TimeCategory,
        activity: &str,
        minutes: u32,
        note: &str,
    ) -> AppResult<TimeEntry> {
        let entry = TimeEntry::new(
            date,
            category,
            activity,
            Minutes::new(minutes)?,
            note,
            self.clock.now_utc(),
        )?;
        self.entries.upsert(&entry)?;
        Ok(entry)
    }

    /// Updates an existing entry in place, keeping its id and creation time.
    pub fn update_time(
        &self,
        id: habits_domain::ids::TimeEntryId,
        date: NaiveDate,
        category: TimeCategory,
        activity: &str,
        minutes: u32,
        note: &str,
    ) -> AppResult<TimeEntry> {
        let mut entry = self
            .entries
            .find(id)?
            .ok_or_else(|| AppError::NotFound(format!("time entry {id}")))?;
        entry.edit(date, category, activity, Minutes::new(minutes)?, note)?;
        self.entries.upsert(&entry)?;
        Ok(entry)
    }

    pub fn entries(&self, range: DateRange) -> AppResult<Vec<TimeEntry>> {
        Ok(self.entries.list_between(range)?)
    }

    pub fn distribution(&self, range: DateRange) -> AppResult<TimeDistribution> {
        Ok(time_distribution(&self.entries.list_between(range)?))
    }

    pub fn delete(&self, id: habits_domain::ids::TimeEntryId) -> AppResult<bool> {
        Ok(self.entries.delete(id)?)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chrono::{NaiveDate, TimeZone, Utc};

    use super::*;
    use crate::test_support::{FakeTimeEntryRepository, fake_clock};

    fn date() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 2, 1).unwrap()
    }

    fn service() -> (TimeTrackingService, Arc<FakeTimeEntryRepository>) {
        let entries = Arc::new(FakeTimeEntryRepository::default());
        let clock = fake_clock(Utc.with_ymd_and_hms(2026, 2, 1, 12, 0, 0).unwrap(), date());
        (TimeTrackingService::new(entries.clone(), clock), entries)
    }

    #[test]
    fn distribution_sums_logged_time() {
        let (service, _) = service();
        service
            .log_time(date(), TimeCategory::Useful, "Чтение", 30, "")
            .unwrap();
        service
            .log_time(date(), TimeCategory::Wasted, "Лента", 15, "")
            .unwrap();
        let distribution = service.distribution(DateRange::single(date())).unwrap();
        assert_eq!(distribution.useful_minutes, 30);
        assert_eq!(distribution.wasted_minutes, 15);
        assert_eq!(distribution.total_minutes, 45);
    }

    #[test]
    fn invalid_minutes_are_rejected() {
        let (service, _) = service();
        assert!(
            service
                .log_time(date(), TimeCategory::Useful, "Чтение", 0, "")
                .is_err()
        );
        assert!(
            service
                .log_time(date(), TimeCategory::Useful, "Чтение", 1441, "")
                .is_err()
        );
    }

    #[test]
    fn entries_can_be_deleted() {
        let (service, _) = service();
        let entry = service
            .log_time(date(), TimeCategory::Neutral, "Прогулка", 20, "")
            .unwrap();
        assert!(service.delete(entry.id).unwrap());
        assert_eq!(
            service.entries(DateRange::single(date())).unwrap(),
            Vec::new()
        );
    }

    #[test]
    fn update_time_keeps_identity_and_validates() {
        let (service, _) = service();
        let entry = service
            .log_time(date(), TimeCategory::Useful, "Чтение", 30, "")
            .unwrap();
        let updated = service
            .update_time(entry.id, date(), TimeCategory::Wasted, "Лента", 45, "вечер")
            .unwrap();
        assert_eq!(updated.id, entry.id);
        assert_eq!(updated.created_at, entry.created_at);
        assert_eq!(updated.minutes.value(), 45);
        assert_eq!(updated.category, TimeCategory::Wasted);
        assert!(
            service
                .update_time(entry.id, date(), TimeCategory::Useful, "  ", 10, "")
                .is_err()
        );
        assert!(
            service
                .update_time(entry.id, date(), TimeCategory::Useful, "Чтение", 0, "")
                .is_err()
        );
        assert_eq!(
            service.entries(DateRange::single(date())).unwrap()[0].activity,
            "Лента"
        );
    }
}
