//! Aggregated view of a single calendar day, shared by the calendar,
//! dashboard and reports.

use std::collections::{BTreeMap, BTreeSet};

use chrono::NaiveDate;
use habits_domain::habit::{Habit, HabitScheduleVersion};
use habits_domain::habit_entry::HabitEntry;
use habits_domain::ids::HabitId;
use habits_domain::sleep::{SleepKind, SleepRecord};
use habits_domain::time_entry::TimeEntry;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DaySummary {
    pub date: Option<NaiveDate>,
    pub due_habits: u32,
    pub completed_habits: u32,
    /// Actual sleep minutes for the night (sum over slots).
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

/// Context shared by all calendar/habit projections. Keeping it explicit
/// avoids three modules inventing different notions of "due".
#[derive(Debug, Clone, Copy)]
pub struct CalendarContext<'a> {
    pub today: NaiveDate,
    pub schedules: &'a BTreeMap<HabitId, Vec<HabitScheduleVersion>>,
    pub global_pause: Option<(NaiveDate, NaiveDate)>,
}

impl CalendarContext<'_> {
    #[must_use]
    pub fn versions_for(&self, habit_id: HabitId) -> &[HabitScheduleVersion] {
        self.schedules.get(&habit_id).map_or(&[][..], Vec::as_slice)
    }

    #[must_use]
    pub fn is_due(&self, habit: &Habit, date: NaiveDate) -> bool {
        habit.is_due_on_with(date, self.versions_for(habit.id), self.global_pause)
    }
}

/// Builds a day summary using the full lifecycle context and all night slots
/// of that date. Entries outside `date` are ignored.
#[must_use]
pub fn day_summary_with(
    date: NaiveDate,
    habits: &[Habit],
    entries: &[HabitEntry],
    nights: &[SleepRecord],
    time_entries: &[TimeEntry],
    has_journal: bool,
    context: &CalendarContext<'_>,
) -> DaySummary {
    let skipped_ids: BTreeSet<HabitId> = entries
        .iter()
        .filter(|entry| entry.date == date && entry.skipped)
        .map(|entry| entry.habit_id)
        .collect();
    let entry_for = |habit_id: HabitId| {
        entries
            .iter()
            .find(|entry| entry.date == date && entry.habit_id == habit_id)
    };

    let mut due_habits = 0_u32;
    let mut completed_habits = 0_u32;
    for habit in habits {
        if !habit.is_active_on(date) || skipped_ids.contains(&habit.id) {
            continue;
        }
        let versions = context.versions_for(habit.id);
        let schedule = habit.schedule_on(date, versions);
        let entry = entry_for(habit.id);

        if schedule.is_flexible() {
            // Flexible quotas have no fixed daily due day: only an actual log
            // on this date turns it into a planned day. Rest days are not
            // penalised as missed days; quota shortfall is measured in stats.
            let planned = habit.is_planned_on(date)
                && !habit.is_paused_on(date)
                && !context
                    .global_pause
                    .is_some_and(|(from, until)| from <= date && date <= until);
            if planned && let Some(entry) = entry {
                due_habits = due_habits.saturating_add(1);
                if entry.completed {
                    completed_habits = completed_habits.saturating_add(1);
                }
            }
            continue;
        }

        if !context.is_due(habit, date) {
            continue;
        }
        due_habits = due_habits.saturating_add(1);
        let completed = if habit.negative {
            if date < context.today {
                entry.is_none_or(|entry| entry.completed)
            } else {
                entry.is_some_and(|entry| entry.completed)
            }
        } else {
            entry.is_some_and(|entry| entry.completed && !entry.skipped)
        };
        if completed {
            completed_habits = completed_habits.saturating_add(1);
        }
    }

    let night_records: Vec<&SleepRecord> = nights
        .iter()
        .filter(|record| record.date == date && record.kind == SleepKind::Night)
        .collect();
    let sleep_minutes = if night_records.is_empty() {
        None
    } else {
        let total = night_records.iter().fold(0_u32, |sum, record| {
            sum.saturating_add(record.actual_sleep_minutes())
        });
        Some(total)
    };
    let sleep_quality = if night_records.is_empty() {
        None
    } else {
        let sum: u32 = night_records
            .iter()
            .map(|record| u32::from(record.quality.value()))
            .sum();
        u8::try_from((sum + night_records.len() as u32 / 2) / night_records.len() as u32).ok()
    };

    let mut useful = 0_u32;
    let mut wasted = 0_u32;
    let mut tracked = 0_u32;
    for entry in time_entries.iter().filter(|entry| entry.date == date) {
        let minutes = entry.minutes.value();
        tracked = tracked.saturating_add(minutes);
        match entry.category {
            habits_domain::time_entry::TimeCategory::Useful => {
                useful = useful.saturating_add(minutes);
            }
            habits_domain::time_entry::TimeCategory::Wasted => {
                wasted = wasted.saturating_add(minutes);
            }
            habits_domain::time_entry::TimeCategory::Neutral => {}
        }
    }
    // Guard against legacy/corrupted data where categories exceed the total.
    let tracked = tracked.max(useful.saturating_add(wasted));

    DaySummary {
        date: Some(date),
        due_habits,
        completed_habits,
        sleep_minutes,
        sleep_quality,
        useful_minutes: useful,
        wasted_minutes: wasted,
        tracked_minutes: tracked,
        has_journal,
    }
}

