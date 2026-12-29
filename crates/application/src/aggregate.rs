//! Day-by-day aggregation shared by the calendar, insights and reports.
//!
//! Data is loaded once for a range and grouped by date, avoiding repeated
//! linear scans while keeping the SQLite layer free of reporting logic.

use std::collections::BTreeMap;

use chrono::NaiveDate;
use habits_analytics::productivity::{
    ProductivityInputs, ProductivityScore, ProductivityWeights, productivity_score,
};
use habits_analytics::summary::{DaySummary, day_summary};
use habits_domain::habit::Habit;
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
    entries: BTreeMap<NaiveDate, Vec<HabitEntry>>,
    nights: BTreeMap<NaiveDate, SleepRecord>,
    times: BTreeMap<NaiveDate, Vec<TimeEntry>>,
    journals: BTreeMap<NaiveDate, JournalEntry>,
}

impl RangeAggregate {
    pub fn load(reads: &ReadRepositories, range: DateRange) -> AppResult<Self> {
        // Archived habits are included: `day_summary` decides activity per day
        // using creation/archival timestamps.
        let habits = reads.habits.list(true)?;
        let mut entries: BTreeMap<NaiveDate, Vec<HabitEntry>> = BTreeMap::new();
        for entry in reads.habit_entries.list_between(range)? {
            entries.entry(entry.date).or_default().push(entry);
        }
        let mut nights = BTreeMap::new();
        for record in reads.sleep.list_between(range)? {
            if record.kind == SleepKind::Night {
                nights.insert(record.date, record);
            }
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
            entries,
            nights,
            times,
            journals,
        })
    }

    pub fn summary(&self, date: NaiveDate) -> DaySummary {
        day_summary(
            date,
            &self.habits,
            self.entries.get(&date).map_or(&[][..], Vec::as_slice),
            self.nights.get(&date),
            self.times.get(&date).map_or(&[][..], Vec::as_slice),
            self.journals.contains_key(&date),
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

    pub fn productivity(&self, date: NaiveDate, weights: ProductivityWeights) -> ProductivityScore {
        let summary = self.summary(date);
        let neutral = summary
            .tracked_minutes
            .saturating_sub(summary.useful_minutes + summary.wasted_minutes);
        productivity_score(
            ProductivityInputs {
                due_habits: summary.due_habits,
                completed_habits: summary.completed_habits,
                useful_minutes: summary.useful_minutes,
                neutral_minutes: neutral,
                wasted_minutes: summary.wasted_minutes,
                sleep_minutes: summary.sleep_minutes,
            },
            weights,
        )
    }

    pub fn journal_days(&self) -> u32 {
        u32::try_from(self.journals.len()).unwrap_or(u32::MAX)
    }

    /// Calendar dates that have at least one stored record (habit entries,
    /// night sleep, tracked time or a diary page), in chronological order.
    ///
    /// Used by the all-time productivity average so it can skip empty days
    /// without walking every date since the first record.
    pub fn dates_with_data(&self) -> Vec<NaiveDate> {
        let mut dates: std::collections::BTreeSet<NaiveDate> = std::collections::BTreeSet::new();
        dates.extend(self.entries.keys().copied());
        dates.extend(self.nights.keys().copied());
        dates.extend(self.times.keys().copied());
        dates.extend(self.journals.keys().copied());
        dates.into_iter().collect()
    }
}
