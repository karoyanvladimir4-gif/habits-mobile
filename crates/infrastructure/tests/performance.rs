//! Repeatable local performance smoke test on a realistic five-year dataset.
//!
//! Run with `cargo test -p habits-infrastructure --test performance -- --nocapture`
//! to see the timings. Thresholds are deliberately generous because tests are
//! built without optimisations; they only catch pathological regressions
//! (N+1 queries, accidental full-table scans, unbounded threads, etc.).

use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::{Datelike as _, Days, NaiveDate, TimeZone as _, Utc};
use habits_application::data_export::{export_json, import_json};
use habits_application::ports::BackupService as _;
use habits_application::repositories::AppRepositories;
use habits_application::{HabitService, InsightsService, SettingsService};
use habits_domain::days::DayOfWeek;
use habits_domain::habit::{Habit, HabitSchedule};
use habits_domain::habit_entry::HabitEntry;
use habits_domain::journal::JournalEntry;
use habits_domain::range::DateRange;
use habits_domain::settings::AppSettings;
use habits_domain::values::{HabitName, TargetAmount};
use habits_infrastructure::{
    EncryptedBackupService, FixedClock, SqliteBackupService, SqliteDatabase, SqliteRepositories,
    SqliteUnitOfWork,
};

const HABITS: usize = 12;
const DAYS: usize = 5 * 365;

fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

fn app_repos(db: &SqliteDatabase) -> (AppRepositories, SqliteRepositories) {
    let sqlite = SqliteRepositories::new(db.clone());
    let repos = AppRepositories::new(
        Arc::new(sqlite.habits.clone()),
        Arc::new(sqlite.habit_entries.clone()),
        Arc::new(sqlite.sleep.clone()),
        Arc::new(sqlite.time_entries.clone()),
        Arc::new(sqlite.journal.clone()),
        Arc::new(sqlite.settings.clone()),
        Arc::new(sqlite.notifications.clone()),
    )
    .with_unit_of_work(Arc::new(SqliteUnitOfWork::new(db.clone())));
    (repos, sqlite)
}

fn seed(repos: &AppRepositories) -> NaiveDate {
    let today = date(2026, 12, 31);
    let start = today - Days::new((DAYS - 1) as u64);
    let created = Utc.with_ymd_and_hms(2020, 1, 1, 9, 0, 0).unwrap();
    let mut habits = Vec::new();
    for index in 0..HABITS {
        let habit = Habit::new(
            HabitName::new(format!("Привычка {}", index + 1)).unwrap(),
            match index % 3 {
                0 => HabitSchedule::Daily,
                1 => HabitSchedule::weekdays([
                    DayOfWeek::Monday,
                    DayOfWeek::Wednesday,
                    DayOfWeek::Friday,
                ])
                .unwrap(),
                _ => HabitSchedule::times_per_week(4).unwrap(),
            },
            TargetAmount::one(),
            created,
        )
        .unwrap();
        repos.habits.upsert(&habit).unwrap();
        habits.push(habit);
    }
    repos
        .atomically(|| {
            let mut day = start;
            while day <= today {
                for (index, habit) in habits.iter().enumerate() {
                    let done = !(day.num_days_from_ce() as usize + index).is_multiple_of(3);
                    if done {
                        let entry = HabitEntry::log(
                            habit,
                            day,
                            habit.target_for(day),
                            "",
                            Utc.with_ymd_and_hms(2026, 1, 1, 8, 0, 0)
                                .unwrap()
                                .checked_add_days(Days::new(index as u64))
                                .unwrap(),
                        )
                        .unwrap();
                        repos.habit_entries.upsert(&entry)?;
                    }
                }
                day = day.succ_opt().unwrap();
            }
            let mut week = start;
            while week <= today {
                let journal = JournalEntry::new(
                    week,
                    "Итог дня",
                    "Короткая запись о дне для проверки производительности.",
                    None,
                    &[],
                    Utc.with_ymd_and_hms(2026, 1, 1, 21, 0, 0).unwrap(),
                )
                .unwrap();
                repos.journal.upsert(&journal)?;
                week = week.checked_add_days(Days::new(7)).unwrap();
            }
            Ok(())
        })
        .unwrap();
    today
}

fn timed<T>(label: &str, limit: Duration, operation: impl FnOnce() -> T) -> (T, Duration) {
    let started = Instant::now();
    let value = operation();
    let elapsed = started.elapsed();
    println!("{label:<42} {:>9.2} ms", elapsed.as_secs_f64() * 1000.0);
    assert!(
        elapsed <= limit,
        "{label} took {elapsed:?} (limit {limit:?}) — performance regression?"
    );
    (value, elapsed)
}