/// Backwards-compatible single-record helper without schedule versions.
#[must_use]
pub fn day_summary(
    date: NaiveDate,
    habits: &[Habit],
    entries: &[HabitEntry],
    sleep: Option<&SleepRecord>,
    time_entries: &[TimeEntry],
    has_journal: bool,
) -> DaySummary {
    let schedules = BTreeMap::new();
    let context = CalendarContext {
        today: date,
        schedules: &schedules,
        global_pause: None,
    };
    let nights: Vec<SleepRecord> = sleep.cloned().into_iter().collect();
    day_summary_with(
        date,
        habits,
        entries,
        &nights,
        time_entries,
        has_journal,
        &context,
    )
}

#[cfg(test)]
mod tests {
    use chrono::{FixedOffset, TimeZone, Utc};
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

    fn ctx(
        schedules: &BTreeMap<HabitId, Vec<HabitScheduleVersion>>,
        today: NaiveDate,
    ) -> CalendarContext<'_> {
        CalendarContext {
            today,
            schedules,
            global_pause: None,
        }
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
        let schedules = BTreeMap::new();
        let summary = day_summary_with(
            day,
            &[a, b],
            &entries,
            &[],
            &[],
            true,
            &ctx(&schedules, day),
        );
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
        let schedules = BTreeMap::new();
        let summary = day_summary_with(
            day,
            &[a.clone(), b.clone()],
            &entries,
            &[],
            &[],
            false,
            &ctx(&schedules, day),
        );
        assert_eq!(summary.due_habits, 1);
        assert_eq!(summary.completed_habits, 1);

