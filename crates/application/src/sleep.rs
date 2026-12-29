//! Sleep tracking use cases.

use std::sync::Arc;

use chrono::{DateTime, FixedOffset, NaiveDate};
use habits_domain::ids::SleepRecordId;
use habits_domain::ports::SleepRepository;
use habits_domain::range::DateRange;
use habits_domain::sleep::{SleepKind, SleepRecord};
use habits_domain::values::Rating;

use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogSleep {
    pub date: NaiveDate,
    pub kind: SleepKind,
    pub bedtime: DateTime<FixedOffset>,
    pub wake_time: DateTime<FixedOffset>,
    pub quality: u8,
    pub note: String,
    /// Period index within the day (`0` = primary night / first nap).
    pub slot: u32,
    /// Minutes to fall asleep after going to bed.
    pub latency_minutes: u16,
    /// Night awakenings count.
    pub awakenings: u16,
    /// Total minutes awake during the night.
    pub awakening_minutes: u16,
    /// Factors such as coffee, screen, sport, stress, late meal.
    pub factors: Vec<String>,
}

impl LogSleep {
    /// A primary record for `(date, kind)` (slot 0).
    #[must_use]
    pub fn primary(
        date: NaiveDate,
        kind: SleepKind,
        bedtime: DateTime<FixedOffset>,
        wake_time: DateTime<FixedOffset>,
        quality: u8,
        note: impl Into<String>,
    ) -> Self {
        Self {
            date,
            kind,
            bedtime,
            wake_time,
            quality,
            note: note.into(),
            slot: 0,
            latency_minutes: 0,
            awakenings: 0,
            awakening_minutes: 0,
            factors: Vec::new(),
        }
    }
}

#[derive(Clone)]
pub struct SleepService {
    sleep: Arc<dyn SleepRepository>,
}

impl SleepService {
    #[must_use]
    pub fn new(sleep: Arc<dyn SleepRepository>) -> Self {
        Self { sleep }
    }

    /// Creates or replaces the record for `(date, kind, slot)`.
    pub fn log_sleep(&self, command: &LogSleep) -> AppResult<SleepRecord> {
        let mut record = SleepRecord::new(
            command.date,
            command.kind,
            command.bedtime,
            command.wake_time,
            Rating::new(command.quality)?,
            &command.note,
        )?;
        record.slot = command.slot;
        record.set_context(
            command.latency_minutes,
            command.awakenings,
            command.awakening_minutes,
            &command.factors,
        )?;
        let conflicts = self.conflicts(&record)?;
        if !conflicts.is_empty() {
            return Err(AppError::invalid(
                "Этот период сна пересекается с уже записанным. Проверьте время начала и окончания.",
            ));
        }
        self.sleep.upsert(&record)?;
        self.sleep
            .list_for_date(command.date)?
            .into_iter()
            .find(|stored| stored.kind == command.kind && stored.slot == command.slot)
            .ok_or_else(|| AppError::NotFound("stored sleep record".to_owned()))
    }

    /// Existing records whose time window overlaps `candidate` (the same
    /// `(date, kind, slot)` is ignored because it will be replaced).
    pub fn conflicts(&self, candidate: &SleepRecord) -> AppResult<Vec<SleepRecord>> {
        let start = candidate
            .date
            .pred_opt()
            .unwrap_or(candidate.date)
            .max(candidate.bedtime.date_naive());
        let end = candidate
            .date
            .succ_opt()
            .unwrap_or(candidate.date)
            .max(candidate.wake_time.date_naive());
        let Ok(range) = DateRange::new(start.min(candidate.date), end.max(candidate.date)) else {
            return Ok(Vec::new());
        };
        Ok(self
            .sleep
            .list_between(range)?
            .into_iter()
            .filter(|record| {
                !(record.date == candidate.date
                    && record.kind == candidate.kind
                    && record.slot == candidate.slot)
            })
            .filter(|record| record.overlaps(candidate))
            .collect())
    }

