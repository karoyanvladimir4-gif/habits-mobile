//! Per-habit completion statistics and streak summaries.

use std::collections::BTreeSet;

use chrono::{Datelike as _, NaiveDate};
use habits_domain::days::DayOfWeek;
use habits_domain::habit::Habit;
use habits_domain::habit_entry::HabitEntry;
use habits_domain::ids::HabitId;
use habits_domain::range::DateRange;
use habits_domain::streak::StreakUnit;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HabitStats {
    pub habit_id: HabitId,
    pub habit_name: String,
    #[serde(default)]
    pub category: String,
    pub days_in_range: i64,
    /// Fractional expectation, e.g. 6.0 for three-times-a-week over two weeks.
    pub expected_completions: f64,
    pub completed: u32,
    /// Completion ratio clamped to `0..=1` for progress displays.
    pub completion_rate: f64,
    /// Unclamped ratio: a flexible habit may exceed its weekly quota.
    pub raw_completion_ratio: f64,
    pub total_amount: f64,
    pub current_streak: u32,
    pub longest_streak: u32,
    pub streak_unit: StreakUnit,
    /// Completion rate per weekday, Monday first. `0` when no expectation.
    pub weekday_rates: [f64; 7],
    pub best_weekday: Option<DayOfWeek>,
}

/// Computes statistics for one habit.
///
/// `entries` is the full history of the habit (used for streaks), while
/// `range` limits completion-rate calculations.
#[must_use]
pub fn habit_stats(
    habit: &Habit,
    entries: &[HabitEntry],
    range: DateRange,
    today: NaiveDate,
    week_start: DayOfWeek,
) -> HabitStats {
    let history: Vec<&HabitEntry> = entries.iter().filter(|e| e.habit_id == habit.id).collect();
    let completed_dates: BTreeSet<NaiveDate> = history
        .iter()
        .filter(|entry| entry.completed)
        .map(|entry| entry.date)
        .collect();
    let skipped_dates: BTreeSet<NaiveDate> = history
        .iter()
        .filter(|entry| entry.skipped)
        .map(|entry| entry.date)
        .collect();

    let in_range: Vec<&HabitEntry> = history
        .iter()
        .copied()
        .filter(|entry| range.contains(entry.date))
        .collect();
    let completed_in_range = in_range.iter().filter(|entry| entry.completed).count();
    let completed = u32::try_from(completed_in_range).unwrap_or(u32::MAX);
    let expected = habit.schedule.expected_completions(range);
    let raw_ratio = if expected > 0.0 {
        f64::from(completed) / expected
    } else {
        0.0
    };

    let mut due_by_weekday = [0_u32; 7];
    for date in range.iter_dates() {
        if habit.is_due_on(date) && !skipped_dates.contains(&date) {
            due_by_weekday[DayOfWeek::from_chrono(date.weekday()).index()] += 1;
        }
    }
    let mut done_by_weekday = [0_u32; 7];
    for entry in &in_range {
        if entry.completed {
            done_by_weekday[DayOfWeek::from_chrono(entry.date.weekday()).index()] += 1;
        }
    }
    let mut weekday_rates = [0.0_f64; 7];
    let mut best: Option<(usize, f64)> = None;
    for index in 0..7 {
        if due_by_weekday[index] > 0 {
            let rate = (f64::from(done_by_weekday[index]) / f64::from(due_by_weekday[index]))
                .clamp(0.0, 1.0);
            weekday_rates[index] = rate;
            if best.is_none_or(|(_, best_rate)| rate > best_rate) {
                best = Some((index, rate));
            }
        }
    }

    let streak = habit.streak(&completed_dates, &skipped_dates, today, week_start);
    let total_amount = in_range.iter().map(|entry| entry.amount).sum();

    HabitStats {
        habit_id: habit.id,
        habit_name: habit.name.to_string(),
        category: habit.category.clone(),
        days_in_range: range.days(),
        expected_completions: expected,
        completed,
        completion_rate: raw_ratio.clamp(0.0, 1.0),
        raw_completion_ratio: raw_ratio,
        total_amount,
        current_streak: streak.current,
        longest_streak: streak.longest,
        streak_unit: streak.unit.unwrap_or(StreakUnit::Days),
        weekday_rates,
        best_weekday: best.map(|(index, _)| DayOfWeek::from_index(index)),
    }
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};
    use habits_domain::habit::HabitSchedule;
    use habits_domain::values::{HabitName, TargetAmount};

    use super::*;

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn habit() -> Habit {
        Habit::new(
            HabitName::new("Чтение").unwrap(),
            HabitSchedule::Daily,
            TargetAmount::one(),
            Utc.with_ymd_and_hms(2026, 1, 1, 12, 0, 0).unwrap(),
        )
        .unwrap()
    }

    fn entry(habit: &Habit, day: NaiveDate, completed: bool) -> HabitEntry {
        let mut entry = HabitEntry::log(habit, day, 1.0, "", Utc::now()).unwrap();
        entry.completed = completed;
        entry
    }

    #[test]
    fn completion_rate_and_streak() {
        let habit = habit();
        let range = DateRange::new(date(2026, 2, 1), date(2026, 2, 7)).unwrap();
        let entries = vec![
            entry(&habit, date(2026, 2, 1), true),
            entry(&habit, date(2026, 2, 2), true),
            entry(&habit, date(2026, 2, 3), false),
            entry(&habit, date(2026, 2, 6), true),
        ];
        let stats = habit_stats(&habit, &entries, range, date(2026, 2, 7), DayOfWeek::Monday);
        assert_eq!(stats.completed, 3);
        assert!((stats.expected_completions - 7.0).abs() < 1e-9);
        assert!((stats.completion_rate - 3.0 / 7.0).abs() < 1e-9);
        // Today (Feb 7) is not checked yet, but yesterday's completion counts.
        assert_eq!(stats.current_streak, 1);
        assert_eq!(stats.longest_streak, 2);
    }

    #[test]
    fn weekdays_rates_are_grouped_monday_first() {
        let habit = Habit::new(
            HabitName::new("Спорт").unwrap(),
            HabitSchedule::weekdays([DayOfWeek::Monday]).unwrap(),
            TargetAmount::one(),
            Utc.with_ymd_and_hms(2026, 1, 1, 12, 0, 0).unwrap(),
        )
        .unwrap();
        let range = DateRange::new(date(2026, 2, 2), date(2026, 2, 15)).unwrap();
        let entries = vec![
            entry(&habit, date(2026, 2, 2), true),
            entry(&habit, date(2026, 2, 9), true),
        ];
        let stats = habit_stats(
            &habit,
            &entries,
            range,
            date(2026, 2, 15),
            DayOfWeek::Monday,
        );
        assert!((stats.weekday_rates[0] - 1.0).abs() < 1e-9);
        assert_eq!(stats.best_weekday, Some(DayOfWeek::Monday));
        assert_eq!(stats.streak_unit, StreakUnit::Days);
    }

    #[test]
    fn other_habits_entries_are_ignored() {
        let habit = habit();
        let other = Habit::new(
            HabitName::new("Другая").unwrap(),
            HabitSchedule::Daily,
            TargetAmount::one(),
            Utc.with_ymd_and_hms(2026, 1, 1, 12, 0, 0).unwrap(),
        )
        .unwrap();
        let range = DateRange::new(date(2026, 2, 1), date(2026, 2, 7)).unwrap();
        let entries = vec![entry(&other, date(2026, 2, 1), true)];
        let stats = habit_stats(&habit, &entries, range, date(2026, 2, 7), DayOfWeek::Monday);
        assert_eq!(stats.completed, 0);
    }
}
