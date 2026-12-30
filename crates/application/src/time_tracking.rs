//! Useful / neutral / wasted time tracking.

use std::collections::BTreeMap;
use std::sync::Arc;

use chrono::{DateTime, NaiveDate, Utc};
use habits_analytics::time_distribution::{TimeDistribution, time_distribution};
use habits_domain::ids::HabitId;
use habits_domain::ports::{Clock, TimeEntryRepository};
use habits_domain::range::DateRange;
use habits_domain::settings::TimeBudgetSettings;
use habits_domain::time_entry::{TimeCategory, TimeEntry};
use habits_domain::values::Minutes;

use crate::error::{AppError, AppResult};

/// An activity suggestion from the user's own history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivitySuggestion {
    pub activity: String,
    pub category: TimeCategory,
    pub uses: u32,
    pub total_minutes: u32,
}

/// A category whose tracked time exceeded its daily budget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BudgetWarning {
    pub category: TimeCategory,
    pub minutes: u32,
    pub budget_minutes: u32,
}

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
        self.log_time_detailed(
            date, category, activity, minutes, note, None, None, None, "", "",
        )
    }

    /// Logs tracked time with optional exact window, linked habit, project
    /// and interruption reason.
    #[allow(clippy::too_many_arguments)]
    pub fn log_time_detailed(
        &self,
        date: NaiveDate,
        category: TimeCategory,
        activity: &str,
        minutes: u32,
        note: &str,
        started_at: Option<DateTime<Utc>>,
        ended_at: Option<DateTime<Utc>>,
        habit_id: Option<HabitId>,
        interruption_reason: &str,
        project: &str,
    ) -> AppResult<TimeEntry> {
        let now = self.clock.now_utc();
        let mut entry =
            TimeEntry::new(date, category, activity, Minutes::new(minutes)?, note, now)?;
        entry.set_context(
            started_at,
            ended_at,
            habit_id,
            interruption_reason,
            project,
            now,
        )?;
        let existing = self.entries.list_between(DateRange::single(date))?;
        validate_day_time(&existing, None, &entry)?;
        self.entries.upsert(&entry)?;
        Ok(entry)
    }

    /// Logs a finished timer session and returns the stored entry.
    #[allow(clippy::too_many_arguments)]
    pub fn log_timer_session(
        &self,
        date: NaiveDate,
        category: TimeCategory,
        activity: &str,
        minutes: u32,
        started_at: DateTime<Utc>,
        ended_at: DateTime<Utc>,
        habit_id: Option<HabitId>,
        project: &str,
    ) -> AppResult<TimeEntry> {
        self.log_time_detailed(
            date,
            category,
            activity,
            minutes,
            "",
            Some(started_at),
            Some(ended_at),
            habit_id,
            "",
            project,
        )
    }

    /// Updates an existing entry's interruption reason (e.g. "phone", "noise").
    pub fn set_interruption(
        &self,
        id: habits_domain::ids::TimeEntryId,
        reason: &str,
    ) -> AppResult<TimeEntry> {
        let mut entry = self
            .entries
            .find(id)?
            .ok_or_else(|| AppError::NotFound(format!("time entry {id}")))?;
        let now = self.clock.now_utc();
        let reason = habits_domain::values::optional_text(reason, "interruption", 120)?;
        entry.interruption_reason = reason;
        entry.updated_at = Some(now);
        self.entries.upsert(&entry)?;
        Ok(entry)
    }

    /// Autocomplete suggestions from history: prefix/substring match of the
    /// activity name with its most frequent category.
    pub fn activity_suggestions(
        &self,
        range: DateRange,
        query: &str,
        limit: usize,
    ) -> AppResult<Vec<ActivitySuggestion>> {
        let query = query.trim().to_lowercase();
        let mut grouped: BTreeMap<String, (String, TimeCategory, u32, u32, usize)> =
            BTreeMap::new();
        for entry in self.entries.list_between(range)? {
            let key = entry.activity.to_lowercase();
            if !query.is_empty() && !key.contains(&query) {
                continue;
            }
            let slot = grouped
                .entry(key)
                .or_insert_with(|| (entry.activity.clone(), entry.category, 0, 0, 0));
            slot.2 = slot.2.saturating_add(1);
            slot.3 = slot.3.saturating_add(entry.minutes.value());
            slot.4 = slot.4.saturating_add(1);
        }
        let mut items: Vec<ActivitySuggestion> = grouped
            .into_values()
            .map(
                |(activity, category, uses, total_minutes, _)| ActivitySuggestion {
                    activity,
                    category,
                    uses,
                    total_minutes,
                },
            )
            .collect();
        items.sort_by(|a, b| {
            b.uses
                .cmp(&a.uses)
                .then_with(|| b.total_minutes.cmp(&a.total_minutes))
                .then_with(|| a.activity.cmp(&b.activity))
        });
        items.truncate(limit);
        Ok(items)
    }

    /// Categories whose total for `date` exceeds their configured budget.
    pub fn budget_warnings(
        &self,
        date: NaiveDate,
        budgets: &TimeBudgetSettings,
    ) -> AppResult<Vec<BudgetWarning>> {
        let entries = self.entries.list_between(DateRange::single(date))?;
        let mut totals = [0_u32; 3];
        for entry in &entries {
            let index = match entry.category {
                TimeCategory::Useful => 0,
                TimeCategory::Neutral => 1,
                TimeCategory::Wasted => 2,
            };
            totals[index] = totals[index].saturating_add(entry.minutes.value());
        }
        let pairs = [
            (
                TimeCategory::Useful,
                budgets.useful_daily_minutes,
                totals[0],
            ),
            (
                TimeCategory::Neutral,
                budgets.neutral_daily_minutes,
                totals[1],
            ),
            (
                TimeCategory::Wasted,
                budgets.wasted_daily_minutes,
                totals[2],
            ),
        ];
        Ok(pairs
            .into_iter()
            .filter(|(_, budget, total)| *budget > 0 && *total > *budget)
            .map(|(category, budget_minutes, minutes)| BudgetWarning {
                category,
                minutes,
                budget_minutes,
            })
            .collect())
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
        let existing = self.entries.list_between(DateRange::single(date))?;
        validate_day_time(&existing, Some(id), &entry)?;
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

fn validate_day_time(
    existing: &[TimeEntry],
    replacing: Option<habits_domain::ids::TimeEntryId>,
    candidate: &TimeEntry,
) -> AppResult<()> {
    let mut total = candidate.minutes.value();
    for entry in existing.iter().filter(|entry| Some(entry.id) != replacing) {
        if entry.date == candidate.date && entry.overlaps(candidate) {
            return Err(AppError::invalid(
                "Запись времени пересекается с уже учтённым интервалом.",
            ));
        }
        if entry.date == candidate.date {
            total = total.saturating_add(entry.minutes.value());
        }
    }
    if total > Minutes::MAX {
        return Err(AppError::invalid(
            "Суммарно за день нельзя учесть больше 24 часов.",
        ));
    }
    Ok(())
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
    fn overlapping_and_over_24h_entries_are_rejected() {
        let (service, _) = service();
        let start = Utc.with_ymd_and_hms(2026, 2, 1, 8, 0, 0).unwrap();
        let end = start + chrono::Duration::hours(4);
        service
            .log_time_detailed(
                date(),
                TimeCategory::Useful,
                "Работа",
                240,
                "",
                Some(start),
                Some(end),
                None,
                "",
                "",
            )
            .unwrap();
        let overlap_start = start + chrono::Duration::hours(2);
        let overlap_end = overlap_start + chrono::Duration::hours(1);
        assert!(
            service
                .log_time_detailed(
                    date(),
                    TimeCategory::Useful,
                    "Работа",
                    60,
                    "",
                    Some(overlap_start),
                    Some(overlap_end),
                    None,
                    "",
                    "",
                )
                .is_err()
        );
        // Even without exact timestamps the daily total cannot exceed 24h.
        service
            .log_time(date(), TimeCategory::Useful, "Книга", 1200, "")
            .unwrap();
        assert!(
            service
                .log_time(date(), TimeCategory::Useful, "Книга", 60, "")
                .is_err()
        );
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

    #[test]
    fn detailed_entry_stores_window_habit_and_project() {
        let (service, _) = service();
        let habit_id = HabitId::new();
        let start = Utc.with_ymd_and_hms(2026, 2, 1, 9, 0, 0).unwrap();
        let end = Utc.with_ymd_and_hms(2026, 2, 1, 9, 45, 0).unwrap();
        let entry = service
            .log_timer_session(
                date(),
                TimeCategory::Useful,
                "Английский",
                45,
                start,
                end,
                Some(habit_id),
                "Учёба",
            )
            .unwrap();
        assert_eq!(entry.started_at, Some(start));
        assert_eq!(entry.ended_at, Some(end));
        assert_eq!(entry.habit_id, Some(habit_id));
        assert_eq!(entry.project, "Учёба");
        let interrupted = service.set_interruption(entry.id, "телефон").unwrap();
        assert_eq!(interrupted.interruption_reason, "телефон");
        assert!(interrupted.updated_at.is_some());
    }

    #[test]
    fn activity_suggestions_use_history_and_budgets_warn() {
        let (service, _) = service();
        for _ in 0..2 {
            service
                .log_time(date(), TimeCategory::Useful, "Чтение", 40, "")
                .unwrap();
        }
        service
            .log_time(date(), TimeCategory::Wasted, "Лента", 50, "")
            .unwrap();
        let range = DateRange::new(date(), date()).unwrap();
        let suggestions = service.activity_suggestions(range, "чт", 5).unwrap();
        assert_eq!(suggestions.len(), 1);
        assert_eq!(suggestions[0].activity, "Чтение");
        assert_eq!(suggestions[0].category, TimeCategory::Useful);
        assert_eq!(suggestions[0].uses, 2);
        let budgets = TimeBudgetSettings {
            useful_daily_minutes: 60,
            neutral_daily_minutes: 0,
            wasted_daily_minutes: 30,
        };
        let warnings = service.budget_warnings(date(), &budgets).unwrap();
        assert_eq!(warnings.len(), 2);
        assert!(
            warnings
                .iter()
                .any(|item| item.category == TimeCategory::Wasted)
        );
        assert!(
            warnings
                .iter()
                .any(|item| item.category == TimeCategory::Useful && item.minutes == 80)
        );
    }
}
