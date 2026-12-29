//! Aggregated view of a single calendar day, shared by the calendar,
//! dashboard and reports.

use std::collections::BTreeSet;

use chrono::NaiveDate;
use habits_domain::habit::Habit;
use habits_domain::habit_entry::HabitEntry;
use habits_domain::sleep::{SleepKind, SleepRecord};
use habits_domain::time_entry::TimeEntry;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DaySummary {
    pub date: Option<NaiveDate>,
    pub due_habits: u32,
    pub completed_habits: u32,
    pub sleep_minutes: Option<u32>,
    pub sleep_quality: Option<u8>,
    pub useful_minutes: u32,
    pub wasted_minutes: u32,
    pub tracked_minutes: u32,
    pub has_journal: bool,
}

impl DaySummary {
    #[must_use]
    pub fn completion_rate(self) -> f64 {
        if self.due_habits == 0 {
            0.0
        } else {
            f64::from(self.completed_habits) / f64::from(self.due_habits)
        }
    }
}

/// Builds a day summary. Entries outside `date` are ignored, so callers may
/// pass the full collection without pre-filtering.
#[must_use]
pub fn day_summary(
    date: NaiveDate,
    habits: &[Habit],
    entries: &[HabitEntry],
    sleep: Option<&SleepRecord>,
    time_entries: &[TimeEntry],
    has_journal: bool,
) -> DaySummary {
    let active_ids: BTreeSet<_> = habits
        .iter()
        .filter(|habit| habit.is_active_on(date))
        .map(|habit| habit.id)
        .collect();
    let skipped_ids: BTreeSet<_> = entries
        .iter()
        .filter(|entry| entry.date == date && entry.skipped)
        .map(|entry| entry.habit_id)
        .collect();
    let due_habits = habits
        .iter()
        .filter(|habit| {
            habit.is_active_on(date) && habit.is_due_on(date) && !skipped_ids.contains(&habit.id)
        })
        .count();

    let completed: BTreeSet<_> = entries
        .iter()
        .filter(|entry| {
            entry.date == date && entry.completed && active_ids.contains(&entry.habit_id)
        })
        .map(|entry| entry.habit_id)
        .collect();

    let sleep = sleep.filter(|record| record.date == date && record.kind == SleepKind::Night);
    let time: Vec<&TimeEntry> = time_entries
        .iter()
        .filter(|entry| entry.date == date)
        .collect();
    let useful = time
        .iter()
        .filter(|entry| entry.category == habits_domain::time_entry::TimeCategory::Useful)
        .map(|entry| entry.minutes.value())
        .sum();
    let wasted = time
        .iter()
        .filter(|entry| entry.category == habits_domain::time_entry::TimeCategory::Wasted)
        .map(|entry| entry.minutes.value())
        .sum();
    let tracked = time.iter().map(|entry| entry.minutes.value()).sum();

    DaySummary {
        date: Some(date),
        due_habits: u32::try_from(due_habits).unwrap_or(u32::MAX),
        completed_habits: u32::try_from(completed.len()).unwrap_or(u32::MAX),
        sleep_minutes: sleep.map(SleepRecord::duration_minutes),
        sleep_quality: sleep.map(|record| record.quality.value()),
        useful_minutes: useful,
        wasted_minutes: wasted,
        tracked_minutes: tracked,
        has_journal,
    }
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};
    use habits_domain::days::DayOfWeek;
    use habits_domain::habit::HabitSchedule;
    use habits_domain::values::{HabitName, TargetAmount};

    use super::*;

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn habit(name: &str) -> Habit {
        Habit::new(
            HabitName::new(name).unwrap(),
            HabitSchedule::Daily,
            TargetAmount::one(),
            Utc.with_ymd_and_hms(2026, 1, 1, 12, 0, 0).unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn counts_due_and_completed_once_per_habit() {
        let day = date(2026, 2, 2);
        let a = habit("A");
        let b = habit("B");
        let entries = vec![
            HabitEntry::log(&a, day, 1.0, "", Utc::now()).unwrap(),
            HabitEntry::log(&a, day, 1.0, "", Utc::now()).unwrap(),
        ];
        let summary = day_summary(day, &[a, b], &entries, None, &[], true);
        assert_eq!(summary.due_habits, 2);
        assert_eq!(summary.completed_habits, 1);
        assert!(summary.has_journal);
        assert!((summary.completion_rate() - 0.5).abs() < 1e-9);
    }

    #[test]
    fn skipped_habit_is_not_due_and_does_not_break_the_streak() {
        let day = date(2026, 2, 2);
        let a = habit("A");
        let b = habit("B");
        let entries = vec![
            HabitEntry::log(&a, day, 1.0, "", Utc::now()).unwrap(),
            HabitEntry::skip(&b, day, "болезнь", Utc::now()).unwrap(),
        ];
        let summary = day_summary(day, &[a.clone(), b.clone()], &entries, None, &[], false);
        assert_eq!(summary.due_habits, 1);
        assert_eq!(summary.completed_habits, 1);

        // Streak: done on Feb 1 and Feb 3, skipped on Feb 2 -> 2 in a row.
        let completed: BTreeSet<NaiveDate> =
            [date(2026, 2, 1), date(2026, 2, 3)].into_iter().collect();
        let skipped: BTreeSet<NaiveDate> = [date(2026, 2, 2)].into_iter().collect();
        let streak = a.streak(&completed, &skipped, date(2026, 2, 3), DayOfWeek::Monday);
        assert_eq!(streak.current, 2);
        assert_eq!(streak.longest, 2);
        // Without the skip the streak would be just one day.
        let broken = a.streak(
            &completed,
            &BTreeSet::new(),
            date(2026, 2, 3),
            DayOfWeek::Monday,
        );
        assert_eq!(broken.current, 1);
    }

    #[test]
    fn ignores_other_days_and_archived_habits() {
        let day = date(2026, 2, 2);
        let mut archived = habit("Archived");
        archived.archive(Utc.with_ymd_and_hms(2026, 1, 15, 12, 0, 0).unwrap());
        let active = habit("Active");
        let other_day = HabitEntry::log(&active, date(2026, 2, 1), 1.0, "", Utc::now()).unwrap();
        let summary = day_summary(day, &[archived, active], &[other_day], None, &[], false);
        assert_eq!(summary.due_habits, 1);
        assert_eq!(summary.completed_habits, 0);
    }
}
