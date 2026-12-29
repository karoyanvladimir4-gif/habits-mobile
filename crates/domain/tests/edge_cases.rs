//! Domain boundary tests: leap years, long streaks, invalid dates, extreme values.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{Datelike as _, Days, NaiveDate, NaiveTime, TimeZone as _, Utc};
use habits_domain::days::DayOfWeek;
use habits_domain::error::DomainError;
use habits_domain::habit::{Habit, HabitSchedule, HabitSubtask};
use habits_domain::habit_entry::HabitEntry;
use habits_domain::journal::JournalEntry;
use habits_domain::range::DateRange;
use habits_domain::settings::AppSettings;
use habits_domain::values::{HabitName, Minutes, Rating, TargetAmount};

fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

fn daily_habit() -> Habit {
    Habit::new(
        HabitName::new("Чтение").unwrap(),
        HabitSchedule::Daily,
        TargetAmount::one(),
        Utc.with_ymd_and_hms(2023, 1, 1, 9, 0, 0).unwrap(),
    )
    .unwrap()
}

#[test]
fn leap_day_is_counted_by_daily_and_monthly_schedules() {
    let daily = HabitSchedule::Daily;
    assert!(daily.is_due_on(date(2024, 2, 29)));
    assert!(daily.is_due_on(date(2024, 3, 1)));

    let month_end = HabitSchedule::month_days([31]).unwrap();
    assert!(month_end.is_due_on(date(2024, 1, 31)));
    assert!(
        !month_end.is_due_on(date(2024, 2, 29)),
        "February has no 31st"
    );
    assert!(!month_end.is_due_on(date(2025, 2, 28)));
    assert!(month_end.is_due_on(date(2024, 3, 31)));

    let range = DateRange::new(date(2024, 2, 1), date(2024, 2, 29)).unwrap();
    assert_eq!(range.days(), 29);
    assert_eq!(daily.expected_completions(range), 29.0);
    let year = DateRange::new(date(2024, 1, 1), date(2024, 12, 31)).unwrap();
    assert_eq!(year.days(), 366, "2024 is a leap year");
}

#[test]
fn five_year_daily_streak_including_leap_days_is_continuous() {
    let habit = daily_habit();
    let today = date(2027, 12, 31);
    let mut completed = BTreeSet::new();
    let mut day = date(2023, 1, 1);
    while day <= today {
        completed.insert(day);
        day = day.succ_opt().unwrap();
    }
    assert_eq!(completed.len(), 1826, "5 years include 2024 as a leap year");
    let summary = habit.streak(&completed, &BTreeSet::new(), today, DayOfWeek::Monday);
    assert_eq!(summary.current, 1826);
    assert_eq!(summary.longest, 1826);
}

#[test]
fn streak_breaks_only_after_a_missed_due_day() {
    let habit = daily_habit();
    let today = date(2024, 3, 4);
    let completed: BTreeSet<NaiveDate> = [date(2024, 3, 1), date(2024, 3, 3), date(2024, 3, 4)]
        .into_iter()
        .collect();
    // March 2 (Saturday) is missing but today (March 4) is done, so the
    // current streak is 2 (Mar 3-4) and the best was 1 before it.
    let summary = habit.streak(&completed, &BTreeSet::new(), today, DayOfWeek::Monday);
    assert_eq!(summary.current, 2);
    assert_eq!(summary.longest, 2);
}

#[test]
fn invalid_ranges_and_values_are_rejected_without_panicking() {
    assert!(matches!(
        DateRange::new(date(2024, 2, 2), date(2024, 2, 1)),
        Err(DomainError::InvalidDateRange { .. })
    ));
    assert!(NaiveDate::from_ymd_opt(2025, 2, 29).is_none());
    assert!(NaiveDate::from_ymd_opt(2024, 13, 1).is_none());
    assert!(Minutes::new(0).is_err());
    assert!(Minutes::new(1441).is_err());
    assert!(Rating::new(0).is_err());
    assert!(Rating::new(6).is_err());
    assert!(TargetAmount::new(f64::NAN).is_err());
    assert!(TargetAmount::new(f64::INFINITY).is_err());
    assert!(TargetAmount::new(-1.0).is_err());
    assert!(HabitName::new("   ").is_err());
    assert!(HabitName::new("x".repeat(121)).is_err());
    assert!(HabitName::new("x".repeat(120)).is_ok());
}