    /// Paginated history, newest first, for the full sleep journal.
    pub fn history_page(
        &self,
        range: DateRange,
        offset: usize,
        limit: usize,
    ) -> AppResult<Vec<SleepRecord>> {
        let mut records = self.sleep.list_between(range)?;
        records.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| b.bedtime.cmp(&a.bedtime)));
        Ok(records.into_iter().skip(offset).take(limit).collect())
    }

    pub fn night(&self, date: NaiveDate) -> AppResult<Option<SleepRecord>> {
        Ok(self.sleep.find(date, SleepKind::Night)?)
    }

    pub fn nap(&self, date: NaiveDate) -> AppResult<Option<SleepRecord>> {
        Ok(self.sleep.find(date, SleepKind::Nap)?)
    }

    /// Every sleep period recorded for `date` (night first, then naps).
    pub fn records_on(&self, date: NaiveDate) -> AppResult<Vec<SleepRecord>> {
        Ok(self.sleep.list_for_date(date)?)
    }

    /// All naps of `date` ordered by period.
    pub fn naps_on(&self, date: NaiveDate) -> AppResult<Vec<SleepRecord>> {
        Ok(self
            .sleep
            .list_for_date(date)?
            .into_iter()
            .filter(|record| record.kind == SleepKind::Nap)
            .collect())
    }

    /// Slot for the next nap of `date`: reuses slot 0 unless several periods
    /// per day are enabled, in which case every nap gets its own slot.
    pub fn next_nap_slot(&self, date: NaiveDate, multiple_periods: bool) -> AppResult<u32> {
        if !multiple_periods {
            return Ok(0);
        }
        let naps = self.naps_on(date)?;
        let next = naps
            .iter()
            .map(|record| record.slot)
            .max()
            .map_or(0, |slot| slot.saturating_add(1));
        Ok(next)
    }

    pub fn history(&self, range: DateRange) -> AppResult<Vec<SleepRecord>> {
        Ok(self.sleep.list_between(range)?)
    }

    pub fn delete(&self, id: SleepRecordId) -> AppResult<bool> {
        Ok(self.sleep.delete(id)?)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chrono::{FixedOffset, NaiveDate, TimeZone};

    use super::*;
    use crate::test_support::FakeSleepRepository;

    fn offset() -> FixedOffset {
        FixedOffset::east_opt(3 * 3600).unwrap()
    }

    fn command(quality: u8) -> LogSleep {
        let date = NaiveDate::from_ymd_opt(2026, 2, 2).unwrap();
        LogSleep::primary(
            date,
            SleepKind::Night,
            offset().with_ymd_and_hms(2026, 2, 1, 23, 0, 0).unwrap(),
            offset().with_ymd_and_hms(2026, 2, 2, 7, 0, 0).unwrap(),
            quality,
            "",
        )
    }

    fn nap(slot: u32) -> LogSleep {
        let date = NaiveDate::from_ymd_opt(2026, 2, 2).unwrap();
        let start_hour = 14 + slot.min(5);
        LogSleep {
            date,
            kind: SleepKind::Nap,
            bedtime: offset()
                .with_ymd_and_hms(2026, 2, 2, start_hour, 0, 0)
                .unwrap(),
            wake_time: offset()
                .with_ymd_and_hms(2026, 2, 2, start_hour, 45, 0)
                .unwrap(),
            quality: 3,
            note: String::new(),
            slot,
            latency_minutes: 0,
            awakenings: 0,
            awakening_minutes: 0,
            factors: Vec::new(),
        }
    }

    #[test]
    fn logging_the_same_night_updates_the_record() {
        let repo = Arc::new(FakeSleepRepository::default());
        let service = SleepService::new(repo.clone());
        let first = service.log_sleep(&command(2)).unwrap();
        assert_eq!(first.duration_minutes(), 8 * 60);
        let second = service.log_sleep(&command(5)).unwrap();
        assert_eq!(repo.records.lock().unwrap().len(), 1);
        assert_eq!(second.quality.value(), 5);
        assert_eq!(
            service.night(first.date).unwrap().unwrap().quality.value(),
            5
        );
    }

    #[test]
    fn invalid_quality_is_rejected() {
        let service = SleepService::new(Arc::new(FakeSleepRepository::default()));
        assert!(service.log_sleep(&command(0)).is_err());
    }

    #[test]
    fn naps_are_separate_from_nights_and_can_be_deleted() {
        let repo = Arc::new(FakeSleepRepository::default());
        let service = SleepService::new(repo);
        let night = service.log_sleep(&command(4)).unwrap();
        let mut nap_command = command(3);
        nap_command.kind = SleepKind::Nap;
        nap_command.bedtime = offset().with_ymd_and_hms(2026, 2, 2, 14, 0, 0).unwrap();
        nap_command.wake_time = offset().with_ymd_and_hms(2026, 2, 2, 15, 0, 0).unwrap();
        service.log_sleep(&nap_command).unwrap();
        assert!(service.nap(night.date).unwrap().is_some());
        assert!(service.delete(night.id).unwrap());
        assert!(service.night(night.date).unwrap().is_none());
    }

    #[test]
    fn multiple_periods_are_stored_per_slot() {
        let repo = Arc::new(FakeSleepRepository::default());
        let service = SleepService::new(repo);
        service.log_sleep(&command(4)).unwrap();
        // Single-period mode always reuses slot 0.
        assert_eq!(service.next_nap_slot(command(3).date, false).unwrap(), 0);
        service.log_sleep(&nap(0)).unwrap();
        // Multiple periods: each new nap takes the next slot.
        assert_eq!(service.next_nap_slot(command(3).date, true).unwrap(), 1);
        let second = service.log_sleep(&nap(1)).unwrap();
        assert_eq!(second.slot, 1);
        assert_eq!(service.next_nap_slot(command(3).date, true).unwrap(), 2);
        // Day-in-review keeps every period while `nap()` returns the first.
        let all = service.records_on(command(3).date).unwrap();
        assert_eq!(all.len(), 3);
        assert_eq!(service.naps_on(command(3).date).unwrap().len(), 2);
        assert_eq!(service.nap(command(3).date).unwrap().unwrap().slot, 0);
        // Overwriting slot 1 replaces it instead of adding a third nap.
        let mut updated = nap(1);
        updated.quality = 5;
        service.log_sleep(&updated).unwrap();
        let naps = service.naps_on(command(3).date).unwrap();
        assert_eq!(naps.len(), 2);
        assert_eq!(naps[1].quality.value(), 5);
    }

    #[test]
    fn context_is_saved_and_overlaps_are_rejected() {
        let repo = Arc::new(FakeSleepRepository::default());
        let service = SleepService::new(repo);
        let mut first = command(4);
        first.latency_minutes = 25;
        first.awakenings = 2;
        first.awakening_minutes = 20;
        first.factors = vec!["кофе".into(), "экран".into()];
        let night = service.log_sleep(&first).unwrap();
        assert_eq!(night.latency_minutes, 25);
        assert_eq!(night.factors, vec!["кофе", "экран"]);
        assert_eq!(night.actual_sleep_minutes(), 8 * 60 - 45);

        let mut overlapping = nap(1);
        overlapping.bedtime = offset().with_ymd_and_hms(2026, 2, 2, 6, 30, 0).unwrap();
        overlapping.wake_time = offset().with_ymd_and_hms(2026, 2, 2, 7, 30, 0).unwrap();
        let error = service.log_sleep(&overlapping).unwrap_err();
        assert!(error.user_message().contains("пересекается"));
    }

    #[test]
    fn history_page_returns_newest_first_in_pages() {
        let repo = Arc::new(FakeSleepRepository::default());
        let service = SleepService::new(repo);
        service.log_sleep(&command(4)).unwrap();
        let mut second = command(5);
        second.date = NaiveDate::from_ymd_opt(2026, 2, 3).unwrap();
        second.bedtime = offset().with_ymd_and_hms(2026, 2, 2, 23, 0, 0).unwrap();
        second.wake_time = offset().with_ymd_and_hms(2026, 2, 3, 7, 0, 0).unwrap();
        service.log_sleep(&second).unwrap();
        let range = DateRange::new(
            NaiveDate::from_ymd_opt(2026, 2, 1).unwrap(),
            NaiveDate::from_ymd_opt(2026, 2, 3).unwrap(),
        )
        .unwrap();
        let page = service.history_page(range, 0, 1).unwrap();
        assert_eq!(page.len(), 1);
        assert_eq!(page[0].date, second.date);
        let page2 = service.history_page(range, 1, 1).unwrap();
        assert_eq!(page2[0].date, command(4).date);
    }
}
