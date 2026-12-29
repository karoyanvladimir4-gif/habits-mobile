//! Integration tests: real SQLite file, real repositories, domain objects.

use std::str::FromStr;

use chrono::{DateTime, FixedOffset, NaiveDate, NaiveTime, TimeZone, Utc};
use habits_domain::days::DayOfWeek;
use habits_domain::habit::{Habit, HabitSchedule};
use habits_domain::habit_entry::HabitEntry;
use habits_domain::journal::JournalEntry;
use habits_domain::notification::{Notification, NotificationKind};
use habits_domain::ports::{
    HabitEntryRepository, HabitRepository, JournalRepository, NotificationRepository,
    SettingsRepository, SleepRepository, TimeEntryRepository,
};
use habits_domain::range::DateRange;
use habits_domain::settings::AppSettings;
use habits_domain::sleep::{SleepKind, SleepRecord};
use habits_domain::time_entry::{TimeCategory, TimeEntry};
use habits_domain::values::{HabitName, Minutes, Rating, TargetAmount};
use habits_infrastructure::{SqliteDatabase, SqliteRepositories};
use tempfile::TempDir;

struct Fixture {
    _dir: TempDir,
    db: SqliteDatabase,
    repos: SqliteRepositories,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let db = SqliteDatabase::open(dir.path().join("habits.sqlite")).unwrap();
    let repos = SqliteRepositories::new(db.clone());
    Fixture {
        _dir: dir,
        db,
        repos,
    }
}

fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 2, 1, 20, 0, 0).unwrap()
}

fn habit(name: &str) -> Habit {
    Habit::new(
        HabitName::new(name).unwrap(),
        HabitSchedule::weekdays([DayOfWeek::Monday, DayOfWeek::Thursday]).unwrap(),
        TargetAmount::new(2.0).unwrap(),
        Utc.with_ymd_and_hms(2026, 1, 1, 12, 0, 0).unwrap(),
    )
    .unwrap()
    .with_details(
        "Описание",
        "Здоровье",
        "км",
        "#123456",
        Some(NaiveTime::from_hms_opt(20, 0, 0).unwrap()),
    )
    .unwrap()
}

fn entry(habit: &Habit, day: NaiveDate, amount: f64) -> HabitEntry {
    HabitEntry::log(habit, day, amount, "заметка", now()).unwrap()
}

fn sleep(day: NaiveDate, kind: SleepKind, quality: u8) -> SleepRecord {
    let offset = FixedOffset::east_opt(3 * 3600).unwrap();
    let bedtime = offset
        .with_ymd_and_hms(day.year(), day.month(), day.day(), 0, 0, 0)
        .unwrap()
        - chrono::TimeDelta::hours(8);
    let wake = offset
        .with_ymd_and_hms(day.year(), day.month(), day.day(), 7, 0, 0)
        .unwrap();
    SleepRecord::new(day, kind, bedtime, wake, Rating::new(quality).unwrap(), "").unwrap()
}

use chrono::Datelike as _;

#[test]
fn habit_round_trip_archive_and_list() {
    let fixture = fixture();
    let mut habit = habit("Бег");
    fixture.repos.habits.upsert(&habit).unwrap();

    let loaded = fixture.repos.habits.find(habit.id).unwrap().unwrap();
    assert_eq!(loaded, habit);
    assert_eq!(loaded.schedule, habit.schedule);
    assert_eq!(loaded.reminder, habit.reminder);

    habit.description = "Новое описание".to_owned();
    fixture.repos.habits.upsert(&habit).unwrap();
    assert_eq!(
        fixture
            .repos
            .habits
            .find(habit.id)
            .unwrap()
            .unwrap()
            .description,
        "Новое описание"
    );

    fixture.repos.habits.archive(habit.id, now()).unwrap();
    assert_eq!(fixture.repos.habits.list(false).unwrap(), Vec::new());
    assert_eq!(fixture.repos.habits.list(true).unwrap().len(), 1);
    fixture.repos.habits.unarchive(habit.id).unwrap();
    assert_eq!(fixture.repos.habits.list(false).unwrap().len(), 1);
}

