//! Per-habit completion statistics and streak summaries.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{Datelike as _, Days, NaiveDate};
use habits_domain::days::DayOfWeek;
use habits_domain::habit::{Habit, HabitSchedule, HabitScheduleVersion};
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
    /// Expected completions after lifecycle, pauses, skips and quota buckets.
    pub expected_completions: f64,
    /// Actual full completions on eligible days (may exceed a flexible quota).
    pub completed: u32,
    /// Completion ratio clamped to `0..=1` for progress displays.
    pub completion_rate: f64,
    /// Unclamped ratio: a flexible habit may exceed its quota.
    pub raw_completion_ratio: f64,
    pub total_amount: f64,
    pub current_streak: u32,
    pub longest_streak: u32,
    pub streak_unit: StreakUnit,
    /// Completion rate per weekday, Monday first. `0` when no expectation.
    pub weekday_rates: [f64; 7],
    pub best_weekday: Option<DayOfWeek>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum QuotaKey {
    Week(NaiveDate, u8),
    Month(i32, u32, u8),
}

#[derive(Debug, Default)]
struct QuotaBucket {
    quota: u8,
    eligible: BTreeSet<NaiveDate>,
}

impl QuotaKey {
    fn period_days(&self) -> u32 {
        match self {
            Self::Week(_, _) => 7,
            Self::Month(year, month, _) => days_in_month(*year, *month),
        }
    }
}

fn days_in_month(year: i32, month: u32) -> u32 {
    let first = NaiveDate::from_ymd_opt(year, month, 1);
    let next = if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1)
    };
    first
        .zip(next)
        .and_then(|(first, next)| (next - first).num_days().try_into().ok())
        .unwrap_or(30)
}

fn week_start_of(date: NaiveDate, week_start: DayOfWeek) -> NaiveDate {
    let days_from_start =
        (date.weekday().num_days_from_monday() + 7 - week_start.index() as u32) % 7;
    date - Days::new(u64::from(days_from_start))
}

