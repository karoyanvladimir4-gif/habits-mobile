//! Calendar projection: one month of daily summaries plus the per-habit
//! completion status of every day, so the UI can show both "how much was
//! done" and "which habit was done on which day".

use std::sync::Arc;

use chrono::NaiveDate;
use habits_analytics::productivity::ProductivityWeights;
use habits_analytics::summary::DaySummary;
use habits_domain::ids::HabitId;
use habits_domain::ports::Clock;
use habits_domain::range::DateRange;
use habits_domain::time_entry::TimeEntry;
use serde::{Deserialize, Serialize};

use crate::aggregate::RangeAggregate;
use crate::error::AppResult;
use crate::repositories::ReadRepositories;

/// A habit that existed during the month, used by the calendar filter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CalendarHabit {
    pub id: HabitId,
    pub name: String,
    pub unit: String,
}

/// Completion state of one habit on one calendar day.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[allow(clippy::struct_excessive_bools)]
pub struct DayHabitStatus {
    pub habit_id: HabitId,
    pub name: String,
    /// Whether the schedule expected the habit on this date.
    pub due: bool,
    /// Whether the logged amount reached the target.
    pub completed: bool,
    pub has_entry: bool,
    /// The day is marked as skipped (excused) for this habit.
    #[serde(default)]
    pub skipped: bool,
    pub amount: f64,
    pub target: f64,
    pub unit: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CalendarDay {
    pub date: NaiveDate,
    pub summary: DaySummary,
    pub productivity: f64,
    /// Every habit that was active on this date (due or not).
    pub habits: Vec<DayHabitStatus>,
    pub journal_title: String,
    pub journal_excerpt: String,
    /// Short list of tracked activities of the day, e.g. "Дела: Работа 1:30 · Лента 0:20".
    pub time_summary: String,
}

impl CalendarDay {
    #[must_use]
    pub fn status_for(&self, habit_id: HabitId) -> Option<&DayHabitStatus> {
        self.habits
            .iter()
            .find(|status| status.habit_id == habit_id)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CalendarMonth {
    pub range: DateRange,
    pub days: Vec<CalendarDay>,
    pub habits: Vec<CalendarHabit>,
}

#[derive(Clone)]
pub struct CalendarService {
    reads: ReadRepositories,
    clock: Option<Arc<dyn Clock>>,
}

impl CalendarService {
    #[must_use]
    pub const fn new(reads: ReadRepositories) -> Self {
        Self { reads, clock: None }
    }

    #[must_use]
    pub fn with_clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = Some(clock);
        self
    }

    fn today(&self) -> NaiveDate {
        self.clock
            .as_ref()
            .map_or_else(|| chrono::Local::now().date_naive(), |clock| clock.today())
    }

    pub fn month(&self, year: i32, month: u32) -> AppResult<CalendarMonth> {
        self.range(DateRange::month(year, month)?)
    }

    /// Projects any date range (a month, a week) into daily summaries.
    pub fn range(&self, range: DateRange) -> AppResult<CalendarMonth> {
        let aggregate = RangeAggregate::load_at(&self.reads, range, self.today())?;
        let habits: Vec<CalendarHabit> = aggregate
            .habits
            .iter()
            .filter(|habit| range.iter_dates().any(|date| habit.is_active_on(date)))
            .map(|habit| CalendarHabit {
                id: habit.id,
                name: habit.name.to_string(),
                unit: habit.unit.clone(),
            })
            .collect();

        let today = self.today();
        let days = range
            .iter_dates()
            .map(|date| {
                let summary = aggregate.summary(date);
                let statuses = aggregate
                    .habits
                    .iter()
                    .filter(|habit| habit.is_active_on(date))
                    .map(|habit| {
                        let entry = aggregate.entry(habit.id, date);
                        let schedule = habit.schedule_on(date, aggregate.versions(habit.id));
                        let skipped = entry.is_some_and(|entry| entry.skipped);
                        let due = if schedule.is_flexible() {
                            !skipped && entry.is_some()
                        } else {
                            !skipped
                                && habit.is_due_on_with(
                                    date,
                                    aggregate.versions(habit.id),
                                    aggregate.global_pause(),
                                )
                        };
                        let completed = if !due {
                            false
                        } else if habit.negative {
                            if date < today {
                                entry.is_none_or(|entry| entry.completed)
                            } else {
                                entry.is_some_and(|entry| entry.completed)
                            }
                        } else {
                            entry.is_some_and(|entry| entry.completed && !entry.skipped)
                        };
                        DayHabitStatus {
                            habit_id: habit.id,
                            name: habit.name.to_string(),
                            due,
                            completed,
                            has_entry: entry.is_some(),
                            skipped,
                            amount: entry.map_or(0.0, |entry| entry.amount),
                            target: entry
                                .map_or(habit.target.value(), |entry| entry.target_snapshot),
                            unit: habit.unit.clone(),
                        }
                    })
                    .collect();
                let (journal_title, journal_excerpt) = aggregate.journal(date).map_or_else(
                    || (String::new(), String::new()),
                    |entry| (entry.title.clone(), excerpt(&entry.content)),
                );
                CalendarDay {
                    date,
                    productivity: aggregate
                        .productivity(date, ProductivityWeights::default())
                        .total,
                    summary,
                    habits: statuses,
                    journal_title,
                    journal_excerpt,
                    time_summary: time_summary_text(aggregate.times(date)),
                }
            })
            .collect();

        Ok(CalendarMonth {
            range,
            days,
            habits,
        })
    }
}

fn excerpt(content: &str) -> String {
    let trimmed = content.trim();
    let mut result: String = trimmed.chars().take(160).collect();
    if trimmed.chars().count() > 160 {
        result.push('…');
    }
    result
}

fn time_summary_text(entries: &[TimeEntry]) -> String {
    if entries.is_empty() {
        return String::new();
    }
    let parts: Vec<String> = entries
        .iter()
        .take(4)
        .map(|entry| {
            format!(
                "{} {}:{:02}",
                entry.activity,
                entry.minutes.value() / 60,
                entry.minutes.value() % 60
            )
        })
        .collect();
    let mut text = format!("Дела: {}", parts.join(" · "));
    if entries.len() > 4 {
        text.push_str(" …");
    }
    text
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chrono::{FixedOffset, NaiveDate, TimeZone, Utc};
    use habits_domain::habit::{Habit, HabitSchedule};
    use habits_domain::habit_entry::HabitEntry;
    use habits_domain::journal::JournalEntry;
    use habits_domain::sleep::{SleepKind, SleepRecord};
    use habits_domain::time_entry::{TimeCategory, TimeEntry};
    use habits_domain::values::{HabitName, Minutes, Rating, TargetAmount};

    use super::*;
    use crate::test_support::{
        FakeHabitEntryRepository, FakeHabitRepository, FakeJournalRepository, FakeSleepRepository,
        FakeTimeEntryRepository,
    };

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn month_aggregates_each_day_and_habit_statuses() {
        let habits = Arc::new(FakeHabitRepository::default());
        let entries = Arc::new(FakeHabitEntryRepository::default());
        let sleeps = Arc::new(FakeSleepRepository::default());
        let times = Arc::new(FakeTimeEntryRepository::default());
        let journal = Arc::new(FakeJournalRepository::default());

        let reading = Habit::new(
            HabitName::new("Чтение").unwrap(),
            HabitSchedule::Daily,
            TargetAmount::one(),
            Utc.with_ymd_and_hms(2026, 1, 1, 12, 0, 0).unwrap(),
        )
        .unwrap();
        let run = Habit::new(
            HabitName::new("Бег").unwrap(),
            HabitSchedule::weekdays([habits_domain::days::DayOfWeek::Monday]).unwrap(),
            TargetAmount::one(),
            Utc.with_ymd_and_hms(2026, 1, 1, 12, 0, 0).unwrap(),
        )
        .unwrap();
        habits.habits.lock().unwrap().push(reading.clone());
        habits.habits.lock().unwrap().push(run.clone());

        // Feb 1 2026 is a Sunday: reading done (partial target is still logged),
        // run is not scheduled.
        let mut partial = HabitEntry::log(&reading, date(2026, 2, 1), 1.0, "", Utc::now()).unwrap();
        partial.completed = false;

        // Feb 2 is Monday: reading missing, run completed.
        let completed = HabitEntry::log(&run, date(2026, 2, 2), 1.0, "", Utc::now()).unwrap();

        entries.entries.lock().unwrap().push(partial);
        entries.entries.lock().unwrap().push(completed);

        let offset = FixedOffset::east_opt(3 * 3600).unwrap();
        sleeps.records.lock().unwrap().push(
            SleepRecord::new(
                date(2026, 2, 1),
                SleepKind::Night,
                offset.with_ymd_and_hms(2026, 1, 31, 23, 0, 0).unwrap(),
                offset.with_ymd_and_hms(2026, 2, 1, 7, 0, 0).unwrap(),
                Rating::new(4).unwrap(),
                "",
            )
            .unwrap(),
        );
        times.entries.lock().unwrap().push(
            TimeEntry::new(
                date(2026, 2, 1),
                TimeCategory::Useful,
                "Работа",
                Minutes::new(45).unwrap(),
                "",
                Utc::now(),
            )
            .unwrap(),
        );
        journal
            .entries
            .lock()
            .unwrap()
            .push(JournalEntry::new(date(2026, 2, 1), "", "День", None, &[], Utc::now()).unwrap());

        let reads = ReadRepositories::new(habits, entries, sleeps, times, journal);
        let month = CalendarService::new(reads).month(2026, 2).unwrap();
        assert_eq!(month.days.len(), 28);
        assert_eq!(month.habits.len(), 2);
        assert!(month.habits.iter().any(|habit| habit.name == "Чтение"));
        assert!(month.habits.iter().any(|habit| habit.name == "Бег"));

        let sunday = &month.days[0];
        assert_eq!(sunday.date, date(2026, 2, 1));
        assert_eq!(sunday.summary.due_habits, 1);
        assert_eq!(sunday.summary.completed_habits, 0);
        assert_eq!(sunday.summary.sleep_minutes, Some(8 * 60));
        assert_eq!(sunday.summary.useful_minutes, 45);
        assert!(sunday.summary.has_journal);
        assert!(sunday.productivity > 0.0);
        assert_eq!(sunday.journal_excerpt, "День");
        assert_eq!(sunday.time_summary, "Дела: Работа 0:45");

        let reading_status = sunday.status_for(reading.id).unwrap();
        assert!(reading_status.due);
        assert!(!reading_status.completed);
        assert!(reading_status.has_entry);

        let run_status = sunday.status_for(run.id).unwrap();
        assert!(!run_status.due);
        assert!(!run_status.has_entry);

        let monday = &month.days[1];
        assert_eq!(monday.time_summary, "");
        assert!(monday.status_for(reading.id).unwrap().due);
        assert!(!monday.status_for(reading.id).unwrap().completed);
        let run_monday = monday.status_for(run.id).unwrap();
        assert!(run_monday.due);
        assert!(run_monday.completed);
    }
}