#[test]
fn habit_entries_are_unique_per_day_and_range_is_inclusive() {
    let fixture = fixture();
    let habit = habit("Чтение");
    fixture.repos.habits.upsert(&habit).unwrap();

    let first = entry(&habit, date(2026, 2, 1), 1.0);
    fixture.repos.habit_entries.upsert(&first).unwrap();
    let mut second = entry(&habit, date(2026, 2, 1), 2.0);
    second.note = "обновлено".to_owned();
    fixture.repos.habit_entries.upsert(&second).unwrap();

    let stored = fixture
        .repos
        .habit_entries
        .find(habit.id, date(2026, 2, 1))
        .unwrap()
        .unwrap();
    assert_eq!(stored.note, "обновлено");
    assert!((stored.amount - 2.0).abs() < f64::EPSILON);
    assert_eq!(
        fixture
            .repos
            .habit_entries
            .list_for_habit(habit.id)
            .unwrap()
            .len(),
        1
    );

    fixture
        .repos
        .habit_entries
        .upsert(&entry(&habit, date(2026, 2, 3), 2.0))
        .unwrap();
    fixture
        .repos
        .habit_entries
        .upsert(&entry(&habit, date(2026, 3, 1), 2.0))
        .unwrap();

    let range = DateRange::new(date(2026, 2, 1), date(2026, 2, 28)).unwrap();
    assert_eq!(
        fixture
            .repos
            .habit_entries
            .list_between(range)
            .unwrap()
            .len(),
        2
    );
    assert!(
        fixture
            .repos
            .habit_entries
            .delete(habit.id, date(2026, 2, 3))
            .unwrap()
    );
    assert!(
        !fixture
            .repos
            .habit_entries
            .delete(habit.id, date(2026, 2, 3))
            .unwrap()
    );
}

#[test]
fn history_cannot_be_deleted_through_the_habit() {
    let fixture = fixture();
    let habit = habit("Защита истории");
    fixture.repos.habits.upsert(&habit).unwrap();
    fixture
        .repos
        .habit_entries
        .upsert(&entry(&habit, date(2026, 2, 2), 2.0))
        .unwrap();

    let conn = rusqlite::Connection::open(fixture.db.path().unwrap()).unwrap();
    conn.execute_batch("PRAGMA foreign_keys = ON;").unwrap();
    let error = conn
        .execute(
            "DELETE FROM habits WHERE id = ?1",
            rusqlite::params![habit.id.to_string()],
        )
        .unwrap_err();
    assert!(error.to_string().contains("FOREIGN KEY"));
}

#[test]
fn pinned_habits_sort_first_and_empty_habit_can_be_deleted() {
    let fixture = fixture();
    let mut first = habit("Первая");
    first.pinned = true;
    let second = habit("Вторая");
    fixture.repos.habits.upsert(&first).unwrap();
    fixture.repos.habits.upsert(&second).unwrap();

    let listed = fixture.repos.habits.list(false).unwrap();
    assert_eq!(listed[0].id, first.id);
    assert!(listed[0].pinned);
    assert_eq!(listed[1].id, second.id);

    // A habit with history cannot be deleted; an empty one can.
    fixture
        .repos
        .habit_entries
        .upsert(&entry(&first, date(2026, 2, 2), 1.0))
        .unwrap();
    assert!(fixture.repos.habits.delete(first.id).is_err());
    fixture.repos.habits.delete(second.id).unwrap();
    assert!(fixture.repos.habits.find(second.id).unwrap().is_none());
}

