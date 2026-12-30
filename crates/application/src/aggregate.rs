//! Day-by-day aggregation shared by the calendar, insights and reports.
//!
//! Data is loaded once for a range and grouped by date, avoiding repeated
//! linear scans while keeping the SQLite layer free of reporting logic. The
//! aggregate also owns the single `CalendarContext` (today, pause policy,
//! schedule versions) so every projection agrees on what "due" means.

use std::collections::BTreeMap;

use chrono::NaiveDate;
use habits_analytics::productivity::{
    ProductivityInputs, ProductivityScore, ProductivityWeights, productivity_score,
};
use habits_analytics::summary::{CalendarContext, DaySummary, day_summary_with};
use habits_domain::habit::{Habit, HabitScheduleVersion};
use habits_domain::habit_entry::HabitEntry;
use habits_domain::ids::HabitId;
use habits_domain::journal::JournalEntry;
use habits_domain::range::DateRange;
use habits_domain::sleep::{SleepKind, SleepRecord};
use habits_domain::time_entry::TimeEntry;

use crate::error::AppResult;
use crate::repositories::ReadRepositories;

pub(crate) struct RangeAggregate {
    pub habits: Vec<Habit>,
    schedules: BTreeMap<HabitId, Vec<HabitScheduleVersion>>,
    global_pause: Option<(NaiveDate, NaiveDate)>,
    pub today: NaiveDate,
    entries: BTreeMap<NaiveDate, Vec<HabitEntry>>,
    nights: BTreeMap<NaiveDate, Vec<SleepRecord>>,
    times: BTreeMap<NaiveDate, Vec<TimeEntry>>,
    journals: BTreeMap<NaiveDate, JournalEntry>,
}

impl RangeAggregate {
    pub fn load_at(
        reads: &ReadRepositories,
        range: DateRange,
        today: NaiveDate,
    ) -> AppResult<Self> {
        // Archived habits are included: `day_summary` decides activity per day
        // using creation/start/end/archival timestamps.
        let habits = reads.habits.list(true)?;
        let mut schedules = BTreeMap::new();
        for habit in &habits {
            schedules.insert(habit.id, reads.habits.schedule_versions(habit.id)?);
        }
        let global_pause = reads
            .settings
            .as_ref()
            .and_then(|settings| settings.load().ok())
            .and_then(|settings| {
                settings
                    .global_pause_from
                    .zip(settings.global_pause_until)
                    .filter(|(from, until)| from <= until)
            });
        let mut entries: BTreeMap<NaiveDate, Vec<HabitEntry>> = BTreeMap::new();
        for entry in reads.habit_entries.list_between(range)? {
            entries.entry(entry.date).or_default().push(entry);
        }
        let mut nights: BTreeMap<NaiveDate, Vec<SleepRecord>> = BTreeMap::new();
        for record in reads.sleep.list_between(range)? {
            nights.entry(record.date).or_default().push(record);
        }
        let mut times: BTreeMap<NaiveDate, Vec<TimeEntry>> = BTreeMap::new();
        for entry in reads.time_entries.list_between(range)? {
            times.entry(entry.date).or_default().push(entry);
        }
        let journals = reads
            .journal
            .list_between(range)?
            .into_iter()
            .map(|entry| (entry.date, entry))
            .collect();

        Ok(Self {
            habits,
            schedules,
            global_pause,
            today,
            entries,
            nights,
            times,
            journals,
        })
    }

    pub fn versions(&self, habit_id: HabitId) -> &[HabitScheduleVersion] {
        self.schedules.get(&habit_id).map_or(&[][..], Vec::as_slice)
    }

    pub fn global_pause(&self) -> Option<(NaiveDate, NaiveDate)> {
        self.global_pause
    }

    pub fn context(&self) -> CalendarContext<'_> {
        CalendarContext {
            today: self.today,
            schedules: &self.schedules,
            global_pause: self.global_pause,
        }
    }

    pub fn summary(&self, date: NaiveDate) -> DaySummary {
        day_summary_with(
            date,
            &self.habits,
            self.entries.get(&date).map_or(&[][..], Vec::as_slice),
            self.nights.get(&date).map_or(&[][..], Vec::as_slice),
            self.times.get(&date).map_or(&[][..], Vec::as_slice),
            self.journals.contains_key(&date),
            &self.context(),
        )
    }

    pub fn entry(&self, habit_id: HabitId, date: NaiveDate) -> Option<&HabitEntry> {
        self.entries
            .get(&date)?
            .iter()
            .find(|entry| entry.habit_id == habit_id)
    }

    pub fn times(&self, date: NaiveDate) -> &[TimeEntry] {
        self.times.get(&date).map_or(&[][..], Vec::as_slice)
    }

    pub fn journal(&self, date: NaiveDate) -> Option<&JournalEntry> {
        self.journals.get(&date)
    }

    fn inputs(&self, date: NaiveDate, include_sleep: bool) -> (DaySummary, ProductivityInputs) {
        let summary = self.summary(date);
        let neutral = summary.tracked_minutes.saturating_sub(
            summary
                .useful_minutes
                .saturating_add(summary.wasted_minutes),
        );
        let inputs = ProductivityInputs {
            due_habits: summary.due_habits,
            completed_habits: summary.completed_habits,
            useful_minutes: summary.useful_minutes,
            neutral_minutes: neutral,
            wasted_minutes: summary.wasted_minutes,
            sleep_minutes: if include_sleep {
                summary.sleep_minutes
            } else {
                None
            },
        };
        (summary, inputs)
    }

    pub fn productivity(&self, date: NaiveDate, weights: ProductivityWeights) -> ProductivityScore {
        let (_, inputs) = self.inputs(date, true);
        productivity_score(inputs, weights)
    }

    /// Productivity excluding the sleep component, used for sleep/productivity
    /// correlations so the predictor is not part of the outcome formula.
    pub fn productivity_without_sleep(
        &self,
        date: NaiveDate,
        weights: ProductivityWeights,
    ) -> ProductivityScore {
        let (_, inputs) = self.inputs(date, false);
        productivity_score(inputs, weights)
    }

    pub fn journal_days(&self) -> u32 {
        u32::try_from(self.journals.len()).unwrap_or(u32::MAX)
    }

    /// Calendar dates that have at least one stored record (habit entries,
    /// night sleep, tracked time or a diary page), in chronological order.
    pub fn dates_with_data(&self) -> Vec<NaiveDate> {
        let mut dates: std::collections::BTreeSet<NaiveDate> = std::collections::BTreeSet::new();
        dates.extend(self.entries.keys().copied());
        for (date, records) in &self.nights {
            if records.iter().any(|record| record.kind == SleepKind::Night) {
                dates.insert(*date);
            }
        }
        dates.extend(self.times.keys().copied());
        dates.extend(self.journals.keys().copied());
        dates.into_iter().collect()
    }
}