#[test]
fn habit_rules_reject_inconsistent_levels_and_links() {
    let mut habit = daily_habit();
    let mut far_future = BTreeMap::new();
    far_future.insert(DayOfWeek::Monday, 2.0);
    assert!(
        habit
            .apply_extended(
                Some(5.0), // minimum above target 1.0
                None,
                None,
                false,
                "",
                Vec::new(),
                BTreeMap::new(),
            )
            .is_err()
    );
    // A failed call leaves the habit unchanged.
    assert_eq!(habit.min_amount, None);
    assert!(
        habit
            .apply_extended(
                None,
                Some(0.5),
                None,
                false,
                "night",
                Vec::new(),
                BTreeMap::new()
            )
            .is_err()
    );
    assert!(
        habit
            .apply_extended(
                None,
                None,
                None,
                false,
                "",
                vec![HabitSubtask {
                    name: "x".into(),
                    sets: 0,
                    reps: 1
                }],
                BTreeMap::new(),
            )
            .is_err()
    );
    assert!(
        habit
            .apply_extended(None, None, None, false, "", Vec::new(), far_future.clone())
            .is_ok()
    );
    assert_eq!(habit.target_for(date(2024, 3, 4)), 2.0);
    assert_eq!(habit.target_for(date(2024, 3, 5)), 1.0);
    // Weekday override: 1.5 is partial, 2.0 is normal.
    assert_eq!(habit.target_for(date(2024, 3, 4)), 2.0);
}

#[test]
fn settings_validation_catches_corrupt_and_extreme_values() {
    let mut settings = AppSettings::default();
    settings.validate().unwrap();

    settings.font_scale = 10;
    assert!(settings.validate().is_err());
    settings.font_scale = 100;

    settings.today_blocks = vec!["habits".into(), "habits".into()];
    assert!(settings.validate().is_err());
    assert_eq!(
        settings.normalized_today_blocks().len(),
        5,
        "repaired on load"
    );

    let mut ok = AppSettings {
        accent: "neon".into(),
        ..AppSettings::default()
    };
    assert!(ok.validate().is_err());
    ok.accent = "ember".into();
    ok.auto_backup_keep = 0;
    assert!(ok.validate().is_err());
    ok.auto_backup_keep = 7;
    ok.insights_period = 42;
    assert!(ok.validate().is_err());
    // New field defaults to enabled for existing stored JSON without it.
    let legacy: AppSettings = serde_json::from_str("{}").unwrap();
    assert!(legacy.auto_weekly_report);
}

#[test]
fn journal_entry_limits_and_tags_are_enforced() {
    let now = Utc.with_ymd_and_hms(2024, 2, 29, 12, 0, 0).unwrap();
    let entry = JournalEntry::new(
        date(2024, 2, 29),
        "Лист",
        "Текст",
        Some(Rating::new(5).unwrap()),
        &[],
        now,
    )
    .unwrap();
    assert_eq!(entry.content, "Текст");
    assert!(
        JournalEntry::new(
            date(2024, 2, 29),
            "Лист",
            &"x".repeat(20_001),
            None,
            &[],
            now
        )
        .is_err()
    );
    assert!(
        JournalEntry::new(
            date(2024, 2, 29),
            "Лист",
            "Текст",
            None,
            &["x".repeat(31)],
            now
        )
        .is_err()
    );
    let eleven: Vec<String> = (0..11).map(|i| format!("tag{i}")).collect();
    assert!(JournalEntry::new(date(2024, 2, 29), "Лист", "Текст", None, &eleven, now).is_err());
}

#[test]
fn entries_on_leap_day_keep_amount_and_target_rules() {
    let habit = daily_habit();
    let now = Utc.with_ymd_and_hms(2024, 2, 29, 20, 0, 0).unwrap();
    let entry = HabitEntry::log(&habit, date(2024, 2, 29), 1.0, "високосный день", now).unwrap();
    assert!(entry.completed);
    assert!(HabitEntry::log(&habit, date(2024, 2, 29), -1.0, "", now).is_err());
    assert!(HabitEntry::log(&habit, date(2024, 2, 29), f64::NAN, "", now).is_err());
    let _ = NaiveTime::from_hms_opt(23, 59, 59).unwrap();
    // Adding 366 days from Feb 29 2024 lands on Mar 1 2025.
    assert_eq!(
        date(2024, 2, 29).checked_add_days(Days::new(366)).unwrap(),
        date(2025, 3, 1)
    );
    assert_eq!(date(2024, 2, 29).weekday(), chrono::Weekday::Thu);
}