#[test]
fn uncommitted_transactions_are_rolled_back() {
    let fixture = fixture();
    let conn = rusqlite::Connection::open(fixture.db.path().unwrap()).unwrap();
    conn.execute_batch(
        "BEGIN;
         INSERT INTO settings (key, value) VALUES ('temp', 'value');
         ROLLBACK;",
    )
    .unwrap();
    let count: i64 = conn
        .query_row(
            "SELECT count(*) FROM settings WHERE key = 'temp'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 0);
    assert!(fixture.db.integrity_check().unwrap().ok);
}

#[test]
fn sleep_is_unique_per_date_and_kind() {
    let fixture = fixture();
    let day = date(2026, 2, 2);
    let mut night = sleep(day, SleepKind::Night, 3);
    fixture.repos.sleep.upsert(&night).unwrap();
    night.quality = Rating::new(5).unwrap();
    fixture.repos.sleep.upsert(&night).unwrap();
    fixture
        .repos
        .sleep
        .upsert(&sleep(day, SleepKind::Nap, 4))
        .unwrap();

    assert_eq!(
        fixture
            .repos
            .sleep
            .find(day, SleepKind::Night)
            .unwrap()
            .unwrap()
            .quality
            .value(),
        5
    );
    let range = DateRange::single(day);
    assert_eq!(fixture.repos.sleep.list_between(range).unwrap().len(), 2);
}

#[test]
fn time_entries_filter_by_range_and_delete() {
    let fixture = fixture();
    let entry = TimeEntry::new(
        date(2026, 2, 1),
        TimeCategory::Useful,
        "Чтение",
        Minutes::new(45).unwrap(),
        "",
        now(),
    )
    .unwrap();
    fixture.repos.time_entries.upsert(&entry).unwrap();
    let range = DateRange::new(date(2026, 2, 1), date(2026, 2, 2)).unwrap();
    assert_eq!(
        fixture
            .repos
            .time_entries
            .list_between(range)
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        fixture.repos.time_entries.find(entry.id).unwrap().unwrap(),
        entry
    );
    assert!(fixture.repos.time_entries.delete(entry.id).unwrap());
    assert!(fixture.repos.time_entries.find(entry.id).unwrap().is_none());
}

#[test]
fn journal_keeps_one_page_per_day() {
    let fixture = fixture();
    let day = date(2026, 2, 1);
    let first = JournalEntry::new(
        day,
        "",
        "Первый",
        Some(Rating::new(3).unwrap()),
        &["тег".to_owned()],
        now(),
    )
    .unwrap();
    fixture.repos.journal.upsert(&first).unwrap();

    let second = JournalEntry::new(
        day,
        "Вечер",
        "Второй",
        None,
        &["тег".to_owned(), "второй".to_owned()],
        now(),
    )
    .unwrap();
    fixture.repos.journal.upsert(&second).unwrap();

    let stored = fixture.repos.journal.find_by_date(day).unwrap().unwrap();
    assert_eq!(stored.content, "Второй");
    assert_eq!(stored.title, "Вечер");
    assert_eq!(
        stored.id, first.id,
        "upsert must keep the original identity"
    );
    assert_eq!(stored.tags, vec!["тег", "второй"]);
    let range = DateRange::single(day);
    assert_eq!(fixture.repos.journal.list_between(range).unwrap().len(), 1);
    assert!(fixture.repos.journal.delete(day).unwrap());
}

#[test]
fn settings_default_then_round_trip() {
    let fixture = fixture();
    assert_eq!(
        fixture.repos.settings.load().unwrap(),
        AppSettings::default()
    );
    let settings = AppSettings {
        week_starts_on: DayOfWeek::Sunday,
        notifications_enabled: false,
        daily_reminder_time: None,
        backup_directory: Some(r"C:\Backups".to_owned()),
        ..AppSettings::default()
    };
    fixture.repos.settings.save(&settings).unwrap();
    assert_eq!(fixture.repos.settings.load().unwrap(), settings);
}

#[test]
fn corrupt_settings_fall_back_to_defaults_and_keep_the_raw_copy() {
    let fixture = fixture();
    let conn = rusqlite::Connection::open(fixture.db.path().unwrap()).unwrap();
    conn.execute(
        "INSERT INTO settings (key, value) VALUES ('app_settings', 'not json')",
        [],
    )
    .unwrap();
    // Unreadable JSON never blocks startup: defaults are returned and the raw
    // blob is preserved for later inspection.
    assert_eq!(
        fixture.repos.settings.load().unwrap(),
        AppSettings::default()
    );
    let raw: String = conn
        .query_row(
            "SELECT value FROM settings WHERE key = 'app_settings_corrupt'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(raw, "not json");
}

#[test]
fn broken_settings_fields_are_repaired_individually_and_saved_back() {
    let fixture = fixture();
    let conn = rusqlite::Connection::open(fixture.db.path().unwrap()).unwrap();
    conn.execute(
        "INSERT INTO settings (key, value) VALUES ('app_settings', ?1)",
        rusqlite::params![
            r#"{"settings_version": 2, "theme": "dark", "palette": "ocean", "font_scale": "broken", "radius_px": 999}"#
        ],
    )
    .unwrap();
    let loaded = fixture.repos.settings.load().unwrap();
    assert_eq!(loaded.theme, "dark");
    assert_eq!(loaded.palette, "ocean");
    assert_eq!(loaded.font_scale, 100);
    assert_eq!(loaded.radius_px, 24);
    // The repaired snapshot is persisted, so the next load takes the fast path.
    let stored: String = conn
        .query_row(
            "SELECT value FROM settings WHERE key = 'app_settings'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(stored.contains("\"palette\":\"ocean\""));
    assert!(stored.contains("\"radius_px\":24"));
    assert_eq!(fixture.repos.settings.load().unwrap(), loaded);
}

#[test]
fn habit_icons_and_multiple_sleep_periods_persist() {
    let fixture = fixture();
    let mut habit = Habit::new(
        HabitName::new("Чтение").unwrap(),
        HabitSchedule::Daily,
        TargetAmount::one(),
        now(),
    )
    .unwrap();
    habit.icon = 7;
    fixture.repos.habits.upsert(&habit).unwrap();
    assert_eq!(
        fixture.repos.habits.find(habit.id).unwrap().unwrap().icon,
        7
    );

    let date = NaiveDate::from_ymd_opt(2026, 2, 2).unwrap();
    let offset = FixedOffset::east_opt(3 * 3600).unwrap();
    let first = SleepRecord::new(
        date,
        SleepKind::Nap,
        offset.with_ymd_and_hms(2026, 2, 2, 13, 0, 0).unwrap(),
        offset.with_ymd_and_hms(2026, 2, 2, 13, 30, 0).unwrap(),
        Rating::new(4).unwrap(),
        "",
    )
    .unwrap();
    let second = SleepRecord::new(
        date,
        SleepKind::Nap,
        offset.with_ymd_and_hms(2026, 2, 2, 17, 0, 0).unwrap(),
        offset.with_ymd_and_hms(2026, 2, 2, 17, 20, 0).unwrap(),
        Rating::new(3).unwrap(),
        "",
    )
    .unwrap()
    .with_slot(1);
    fixture.repos.sleep.upsert(&first).unwrap();
    fixture.repos.sleep.upsert(&second).unwrap();
    let periods = fixture.repos.sleep.list_for_date(date).unwrap();
    assert_eq!(periods.len(), 2);
    assert_eq!(periods[0].slot, 0);
    assert_eq!(periods[1].slot, 1);
    // The primary lookup still returns the first period.
    assert_eq!(
        fixture
            .repos
            .sleep
            .find(date, SleepKind::Nap)
            .unwrap()
            .unwrap()
            .slot,
        0
    );
}

#[test]
fn notifications_are_deduplicated_and_pruned() {
    let fixture = fixture();
    let due = now() - chrono::TimeDelta::hours(1);
    let first = Notification::new(
        due,
        NotificationKind::HabitReminder,
        "Напоминание",
        "Пора читать",
        "habit:1:2026-02-01",
    )
    .unwrap();
    assert!(fixture.repos.notifications.enqueue(&first).unwrap());

    let duplicate = Notification::new(
        due,
        NotificationKind::HabitReminder,
        "Другое",
        "",
        "habit:1:2026-02-01",
    )
    .unwrap();
    assert!(!fixture.repos.notifications.enqueue(&duplicate).unwrap());

    let future = Notification::new(
        now() + chrono::TimeDelta::hours(2),
        NotificationKind::DailySummary,
        "Итоги",
        "",
        "summary:2026-02-01",
    )
    .unwrap();
    fixture.repos.notifications.enqueue(&future).unwrap();

    let pending = fixture.repos.notifications.pending(now(), 10).unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].id, first.id);

    fixture
        .repos
        .notifications
        .mark_shown(first.id, now())
        .unwrap();
    assert_eq!(
        fixture.repos.notifications.pending(now(), 10).unwrap(),
        Vec::new()
    );

    let pruned = fixture
        .repos
        .notifications
        .prune_shown_before(now() + chrono::TimeDelta::hours(1))
        .unwrap();
    assert_eq!(pruned, 1);
}