/// Computes statistics for one habit using the full lifecycle context.
///
/// `entries` is the full history of the habit (used for streaks), while
/// `range` limits completion-rate calculations. Future dates and dates after
/// `today` are never counted as expected misses.
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn habit_stats_with(
    habit: &Habit,
    entries: &[HabitEntry],
    range: DateRange,
    today: NaiveDate,
    week_start: DayOfWeek,
    versions: &[HabitScheduleVersion],
    global_pause: Option<(NaiveDate, NaiveDate)>,
) -> HabitStats {
    let history: Vec<&HabitEntry> = entries
        .iter()
        .filter(|entry| entry.habit_id == habit.id)
        .collect();
    let by_date: BTreeMap<NaiveDate, &HabitEntry> =
        history.iter().map(|entry| (entry.date, *entry)).collect();
    let skipped_dates: BTreeSet<NaiveDate> = history
        .iter()
        .filter(|entry| entry.skipped)
        .map(|entry| entry.date)
        .collect();
    let relapsed_dates: BTreeSet<NaiveDate> = history
        .iter()
        .filter(|entry| !entry.skipped && !entry.completed && entry.amount > 0.0)
        .map(|entry| entry.date)
        .collect();
    let due_on = |date: NaiveDate| habit.is_due_on_with(date, versions, global_pause);

    let range_days: Vec<NaiveDate> = range.iter_dates().filter(|date| *date <= today).collect();

    // ---- negative (quit) habits: all non-lapsed past due days are clean ----
    if habit.negative {
        let mut clean_dates: BTreeSet<NaiveDate> = BTreeSet::new();
        let start = habit
            .start_date
            .map_or(habit.created_at.date_naive(), |start| {
                start.max(habit.created_at.date_naive())
            });
        let end = habit.end_date.map_or(today, |end| end.min(today));
        if start <= end {
            for offset in 0..=(end - start).num_days() {
                let date = start + Days::new(u64::try_from(offset).unwrap_or(0));
                if !due_on(date) || skipped_dates.contains(&date) || relapsed_dates.contains(&date)
                {
                    continue;
                }
                if date < today || by_date.get(&date).is_some_and(|entry| entry.completed) {
                    clean_dates.insert(date);
                }
            }
        }
        let eligible: Vec<NaiveDate> = range_days
            .iter()
            .copied()
            .filter(|date| due_on(*date) && !skipped_dates.contains(date))
            .collect();
        let expected = eligible.len() as f64;
        let completed_dates: Vec<NaiveDate> = eligible
            .iter()
            .copied()
            .filter(|date| clean_dates.contains(date))
            .collect();
        let completed = u32::try_from(completed_dates.len()).unwrap_or(u32::MAX);
        let raw_ratio = if expected > 0.0 {
            f64::from(completed) / expected
        } else {
            0.0
        };

        let mut due_by_weekday = [0_u32; 7];
        for date in &eligible {
            due_by_weekday[DayOfWeek::from_chrono(date.weekday()).index()] += 1;
        }
        let mut done_by_weekday = [0_u32; 7];
        for date in &completed_dates {
            done_by_weekday[DayOfWeek::from_chrono(date.weekday()).index()] += 1;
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
        let streak = habit.streak_with_due(
            &clean_dates,
            &relapsed_dates,
            &skipped_dates,
            today,
            week_start,
            &due_on,
        );
        let total_amount = range_days
            .iter()
            .filter_map(|date| by_date.get(date))
            .filter(|entry| !entry.skipped)
            .map(|entry| entry.amount)
            .filter(|amount| amount.is_finite())
            .sum();

        return HabitStats {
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
        };
    }

    // ---- positive habits: fixed schedule vs flexible quota buckets --------
    let mut expected = 0.0_f64;
    let mut completed_eligible = 0_u32;
    let mut counted_for_rate = 0.0_f64;
    let mut due_by_weekday = [0_u32; 7];
    let mut done_by_weekday = [0_u32; 7];
    let mut buckets: BTreeMap<QuotaKey, QuotaBucket> = BTreeMap::new();
    let mut full_completed_dates: BTreeSet<NaiveDate> = BTreeSet::new();
    let mut streak_completed: BTreeSet<NaiveDate> = BTreeSet::new();

    for &date in &range_days {
        if !habit.is_active_on(date) || skipped_dates.contains(&date) {
            continue;
        }
        let schedule = habit.schedule_on(date, versions);
        let planned = habit.end_date.is_none_or(|end| date <= end)
            && !habit.is_paused_on(date)
            && !global_pause.is_some_and(|(from, until)| from <= date && date <= until);
        if !planned {
            continue;
        }
        let entry = by_date.get(&date).copied();
        match schedule {
            HabitSchedule::TimesPerWeek { times } => {
                if let Some(entry) = entry
                    && !entry.skipped
                    && (entry.completed
                        || habit
                            .min_amount
                            .is_some_and(|min| entry.amount >= min && entry.amount > 0.0))
                {
                    streak_completed.insert(date);
                }
                let key = QuotaKey::Week(week_start_of(date, week_start), *times);
                let bucket = buckets.entry(key).or_insert_with(|| QuotaBucket {
                    quota: *times,
                    eligible: BTreeSet::new(),
                });
                bucket.eligible.insert(date);
                if entry.is_some_and(|entry| entry.completed && !entry.skipped) {
                    full_completed_dates.insert(date);
                }
            }
            HabitSchedule::TimesPerMonth { times } => {
                if let Some(entry) = entry
                    && !entry.skipped
                    && (entry.completed
                        || habit
                            .min_amount
                            .is_some_and(|min| entry.amount >= min && entry.amount > 0.0))
                {
                    streak_completed.insert(date);
                }
                let key = QuotaKey::Month(date.year(), date.month(), *times);
                let bucket = buckets.entry(key).or_insert_with(|| QuotaBucket {
                    quota: *times,
                    eligible: BTreeSet::new(),
                });
                bucket.eligible.insert(date);
                if entry.is_some_and(|entry| entry.completed && !entry.skipped) {
                    full_completed_dates.insert(date);
                }
            }
            _ => {
                if !schedule.is_due_on(date) {
                    continue;
                }
                let weekday = DayOfWeek::from_chrono(date.weekday()).index();
                due_by_weekday[weekday] += 1;
                expected += 1.0;
                if let Some(entry) = entry
                    && !entry.skipped
                    && (entry.completed
                        || habit
                            .min_amount
                            .is_some_and(|min| entry.amount >= min && entry.amount > 0.0))
                {
                    streak_completed.insert(date);
                }
                if entry.is_some_and(|entry| entry.completed && !entry.skipped) {
                    completed_eligible = completed_eligible.saturating_add(1);
                    counted_for_rate += 1.0;
                    done_by_weekday[weekday] += 1;
                    full_completed_dates.insert(date);
                }
            }
        }
    }

    for (key, bucket) in &buckets {
        let eligible_days = bucket.eligible.len() as f64;
        let period_days = f64::from(key.period_days().max(1));
        let quota = f64::from(bucket.quota);
        let bucket_expected = (quota * eligible_days / period_days)
            .min(eligible_days)
            .min(quota);
        expected += bucket_expected;
        let done = bucket
            .eligible
            .iter()
            .filter(|date| full_completed_dates.contains(date))
            .count();
        let done_u32 = u32::try_from(done).unwrap_or(u32::MAX);
        completed_eligible = completed_eligible.saturating_add(done_u32);
        counted_for_rate += f64::from(done_u32).min(quota);
        for date in &bucket.eligible {
            let weekday = DayOfWeek::from_chrono(date.weekday()).index();
            due_by_weekday[weekday] += 1;
            if full_completed_dates.contains(date) {
                done_by_weekday[weekday] += 1;
            }
        }
    }

    let raw_ratio = if expected > 0.0 {
        f64::from(completed_eligible) / expected
    } else {
        0.0
    };
    let completion_rate = if expected > 0.0 {
        (counted_for_rate / expected).clamp(0.0, 1.0)
    } else {
        0.0
    };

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

    let streak = habit.streak_with_due(
        &streak_completed,
        &BTreeSet::new(),
        &skipped_dates,
        today,
        week_start,
        &due_on,
    );
    let total_amount = range_days
        .iter()
        .filter_map(|date| by_date.get(date))
        .filter(|entry| !entry.skipped)
        .map(|entry| entry.amount)
        .filter(|amount| amount.is_finite())
        .sum();

    HabitStats {
        habit_id: habit.id,
        habit_name: habit.name.to_string(),
        category: habit.category.clone(),
        days_in_range: range.days(),
        expected_completions: expected,
        completed: completed_eligible,
        completion_rate,
        raw_completion_ratio: raw_ratio,
        total_amount,
        current_streak: streak.current,
        longest_streak: streak.longest,
        streak_unit: streak.unit.unwrap_or(StreakUnit::Days),
        weekday_rates,
        best_weekday: best.map(|(index, _)| DayOfWeek::from_index(index)),
    }
}

/// Backwards-compatible wrapper without versioned schedules or global pause.
#[must_use]
pub fn habit_stats(
    habit: &Habit,
    entries: &[HabitEntry],
    range: DateRange,
    today: NaiveDate,
    week_start: DayOfWeek,
) -> HabitStats {
    habit_stats_with(habit, entries, range, today, week_start, &[], None)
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

    #[test]
    fn lifecycle_and_pauses_limit_expected_days() {
        let mut habit = habit();
        habit.start_date = Some(date(2026, 2, 20));
        habit.end_date = Some(date(2026, 2, 25));
        let range = DateRange::new(date(2026, 2, 1), date(2026, 2, 28)).unwrap();
        let entries: Vec<HabitEntry> = (20..=25)
            .map(|day| entry(&habit, date(2026, 2, day), true))
            .collect();
        let stats = habit_stats(
            &habit,
            &entries,
            range,
            date(2026, 2, 28),
            DayOfWeek::Monday,
        );
        assert!((stats.expected_completions - 6.0).abs() < 1e-9);
        assert_eq!(stats.completed, 6);
        assert!((stats.completion_rate - 1.0).abs() < 1e-9);

        let mut paused = habit.clone();
        paused.start_date = None;
        paused.end_date = None;
        paused.set_pause_range(Some(date(2026, 2, 10)), Some(date(2026, 2, 20)));
        let paused_stats = habit_stats(&paused, &[], range, date(2026, 2, 28), DayOfWeek::Monday);
        // February 2026 has 28 days; 11 paused days leave 17 expected.
        assert!((paused_stats.expected_completions - 17.0).abs() < 1e-9);
    }

    #[test]
    fn skipped_days_do_not_count_as_missed() {
        let habit = habit();
        let range = DateRange::new(date(2026, 2, 1), date(2026, 2, 7)).unwrap();
        let mut entries = vec![
            entry(&habit, date(2026, 2, 1), true),
            entry(&habit, date(2026, 2, 2), true),
        ];
        for day in 3..=7 {
            entries.push(HabitEntry::skip(&habit, date(2026, 2, day), "x", Utc::now()).unwrap());
        }
        let stats = habit_stats(&habit, &entries, range, date(2026, 2, 7), DayOfWeek::Monday);
        assert!((stats.expected_completions - 2.0).abs() < 1e-9);
        assert_eq!(stats.completed, 2);
        assert!((stats.completion_rate - 1.0).abs() < 1e-9);
    }

    #[test]
    fn completed_on_non_due_day_does_not_inflate_rate() {
        let mut habit = Habit::new(
            HabitName::new("Спорт").unwrap(),
            HabitSchedule::weekdays([DayOfWeek::Monday]).unwrap(),
            TargetAmount::one(),
            Utc.with_ymd_and_hms(2026, 1, 1, 12, 0, 0).unwrap(),
        )
        .unwrap();
        let range = DateRange::new(date(2026, 2, 2), date(2026, 3, 1)).unwrap();
        let tuesdays = [
            date(2026, 2, 3),
            date(2026, 2, 10),
            date(2026, 2, 17),
            date(2026, 2, 24),
        ];
        let entries: Vec<HabitEntry> = tuesdays
            .iter()
            .map(|day| entry(&habit, *day, true))
            .collect();
        let stats = habit_stats(&habit, &entries, range, date(2026, 3, 1), DayOfWeek::Monday);
        assert_eq!(stats.completed, 0);
        assert!((stats.expected_completions - 4.0).abs() < 1e-9);
        assert_eq!(stats.completion_rate, 0.0);
        habit.rename(HabitName::new("Спорт 2").unwrap());
    }

    #[test]
    fn flexible_quota_uses_calendar_buckets() {
        let habit = Habit::new(
            HabitName::new("Бег").unwrap(),
            HabitSchedule::times_per_month(31).unwrap(),
            TargetAmount::one(),
            Utc.with_ymd_and_hms(2026, 1, 1, 12, 0, 0).unwrap(),
        )
        .unwrap();
        let range = DateRange::new(date(2026, 2, 1), date(2026, 2, 28)).unwrap();
        let entries: Vec<HabitEntry> = range
            .iter_dates()
            .map(|day| entry(&habit, day, true))
            .collect();
        let stats = habit_stats(
            &habit,
            &entries,
            range,
            date(2026, 2, 28),
            DayOfWeek::Monday,
        );
        assert!((stats.expected_completions - 28.0).abs() < 1e-9);
        assert_eq!(stats.completed, 28);
        assert!((stats.completion_rate - 1.0).abs() < 1e-9);
    }

    #[test]
    fn negative_habit_counts_implicit_clean_days() {
        let mut quit = Habit::new(
            HabitName::new("Не курить").unwrap(),
            HabitSchedule::Daily,
            TargetAmount::one(),
            Utc.with_ymd_and_hms(2026, 2, 1, 12, 0, 0).unwrap(),
        )
        .unwrap();
        quit.negative = true;
        let range = DateRange::new(date(2026, 2, 1), date(2026, 2, 10)).unwrap();
        let stats = habit_stats(&quit, &[], range, date(2026, 2, 10), DayOfWeek::Monday);
        // Feb 1-9 are past clean days; today is not over yet.
        assert_eq!(stats.completed, 9);
        assert!((stats.expected_completions - 10.0).abs() < 1e-9);
        assert_eq!(stats.current_streak, 9);
        assert!((stats.completion_rate - 0.9).abs() < 1e-9);
    }

    #[test]
    fn schedule_versions_keep_history_stable() {
        let mut habit = Habit::new(
            HabitName::new("Чтение").unwrap(),
            HabitSchedule::Daily,
            TargetAmount::one(),
            Utc.with_ymd_and_hms(2026, 1, 1, 12, 0, 0).unwrap(),
        )
        .unwrap();
        let versions = vec![
            HabitScheduleVersion {
                schedule: HabitSchedule::Daily,
                valid_from: date(2026, 1, 1),
                valid_to: Some(date(2026, 1, 31)),
            },
            HabitScheduleVersion {
                schedule: HabitSchedule::weekdays([DayOfWeek::Monday]).unwrap(),
                valid_from: date(2026, 2, 1),
                valid_to: None,
            },
        ];
        habit.schedule = versions[1].schedule.clone();
        let range = DateRange::new(date(2026, 1, 1), date(2026, 1, 31)).unwrap();
        let entries: Vec<HabitEntry> = range
            .iter_dates()
            .map(|day| entry(&habit, day, true))
            .collect();
        let stats = habit_stats_with(
            &habit,
            &entries,
            range,
            date(2026, 2, 1),
            DayOfWeek::Monday,
            &versions,
            None,
        );
        assert!((stats.expected_completions - 31.0).abs() < 1e-9);
        assert_eq!(stats.completed, 31);
        assert!((stats.completion_rate - 1.0).abs() < 1e-9);
    }

    #[test]
    fn global_pause_excludes_days_without_erasing_history() {
        let habit = habit();
        let range = DateRange::new(date(2026, 2, 1), date(2026, 2, 7)).unwrap();
        let entries: Vec<HabitEntry> = [1_u32, 2, 6]
            .into_iter()
            .map(|day| entry(&habit, date(2026, 2, day), true))
            .collect();
        let stats = habit_stats_with(
            &habit,
            &entries,
            range,
            date(2026, 2, 7),
            DayOfWeek::Monday,
            &[],
            Some((date(2026, 2, 3), date(2026, 2, 5))),
        );
        assert!((stats.expected_completions - 4.0).abs() < 1e-9);
        assert_eq!(stats.completed, 3);
        assert_eq!(stats.current_streak, 3);
    }

    #[test]
    fn minimum_level_keeps_streak_but_not_full_completion() {
        let mut habit = habit();
        habit
            .apply_extended(
                Some(0.5),
                None,
                None,
                false,
                "",
                Vec::new(),
                BTreeMap::new(),
            )
            .unwrap();
        habit.target = TargetAmount::new(2.0).unwrap();
        let range = DateRange::new(date(2026, 2, 1), date(2026, 2, 1)).unwrap();
        let entry = HabitEntry::log(&habit, date(2026, 2, 1), 1.0, "", Utc::now()).unwrap();
        assert!(!entry.completed);
        let stats = habit_stats(&habit, &[entry], range, date(2026, 2, 1), DayOfWeek::Monday);
        assert_eq!(stats.completed, 0);
        assert_eq!(stats.current_streak, 1);
    }
}