        let completed: BTreeSet<NaiveDate> =
            [date(2026, 2, 1), date(2026, 2, 3)].into_iter().collect();
        let skipped: BTreeSet<NaiveDate> = [date(2026, 2, 2)].into_iter().collect();
        let streak = a.streak(&completed, &skipped, date(2026, 2, 3), DayOfWeek::Monday);
        assert_eq!(streak.current, 2);
        assert_eq!(streak.longest, 2);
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
        let schedules = BTreeMap::new();
        let summary = day_summary_with(
            day,
            &[archived, active],
            &[other_day],
            &[],
            &[],
            false,
            &ctx(&schedules, day),
        );
        assert_eq!(summary.due_habits, 1);
        assert_eq!(summary.completed_habits, 0);
    }

    #[test]
    fn completed_on_non_due_day_does_not_count() {
        let mut monday_habit = Habit::new(
            HabitName::new("Спорт").unwrap(),
            HabitSchedule::weekdays([DayOfWeek::Monday]).unwrap(),
            TargetAmount::one(),
            Utc.with_ymd_and_hms(2026, 2, 1, 12, 0, 0).unwrap(),
        )
        .unwrap();
        let tuesday = date(2026, 2, 3);
        let entry = HabitEntry::log(&monday_habit, tuesday, 1.0, "", Utc::now()).unwrap();
        let schedules = BTreeMap::new();
        let summary = day_summary_with(
            tuesday,
            &[monday_habit.clone()],
            &[entry],
            &[],
            &[],
            false,
            &ctx(&schedules, tuesday),
        );
        assert_eq!(summary.due_habits, 0);
        assert_eq!(summary.completed_habits, 0);
        assert_eq!(summary.completion_rate(), 0.0);
        // Keep the variable mutable to mirror edit workflows.
        monday_habit.rename(HabitName::new("Спорт 2").unwrap());
    }

    #[test]
    fn flexible_quota_rest_day_is_not_missed() {
        let quota = Habit::new(
            HabitName::new("Бег").unwrap(),
            HabitSchedule::times_per_week(3).unwrap(),
            TargetAmount::one(),
            Utc.with_ymd_and_hms(2026, 2, 1, 12, 0, 0).unwrap(),
        )
        .unwrap();
        let monday = date(2026, 2, 2);
        let tuesday = date(2026, 2, 3);
        let entry = HabitEntry::log(&quota, monday, 1.0, "", Utc::now()).unwrap();
        let schedules = BTreeMap::new();
        let done = day_summary_with(
            monday,
            std::slice::from_ref(&quota),
            std::slice::from_ref(&entry),
            &[],
            &[],
            false,
            &ctx(&schedules, tuesday),
        );
        assert_eq!((done.due_habits, done.completed_habits), (1, 1));
        let rest = day_summary_with(
            tuesday,
            &[quota],
            &[entry],
            &[],
            &[],
            false,
            &ctx(&schedules, tuesday),
        );
        assert_eq!((rest.due_habits, rest.completed_habits), (0, 0));
    }

    #[test]
    fn negative_habit_past_day_is_clean_unless_lapsed() {
        let mut quit = Habit::new(
            HabitName::new("Не курить").unwrap(),
            HabitSchedule::Daily,
            TargetAmount::one(),
            Utc.with_ymd_and_hms(2026, 2, 1, 12, 0, 0).unwrap(),
        )
        .unwrap();
        quit.negative = true;
        let today = date(2026, 2, 4);
        let lapse_day = date(2026, 2, 2);
        let lapse = HabitEntry::log(&quit, lapse_day, 1.0, "", Utc::now()).unwrap();
        let schedules = BTreeMap::new();
        let yesterday = day_summary_with(
            date(2026, 2, 3),
            &[quit.clone()],
            std::slice::from_ref(&lapse),
            &[],
            &[],
            false,
            &ctx(&schedules, today),
        );
        assert_eq!((yesterday.due_habits, yesterday.completed_habits), (1, 1));
        let lapsed = day_summary_with(
            lapse_day,
            &[quit.clone()],
            &[lapse],
            &[],
            &[],
            false,
            &ctx(&schedules, today),
        );
        assert_eq!((lapsed.due_habits, lapsed.completed_habits), (1, 0));
        let today_summary = day_summary_with(
            today,
            &[quit],
            &[],
            &[],
            &[],
            false,
            &ctx(&schedules, today),
        );
        assert_eq!(
            (today_summary.due_habits, today_summary.completed_habits),
            (1, 0)
        );
    }

    #[test]
    fn multiple_night_slots_are_summed() {
        let mut first = SleepRecord::new(
            date(2026, 2, 2),
            SleepKind::Night,
            FixedOffset::east_opt(3 * 3600)
                .unwrap()
                .with_ymd_and_hms(2026, 2, 1, 23, 0, 0)
                .unwrap(),
            FixedOffset::east_opt(3 * 3600)
                .unwrap()
                .with_ymd_and_hms(2026, 2, 2, 2, 0, 0)
                .unwrap(),
            habits_domain::values::Rating::new(4).unwrap(),
            "",
        )
        .unwrap();
        first.slot = 0;
        let mut second = SleepRecord::new(
            date(2026, 2, 2),
            SleepKind::Night,
            FixedOffset::east_opt(3 * 3600)
                .unwrap()
                .with_ymd_and_hms(2026, 2, 2, 2, 0, 0)
                .unwrap(),
            FixedOffset::east_opt(3 * 3600)
                .unwrap()
                .with_ymd_and_hms(2026, 2, 2, 7, 0, 0)
                .unwrap(),
            habits_domain::values::Rating::new(4).unwrap(),
            "",
        )
        .unwrap();
        second.slot = 1;
        let schedules = BTreeMap::new();
        let summary = day_summary_with(
            date(2026, 2, 2),
            &[],
            &[],
            &[first, second],
            &[],
            false,
            &ctx(&schedules, date(2026, 2, 2)),
        );
        assert_eq!(summary.sleep_minutes, Some(480));
    }
}