#[test]
fn invalid_rows_are_rejected_by_the_schema() {
    let fixture = fixture();
    let conn = rusqlite::Connection::open(fixture.db.path().unwrap()).unwrap();
    let error = conn
        .execute(
            "INSERT INTO time_entries (id, entry_date, category, activity, minutes, note, created_at)
             VALUES ('t1', '2026-02-01', 'useful', 'x', 0, '', '2026-02-01T00:00:00Z')",
            [],
        )
        .unwrap_err();
    assert!(error.to_string().contains("CHECK"));
}

#[test]
fn extended_habit_fields_and_change_history_round_trip() {
    use habits_domain::habit::{HabitChange, HabitSubtask};
    let fixture = fixture();
    let mut item = habit("Вода");
    item.apply_extended(
        Some(1.0),
        Some(5.0),
        Some(date(2027, 1, 1)),
        false,
        "morning",
        vec![HabitSubtask {
            name: "Отжимания".into(),
            sets: 3,
            reps: 12,
        }],
        [(DayOfWeek::Saturday, 1.0), (DayOfWeek::Sunday, 1.0)]
            .into_iter()
            .collect(),
    )
    .unwrap();
    item.sort_order = 7;
    item.next_habit_id = Some(habits_domain::ids::HabitId::new());
    fixture.repos.habits.upsert(&item).unwrap();
    let loaded = fixture.repos.habits.find(item.id).unwrap().unwrap();
    assert_eq!(loaded, item);
    assert_eq!(loaded.min_amount, Some(1.0));
    assert_eq!(loaded.stretch_amount, Some(5.0));
    assert_eq!(loaded.goal_deadline, Some(date(2027, 1, 1)));
    assert_eq!(loaded.routine, "morning");
    assert_eq!(loaded.subtasks[0].summary(), "Отжимания 3×12");
    assert_eq!(loaded.weekday_targets.get(&DayOfWeek::Sunday), Some(&1.0));
    assert_eq!(loaded.sort_order, 7);

    // Month-days schedule survives JSON storage too.
    let mut monthly = habit("Отчёт");
    monthly
        .set_schedule(HabitSchedule::month_days([1, 15, 31]).unwrap())
        .unwrap();
    fixture.repos.habits.upsert(&monthly).unwrap();
    assert_eq!(
        fixture
            .repos
            .habits
            .find(monthly.id)
            .unwrap()
            .unwrap()
            .schedule,
        HabitSchedule::month_days([1, 15, 31]).unwrap()
    );

    // History is stored newest first, limited and scoped to one habit.
    let earlier = Utc.with_ymd_and_hms(2026, 1, 2, 10, 0, 0).unwrap();
    let later = Utc.with_ymd_and_hms(2026, 1, 3, 10, 0, 0).unwrap();
    fixture
        .repos
        .habits
        .append_history(&HabitChange::new(item.id, earlier, "Цель", "1", "2"))
        .unwrap();
    fixture
        .repos
        .habits
        .append_history(&HabitChange::new(
            item.id,
            later,
            "Расписание",
            "ежедневно",
            "каждые 2 дн.",
        ))
        .unwrap();
    fixture
        .repos
        .habits
        .append_history(&HabitChange::new(monthly.id, later, "Цель", "1", "3"))
        .unwrap();
    let history = fixture.repos.habits.history_for_habit(item.id, 10).unwrap();
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].field, "Расписание");
    assert_eq!(history[1].field, "Цель");
    assert_eq!(
        fixture
            .repos
            .habits
            .history_for_habit(item.id, 1)
            .unwrap()
            .len(),
        1
    );

    // Manual order is honoured by list(): pinned first, then sort_order.
    let mut second = habit("Сон");
    second.sort_order = 3;
    fixture.repos.habits.upsert(&second).unwrap();
    let names: Vec<String> = fixture
        .repos
        .habits
        .list(false)
        .unwrap()
        .into_iter()
        .map(|habit| habit.name.to_string())
        .collect();
    // "Отчёт" keeps the legacy default sort_order = 0 and therefore leads;
    // "Сон" (3) comes before "Вода" (7).
    assert_eq!(names, vec!["Отчёт", "Сон", "Вода"]);
}