#[test]
fn five_year_dataset_stays_fast() {
    let dir = tempfile::tempdir().unwrap();
    let db_path = dir.path().join("habits.sqlite");
    let db = SqliteDatabase::open(&db_path).unwrap();
    let (repos, _sqlite) = app_repos(&db);
    let (today, seed_time) = timed(
        "seed 12 habits x 5 years (debug build)",
        Duration::from_secs(60),
        || seed(&repos),
    );
    assert!(seed_time < Duration::from_secs(60));

    let clock: Arc<dyn habits_domain::ports::Clock> = Arc::new(FixedClock::new(
        Utc.with_ymd_and_hms(2026, 12, 31, 18, 0, 0).unwrap(),
        today,
    ));
    let habits = HabitService::new(
        Arc::clone(&repos.habits),
        Arc::clone(&repos.habit_entries),
        clock.clone(),
    );
    let insights = InsightsService::new(repos.reads(), clock);

    let (_, open_time) = timed(
        "open warm database + integrity check",
        Duration::from_secs(5),
        || SqliteDatabase::open(&db_path).unwrap(),
    );
    let _ = open_time;

    let (overview, _) = timed(
        "habit overview (12 habits, 5 years)",
        Duration::from_secs(10),
        || habits.overview(false, today, DayOfWeek::Monday).unwrap(),
    );
    assert_eq!(overview.len(), HABITS);
    assert!(overview.iter().all(|item| item.current_streak > 0));

    let (board, _) = timed("today board", Duration::from_secs(5), || {
        habits.today(today, DayOfWeek::Monday).unwrap()
    });
    assert_ne!(board.len(), 0);

    let range = DateRange::new(today - Days::new(89), today).unwrap();
    let (insight, _) = timed("insights 90-day overview", Duration::from_secs(15), || {
        insights.overview(range, DayOfWeek::Monday).unwrap()
    });
    assert_eq!(insight.range, range);

    let (overall, _) = timed(
        "overall productivity (all-history average)",
        Duration::from_secs(20),
        || insights.overall_productivity().unwrap(),
    );
    assert!(overall.average.is_some());
    assert_eq!(overall.days_with_data as usize, DAYS);

    let settings = SettingsService::new(Arc::clone(&repos.settings))
        .load()
        .unwrap_or_else(|_| AppSettings::default());
    let (json, _) = timed("export full JSON", Duration::from_secs(10), || {
        export_json(&repos.reads(), &settings, today).unwrap()
    });

    // Restore the export into a brand-new database and time the atomic import.
    let other_dir = tempfile::tempdir().unwrap();
    let other_db = SqliteDatabase::open(other_dir.path().join("import.sqlite")).unwrap();
    let (other_repos, _) = app_repos(&other_db);
    let (summary, import_time) = timed(
        "atomic import JSON (empty database)",
        Duration::from_secs(30),
        || import_json(&other_repos, &json, today).unwrap(),
    );
    assert_eq!(summary.habits, HABITS);
    assert!(
        summary.habit_entries > 14_000,
        "entries: {}",
        summary.habit_entries
    );
    assert!(import_time < Duration::from_secs(30));

    let backup_dir = dir.path().join("backups");
    let backups = SqliteBackupService::new(db.clone(), backup_dir.clone());
    let (backup, backup_time) = timed("create SQLite snapshot", Duration::from_secs(10), || {
        backups.create_backup(Some("bench")).unwrap()
    });
    println!("  snapshot size: {} bytes", backup.size_bytes);
    assert!(backup_time < Duration::from_secs(10));
    timed("restore SQLite snapshot", Duration::from_secs(15), || {
        backups.restore_backup(&backup.id).unwrap()
    });

    let encrypted = EncryptedBackupService::new(&db, backup_dir);
    let encrypted_path = dir.path().join("bench.hbk");
    timed(
        "encrypted export (Argon2id + XChaCha20)",
        Duration::from_secs(90),
        || {
            encrypted
                .export_encrypted(&encrypted_path, "bench passphrase")
                .unwrap()
        },
    );
    timed(
        "encrypted restore (debug Argon2)",
        Duration::from_secs(90),
        || {
            encrypted
                .restore_encrypted(&encrypted_path, "bench passphrase")
                .unwrap()
        },
    );

    // The source data is untouched after all restores.
    assert_eq!(repos.habits.list(true).unwrap().len(), HABITS);
}
