//! Streak rules.
//!
//! Daily-like schedules count consecutive *due* days. A flexible weekly quota
//! counts consecutive *weeks* in which the quota was reached. The current day
//! and the current week are always given a grace period: an unfinished period
//! never breaks yesterday's streak.

use std::collections::BTreeSet;

use chrono::{Datelike, NaiveDate};

use crate::days::DayOfWeek;
use crate::habit::{Habit, HabitSchedule};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StreakUnit {
    Days,
    Weeks,
    Months,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StreakSummary {
    pub current: u32,
    pub longest: u32,
    pub unit: Option<StreakUnit>,
}

impl StreakSummary {
    #[must_use]
    fn empty(unit: StreakUnit) -> Self {
        Self {
            current: 0,
            longest: 0,
            unit: Some(unit),
        }
    }
}

#[must_use]
pub fn calculate(
    habit: &Habit,
    completed_dates: &BTreeSet<NaiveDate>,
    skipped_dates: &BTreeSet<NaiveDate>,
    today: NaiveDate,
    week_start: DayOfWeek,
) -> StreakSummary {
    calculate_with_lapses(
        habit,
        completed_dates,
        &BTreeSet::new(),
        skipped_dates,
        today,
        week_start,
    )
}

/// Like [`calculate`], but also knows the dates of recorded lapses for a
/// habit to give up: a lapse today resets the current clean streak at once.
#[must_use]
pub fn calculate_with_lapses(
    habit: &Habit,
    completed_dates: &BTreeSet<NaiveDate>,
    relapsed_dates: &BTreeSet<NaiveDate>,
    skipped_dates: &BTreeSet<NaiveDate>,
    today: NaiveDate,
    week_start: DayOfWeek,
) -> StreakSummary {
    calculate_with_due(
        habit,
        completed_dates,
        relapsed_dates,
        skipped_dates,
        today,
        week_start,
        &|date| habit.is_due_on(date),
    )
}

/// Full lifecycle-aware streak calculation. `due_on` is the single source of
/// truth for which days belong to the habit (creation, archive, pauses,
/// schedule versions, global pause).
#[must_use]
pub fn calculate_with_due(
    habit: &Habit,
    completed_dates: &BTreeSet<NaiveDate>,
    relapsed_dates: &BTreeSet<NaiveDate>,
    skipped_dates: &BTreeSet<NaiveDate>,
    today: NaiveDate,
    week_start: DayOfWeek,
    due_on: &dyn Fn(NaiveDate) -> bool,
) -> StreakSummary {
    if habit.negative {
        let summary = daily_streak(habit, completed_dates, skipped_dates, today, due_on);
        if relapsed_dates.contains(&today) {
            return StreakSummary {
                current: 0,
                longest: summary.longest,
                unit: summary.unit,
            };
        }
        return summary;
    }
    match habit.schedule {
        HabitSchedule::TimesPerWeek { times } => {
            weekly_streak(habit, completed_dates, today, week_start, times, due_on)
        }
        HabitSchedule::TimesPerMonth { times } => {
            monthly_streak(habit, completed_dates, today, times, due_on)
        }
        _ => daily_streak(habit, completed_dates, skipped_dates, today, due_on),
    }
}

fn start_of_month(date: NaiveDate) -> NaiveDate {
    NaiveDate::from_ymd_opt(date.year(), date.month(), 1).unwrap_or(date)
}

fn next_month_start(date: NaiveDate) -> NaiveDate {
    let (year, month) = if date.month() == 12 {
        (date.year() + 1, 1)
    } else {
        (date.year(), date.month() + 1)
    };
    NaiveDate::from_ymd_opt(year, month, 1).unwrap_or(date)
}

fn monthly_streak(
    habit: &Habit,
    completed_dates: &BTreeSet<NaiveDate>,
    today: NaiveDate,
    quota: u8,
    due_on: &dyn Fn(NaiveDate) -> bool,
) -> StreakSummary {
    let creation = habit
        .start_date
        .map_or(habit.created_at.date_naive(), |start| {
            start.max(habit.created_at.date_naive())
        });
    if today < creation {
        return StreakSummary::empty(StreakUnit::Months);
    }
    let quota = u32::from(quota);
    let creation_month = start_of_month(creation);
    let current_month = start_of_month(today);
    let count_in_month = |month: NaiveDate| -> u32 {
        let next = next_month_start(month);
        completed_dates
            .range(month..next)
            .filter(|date| **date <= today && due_on(**date))
            .count() as u32
    };
    let mut current = 0_u32;
    let mut month = current_month;
    if count_in_month(month) >= quota {
        current += 1;
    }
    while month > creation_month {
        let previous_last = month.pred_opt().unwrap_or(month);
        month = start_of_month(previous_last);
        if count_in_month(month) >= quota {
            current += 1;
        } else {
            break;
        }
    }
    let mut longest = 0_u32;
    let mut run = 0_u32;
    let mut month = creation_month;
    while month <= current_month {
        if count_in_month(month) >= quota {
            run += 1;
            longest = longest.max(run);
        } else if month < current_month {
            run = 0;
        }
        month = next_month_start(month);
    }
    StreakSummary {
        current,
        longest,
        unit: Some(StreakUnit::Months),
    }
}

fn daily_streak(
    habit: &Habit,
    completed_dates: &BTreeSet<NaiveDate>,
    skipped_dates: &BTreeSet<NaiveDate>,
    today: NaiveDate,
    due_on: &dyn Fn(NaiveDate) -> bool,
) -> StreakSummary {
    let creation = habit
        .start_date
        .map_or(habit.created_at.date_naive(), |start| {
            start.max(habit.created_at.date_naive())
        });
    let end = habit.end_date.map_or(today, |end| end.min(today));
    if today < creation {
        return StreakSummary::empty(StreakUnit::Days);
    }

    // Paused, excused and out-of-plan days are not expected: they neither
    // count nor break the streak.
    let due_dates: Vec<NaiveDate> = creation
        .iter_days()
        .take_while(|date| *date <= end)
        .filter(|date| due_on(*date) && !skipped_dates.contains(date))
        .collect();

    let mut current = 0_u32;
    for date in due_dates.iter().rev() {
        // Today is not over yet: an unchecked habit does not break the streak.
        if *date == today && !completed_dates.contains(date) {
            continue;
        }
        if completed_dates.contains(date) {
            current += 1;
        } else {
            break;
        }
    }

    let mut longest = 0_u32;
    let mut run = 0_u32;
    for date in &due_dates {
        if completed_dates.contains(date) {
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }

    StreakSummary {
        current,
        longest,
        unit: Some(StreakUnit::Days),
    }
}

/// Monday-based start of the week containing `date`, shifted by `week_start`.
#[must_use]
fn start_of_week(date: NaiveDate, week_start: DayOfWeek) -> NaiveDate {
    let days_since_start =
        (date.weekday().num_days_from_monday() + 7 - week_start.index() as u32) % 7;
    date - chrono::Days::new(u64::from(days_since_start))
}

fn weekly_streak(
    habit: &Habit,
    completed_dates: &BTreeSet<NaiveDate>,
    today: NaiveDate,
    week_start: DayOfWeek,
    quota: u8,
    due_on: &dyn Fn(NaiveDate) -> bool,
) -> StreakSummary {
    let creation = habit
        .start_date
        .map_or(habit.created_at.date_naive(), |start| {
            start.max(habit.created_at.date_naive())
        });
    if today < creation {
        return StreakSummary::empty(StreakUnit::Weeks);
    }
    let quota = u32::from(quota);
    let creation_week = start_of_week(creation, week_start);
    let current_week = start_of_week(today, week_start);

    let count_in_week = |week: NaiveDate| -> u32 {
        let end = week + chrono::Days::new(6);
        completed_dates
            .range(week..=end)
            .filter(|date| **date <= today && due_on(**date))
            .count() as u32
    };

    let mut current = 0_u32;
    let mut week = current_week;
    if count_in_week(week) >= quota {
        current += 1;
    }
    while week > creation_week {
        week = start_of_week(week - chrono::Days::new(7), week_start);
        if count_in_week(week) >= quota {
            current += 1;
        } else {
            break;
        }
    }

    let mut longest = 0_u32;
    let mut run = 0_u32;
    let mut week = creation_week;
    while week <= current_week {
        if count_in_week(week) >= quota {
            run += 1;
            longest = longest.max(run);
        } else if week < current_week {
            // The current, still running week cannot break the best streak.
            run = 0;
        }
        week = week + chrono::Days::new(7);
    }

    StreakSummary {
        current,
        longest,
        unit: Some(StreakUnit::Weeks),
    }
}

#[cfg(test)]
mod tests {
    use chrono::{NaiveDate, TimeZone, Utc};

    use super::*;
    use crate::habit::HabitSchedule;
    use crate::values::{HabitName, TargetAmount};

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).expect("valid date")
    }

    fn habit(schedule: HabitSchedule, created: NaiveDate) -> Habit {
        Habit::new(
            HabitName::new("Тест").unwrap(),
            schedule,
            TargetAmount::one(),
            Utc.with_ymd_and_hms(created.year(), created.month(), created.day(), 12, 0, 0)
                .unwrap(),
        )
        .unwrap()
    }

    fn dates(values: &[NaiveDate]) -> BTreeSet<NaiveDate> {
        values.iter().copied().collect()
    }

    use chrono::Datelike;

    #[test]
    fn daily_streak_counts_consecutive_days() {
        let h = habit(HabitSchedule::Daily, date(2026, 1, 1));
        let done = dates(&[date(2026, 2, 1), date(2026, 2, 2), date(2026, 2, 3)]);
        let summary = calculate(
            &h,
            &done,
            &BTreeSet::new(),
            date(2026, 2, 4),
            DayOfWeek::Monday,
        );
        assert_eq!(summary.current, 3);
        assert_eq!(summary.longest, 3);
        assert_eq!(summary.unit, Some(StreakUnit::Days));
    }

    #[test]
    fn today_has_a_grace_period() {
        let h = habit(HabitSchedule::Daily, date(2026, 1, 1));
        let done = dates(&[date(2026, 2, 1), date(2026, 2, 2)]);
        let summary = calculate(
            &h,
            &done,
            &BTreeSet::new(),
            date(2026, 2, 3),
            DayOfWeek::Monday,
        );
        assert_eq!(summary.current, 2);
    }

    #[test]
    fn missing_yesterday_breaks_current_streak() {
        let h = habit(HabitSchedule::Daily, date(2026, 1, 1));
        let done = dates(&[date(2026, 1, 30), date(2026, 1, 31)]);
        let summary = calculate(
            &h,
            &done,
            &BTreeSet::new(),
            date(2026, 2, 3),
            DayOfWeek::Monday,
        );
        assert_eq!(summary.current, 0);
        assert_eq!(summary.longest, 2);
    }

    #[test]
    fn weekdays_streak_skips_non_due_days() {
        let h = habit(
            HabitSchedule::weekdays([DayOfWeek::Monday, DayOfWeek::Wednesday]).unwrap(),
            date(2026, 1, 1),
        );
        // 2026-02-02 is Monday, 2026-02-04 Wednesday, 2026-02-09 Monday.
        let done = dates(&[date(2026, 2, 2), date(2026, 2, 4), date(2026, 2, 9)]);
        let summary = calculate(
            &h,
            &done,
            &BTreeSet::new(),
            date(2026, 2, 10),
            DayOfWeek::Monday,
        );
        assert_eq!(summary.current, 3);
    }

    #[test]
    fn weekly_quota_counts_weeks_not_days() {
        let h = habit(HabitSchedule::times_per_week(2).unwrap(), date(2026, 1, 1));
        // Week of Feb 2: 2 entries; week of Feb 9: 1 entry (quota not met yet).
        let done = dates(&[date(2026, 2, 2), date(2026, 2, 3), date(2026, 2, 9)]);
        let summary = calculate(
            &h,
            &done,
            &BTreeSet::new(),
            date(2026, 2, 10),
            DayOfWeek::Monday,
        );
        assert_eq!(summary.current, 1);
        assert_eq!(summary.unit, Some(StreakUnit::Weeks));
    }

    #[test]
    fn weekly_longest_is_preserved_mid_week() {
        let h = habit(HabitSchedule::times_per_week(1).unwrap(), date(2026, 1, 1));
        let done = dates(&[date(2026, 2, 2), date(2026, 2, 9)]);
        // Current week (Feb 9) has one entry, next week has none yet.
        let summary = calculate(
            &h,
            &done,
            &BTreeSet::new(),
            date(2026, 2, 17),
            DayOfWeek::Monday,
        );
        // The current week has not ended yet, so the two finished weeks still count.
        assert_eq!(summary.current, 2);
        assert_eq!(summary.longest, 2);
    }
}