#[test]
fn failed_json_import_rolls_back_every_table() {
    use habits_application::data_export::import_json;
    use habits_application::repositories::AppRepositories;
    use habits_infrastructure::SqliteUnitOfWork;
    use std::sync::Arc;

    let fixture = fixture();
    let repos = AppRepositories::new(
        Arc::new(fixture.repos.habits.clone()),
        Arc::new(fixture.repos.habit_entries.clone()),
        Arc::new(fixture.repos.sleep.clone()),
        Arc::new(fixture.repos.time_entries.clone()),
        Arc::new(fixture.repos.journal.clone()),
        Arc::new(fixture.repos.settings.clone()),
        Arc::new(fixture.repos.notifications.clone()),
    )
    .with_unit_of_work(Arc::new(SqliteUnitOfWork::new(fixture.db.clone())));

    let imported_habit = habit("Импорт");
    let journal =
        JournalEntry::new(date(2026, 2, 1), "День", "Текст записи", None, &[], now()).unwrap();
    let document = serde_json::json!({
        "format": "habits-export",
        "version": 1,
        "habits": [imported_habit],
        "journal_entries": [journal],
    })
    .to_string();

    // Make the last write of the import fail after habits were already written.
    let conn = rusqlite::Connection::open(fixture.db.path().unwrap()).unwrap();
    conn.execute_batch(
        "CREATE TRIGGER block_journal BEFORE INSERT ON journal_entries
         BEGIN SELECT RAISE(ABORT, 'blocked by test'); END;",
    )
    .unwrap();

    let error = import_json(&repos, &document, date(2026, 2, 10)).unwrap_err();
    assert!(error.user_message().contains("ошибка") || !error.user_message().is_empty());
    assert!(
        fixture.repos.habits.list(true).unwrap().is_empty(),
        "habit written before the failure must be rolled back"
    );
    assert_eq!(
        fixture
            .repos
            .journal
            .list_between(DateRange::new(date(2026, 1, 1), date(2026, 12, 31)).unwrap())
            .unwrap()
            .len(),
        0
    );

    // Without the failing trigger the very same document imports completely.
    conn.execute_batch("DROP TRIGGER block_journal;").unwrap();
    let summary = import_json(&repos, &document, date(2026, 2, 10)).unwrap();
    assert_eq!(summary.habits, 1);
    assert_eq!(summary.journal_entries, 1);
    assert_eq!(fixture.repos.habits.list(true).unwrap().len(), 1);
}

#[test]
fn export_includes_journal_records_before_year_2000() {
    use habits_application::data_export::export_json;
    use habits_application::repositories::ReadRepositories;
    use std::sync::Arc;

    let fixture = fixture();
    let old = JournalEntry::new(
        date(1999, 12, 31),
        "Старый год",
        "Архивная запись 1999",
        None,
        &[],
        now(),
    )
    .unwrap();
    fixture.repos.journal.upsert(&old).unwrap();
    fixture
        .repos
        .journal
        .upsert(
            &JournalEntry::new(
                date(2026, 2, 1),
                "Сегодня",
                "Свежая запись",
                None,
                &[],
                now(),
            )
            .unwrap(),
        )
        .unwrap();
    let reads = ReadRepositories::new(
        Arc::new(fixture.repos.habits.clone()),
        Arc::new(fixture.repos.habit_entries.clone()),
        Arc::new(fixture.repos.sleep.clone()),
        Arc::new(fixture.repos.time_entries.clone()),
        Arc::new(fixture.repos.journal.clone()),
    );
    let json = export_json(&reads, &AppSettings::default(), date(2026, 2, 10)).unwrap();
    assert!(
        json.contains("Архивная запись 1999"),
        "pre-2000 journal record must survive export_json with real SQLite"
    );
    assert!(json.contains("Свежая запись"));
}

#[test]
fn ids_round_trip_through_the_repository() {
    let fixture = fixture();
    let habit = habit("Id");
    fixture.repos.habits.upsert(&habit).unwrap();
    let parsed = habits_domain::ids::HabitId::from_str(&habit.id.to_string()).unwrap();
    assert_eq!(
        fixture.repos.habits.find(parsed).unwrap().unwrap().id,
        habit.id
    );
}
