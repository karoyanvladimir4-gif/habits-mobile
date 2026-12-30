//! Forward-only, transactional schema migrations.
//!
//! The schema version lives in SQLite's `user_version` pragma. Each migration
//! runs in its own transaction and bumps the version atomically, so a crash
//! never leaves a half-applied step. Migrations are strictly additive: user
//! history is never dropped.

use habits_domain::RepositoryError;
use rusqlite::Connection;

use crate::error::map_sqlite_error;

#[derive(Debug, Clone, Copy)]
pub struct Migration {
    pub version: i64,
    pub name: &'static str,
    pub sql: &'static str,
}

pub const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        name: "initial schema",
        sql: include_str!("../migrations/0001_initial.sql"),
    },
    Migration {
        version: 2,
        name: "notifications and journal tags",
        sql: include_str!("../migrations/0002_notifications_and_tags.sql"),
    },
    Migration {
        version: 3,
        name: "pinned habits",
        sql: include_str!("../migrations/0003_habits_pinned.sql"),
    },
    Migration {
        version: 4,
        name: "plans, skipped days and diary extras",
        sql: include_str!("../migrations/0004_plans_skips_and_diary.sql"),
    },
    Migration {
        version: 5,
        name: "performance indexes",
        sql: include_str!("../migrations/0005_performance_indexes.sql"),
    },
    Migration {
        version: 6,
        name: "habit rules and history",
        sql: include_str!("../migrations/0006_habit_rules_and_history.sql"),
    },
    Migration {
        version: 7,
        name: "personalization: habit icons and sleep periods",
        sql: include_str!("../migrations/0007_personalization.sql"),
    },
    Migration {
        version: 8,
        name: "planning, wellbeing context and versioned schedules",
        sql: include_str!("../migrations/0008_wellbeing_and_planning.sql"),
    },
    Migration {
        version: 9,
        name: "explicit pause start dates",
        sql: include_str!("../migrations/0009_pause_ranges.sql"),
    },
];

pub const LATEST_SCHEMA_VERSION: i64 = 9;

pub fn migrate(conn: &mut Connection) -> Result<i64, RepositoryError> {
    migrate_to(conn, LATEST_SCHEMA_VERSION)
}

pub(crate) fn migrate_to(conn: &mut Connection, target: i64) -> Result<i64, RepositoryError> {
    let current: i64 = conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(map_sqlite_error)?;

    if current > LATEST_SCHEMA_VERSION {
        return Err(RepositoryError::Storage(format!(
            "database schema v{current} is newer than this application (v{LATEST_SCHEMA_VERSION}); update the app"
        )));
    }

    for migration in MIGRATIONS
        .iter()
        .filter(|migration| migration.version > current && migration.version <= target)
    {
        let tx = conn.transaction().map_err(map_sqlite_error)?;
        tx.execute_batch(migration.sql).map_err(map_sqlite_error)?;
        tx.pragma_update(None, "user_version", migration.version)
            .map_err(map_sqlite_error)?;
        tx.commit().map_err(map_sqlite_error)?;
        tracing::info!(
            version = migration.version,
            name = migration.name,
            "applied database migration"
        );
    }

    conn.query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(map_sqlite_error)
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use super::*;

    fn memory() -> Connection {
        Connection::open_in_memory().unwrap()
    }

    #[test]
    fn fresh_database_reaches_latest_version() {
        let mut conn = memory();
        assert_eq!(migrate(&mut conn).unwrap(), LATEST_SCHEMA_VERSION);
    }

    #[test]
    fn migrating_twice_is_a_no_op() {
        let mut conn = memory();
        migrate(&mut conn).unwrap();
        assert_eq!(migrate(&mut conn).unwrap(), LATEST_SCHEMA_VERSION);
    }

    #[test]
    fn v1_data_survives_upgrade_to_v2() {
        let mut conn = memory();
        migrate_to(&mut conn, 1).unwrap();
        conn.execute(
            "INSERT INTO journal_entries (id, entry_date, title, content, mood, created_at, updated_at)
             VALUES ('j1', '2026-02-01', 'День', 'Текст', 4, '2026-02-01T10:00:00Z', '2026-02-01T10:00:00Z')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO habits (id, name, schedule_json, target, created_at)
             VALUES ('h1', 'Бег', '{\"type\":\"daily\"}', 1.0, '2026-01-01T00:00:00Z')",
            [],
        )
        .unwrap();

        migrate_to(&mut conn, 2).unwrap();

        let (title, tags): (String, String) = conn
            .query_row(
                "SELECT title, tags FROM journal_entries WHERE id = 'j1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(title, "День");
        assert_eq!(tags, "[]");
        let habits: i64 = conn
            .query_row("SELECT count(*) FROM habits", [], |row| row.get(0))
            .unwrap();
        assert_eq!(habits, 1);
        conn.execute(
            "INSERT INTO notifications (id, due_at, kind, title, dedupe_key)
             VALUES ('n1', '2026-02-01T20:00:00Z', 'system', 'Test', 'test-1')",
            [],
        )
        .unwrap();
    }

    #[test]
    fn v2_habits_gain_pinned_default_on_upgrade_to_v3() {
        let mut conn = memory();
        migrate_to(&mut conn, 2).unwrap();
        conn.execute(
            "INSERT INTO habits (id, name, schedule_json, target, created_at)
             VALUES ('h1', 'Бег', '{\"type\":\"daily\"}', 1.0, '2026-01-01T00:00:00Z')",
            [],
        )
        .unwrap();

        migrate_to(&mut conn, 3).unwrap();

        let pinned: i64 = conn
            .query_row("SELECT pinned FROM habits WHERE id = 'h1'", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(pinned, 0);
        // CHECK constraint rejects anything but 0/1.
        assert!(
            conn.execute("UPDATE habits SET pinned = 2 WHERE id = 'h1'", [])
                .is_err()
        );
        migrate_to(&mut conn, 3).unwrap();
    }

    #[test]
    fn v3_rows_gain_plan_columns_and_defaults_on_upgrade_to_v4() {
        let mut conn = memory();
        migrate_to(&mut conn, 3).unwrap();
        conn.execute(
            "INSERT INTO habits (id, name, schedule_json, target, created_at)
             VALUES ('h1', 'Бег', '{\"type\":\"daily\"}', 1.0, '2026-01-01T00:00:00Z')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO habit_entries (id, habit_id, entry_date, amount, target_snapshot, completed, logged_at)
             VALUES ('e1', 'h1', '2026-01-02', 1.0, 1.0, 1, '2026-01-02T10:00:00Z')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO journal_entries (id, entry_date, content, created_at, updated_at)
             VALUES ('j1', '2026-01-02', 'Текст', '2026-01-02T10:00:00Z', '2026-01-02T10:00:00Z')",
            [],
        )
        .unwrap();

        migrate_to(&mut conn, 4).unwrap();

        let (paused, goal, challenge): (Option<String>, Option<f64>, Option<i64>) = conn
            .query_row(
                "SELECT paused_until, goal_total, challenge_days FROM habits WHERE id = 'h1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!((paused, goal, challenge), (None, None, None));
        let skipped: i64 = conn
            .query_row(
                "SELECT skipped FROM habit_entries WHERE id = 'e1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(skipped, 0);
        let (energy, pinned): (Option<i64>, i64) = conn
            .query_row(
                "SELECT energy, pinned FROM journal_entries WHERE id = 'j1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!((energy, pinned), (None, 0));
        assert!(
            conn.execute("UPDATE journal_entries SET energy = 9 WHERE id = 'j1'", [])
                .is_err()
        );
    }

    #[test]
    fn v4_to_v5_adds_performance_indexes_without_touching_data() {
        let mut conn = memory();
        migrate_to(&mut conn, 4).unwrap();
        conn.execute(
            "INSERT INTO habits (id, name, schedule_json, target, created_at)
             VALUES ('h1', 'Вода', '{\"type\":\"daily\"}', 1.0, '2026-01-01T00:00:00Z')",
            [],
        )
        .unwrap();
        migrate_to(&mut conn, 5).unwrap();
        let name: String = conn
            .query_row("SELECT name FROM habits WHERE id = 'h1'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(name, "Вода");
        let indexes: Vec<String> = conn
            .prepare("SELECT name FROM sqlite_master WHERE type = 'index' AND name LIKE 'idx_%'")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        for expected in [
            "idx_habit_entries_date_completed",
            "idx_habit_entries_habit_completed",
            "idx_sleep_records_date_kind",
            "idx_journal_entries_pinned_date",
        ] {
            assert!(
                indexes.iter().any(|name| name == expected),
                "missing {expected}"
            );
        }
    }

    #[test]
    #[allow(clippy::type_complexity)]
    fn v5_data_survives_upgrade_to_v6_with_safe_defaults() {
        let mut conn = memory();
        migrate_to(&mut conn, 5).unwrap();
        conn.execute(
            "INSERT INTO habits (id, name, schedule_json, target, created_at, pinned)
             VALUES ('h1', 'Вода', '{\"type\":\"daily\"}', 8.0, '2026-01-01T00:00:00Z', 1)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO habit_entries (id, habit_id, entry_date, amount, target_snapshot, completed, logged_at)
             VALUES ('e1', 'h1', '2026-01-02', 8.0, 8.0, 1, '2026-01-02T10:00:00Z')",
            [],
        )
        .unwrap();

        migrate_to(&mut conn, 6).unwrap();

        let (name, target, pinned, min, stretch, deadline, order, negative, routine, subtasks, next, weekday): (
            String, f64, i64, Option<f64>, Option<f64>, Option<String>, i64, i64, String, String, Option<String>, String,
        ) = conn
            .query_row(
                "SELECT name, target, pinned, min_amount, stretch_amount, goal_deadline, sort_order,
                        negative, routine, subtasks_json, next_habit_id, weekday_targets_json
                 FROM habits WHERE id = 'h1'",
                [],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                        row.get(6)?,
                        row.get(7)?,
                        row.get(8)?,
                        row.get(9)?,
                        row.get(10)?,
                        row.get(11)?,
                    ))
                },
            )
            .unwrap();
        assert_eq!(name, "Вода");
        assert!((target - 8.0).abs() < 1e-9);
        assert_eq!(pinned, 1);
        assert_eq!(min, None);
        assert_eq!(stretch, None);
        assert_eq!(deadline, None);
        assert_eq!(order, 0);
        assert_eq!(negative, 0);
        assert_eq!(routine, "");
        assert_eq!(subtasks, "[]");
        assert_eq!(next, None);
        assert_eq!(weekday, "{}");
        let amount: f64 = conn
            .query_row(
                "SELECT amount FROM habit_entries WHERE id = 'e1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!((amount - 8.0).abs() < 1e-9);
        // History table exists, cascades on habit deletion and stores values.
        conn.execute(
            "INSERT INTO habit_history (habit_id, changed_at, field, old_value, new_value)
             VALUES ('h1', '2026-01-03T10:00:00Z', 'target', '8', '10')",
            [],
        )
        .unwrap();
        // An entry blocks deleting the habit (history protection) ...
        assert!(
            conn.execute("DELETE FROM habits WHERE id = 'h1'", [])
                .is_err()
        );
        let history: i64 = conn
            .query_row("SELECT count(*) FROM habit_history", [], |r| r.get(0))
            .unwrap();
        assert_eq!(history, 1);
        // ... but once the habit is really gone, its change log cascades.
        conn.execute("DELETE FROM habit_entries WHERE id = 'e1'", [])
            .unwrap();
        conn.execute("DELETE FROM habits WHERE id = 'h1'", [])
            .unwrap();
        let history: i64 = conn
            .query_row("SELECT count(*) FROM habit_history", [], |r| r.get(0))
            .unwrap();
        assert_eq!(history, 0);
    }

    #[test]
    fn v7_data_survives_upgrade_to_v8_with_safe_defaults() {
        let mut conn = memory();
        migrate_to(&mut conn, 7).unwrap();
        conn.execute(
            "INSERT INTO habits (id, name, schedule_json, target, created_at, reminder_time, icon)
             VALUES ('h1', 'Вода', '{\"type\":\"daily\"}', 8.0, '2026-01-01T10:00:00Z', '09:00:00', 3)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO habit_entries (id, habit_id, entry_date, amount, target_snapshot, completed, logged_at)
             VALUES ('e1', 'h1', '2026-01-02', 8.0, 8.0, 1, '2026-01-02T10:00:00Z')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sleep_records (id, sleep_date, kind, bedtime, wake_time, quality)
             VALUES ('s1', '2026-01-02', 'night', '2026-01-01T23:00:00+03:00', '2026-01-02T07:00:00+03:00', 4)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO time_entries (id, entry_date, category, activity, minutes, created_at)
             VALUES ('t1', '2026-01-02', 'useful', 'Чтение', 30, '2026-01-02T10:00:00Z')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO journal_entries (id, entry_date, content, created_at, updated_at)
             VALUES ('j1', '2026-01-02', 'Текст', '2026-01-02T10:00:00Z', '2026-01-02T10:00:00Z')",
            [],
        )
        .unwrap();

        migrate_to(&mut conn, 8).unwrap();

        let (updated_at, direction, reminders, motivation): (Option<String>, String, String, String) =
            conn.query_row(
                "SELECT updated_at, direction, reminders_json, motivation FROM habits WHERE id = 'h1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .unwrap();
        assert_eq!(updated_at.as_deref(), Some("2026-01-01T10:00:00Z"));
        assert_eq!(direction, "at_least");
        assert_eq!(reminders, "[]");
        assert_eq!(motivation, "");
        let (entry_updated, difficulty, events): (Option<String>, Option<i64>, String) = conn
            .query_row(
                "SELECT updated_at, difficulty, events_json FROM habit_entries WHERE id = 'e1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(entry_updated.as_deref(), Some("2026-01-02T10:00:00Z"));
        assert_eq!(difficulty, None);
        assert_eq!(events, "[]");
        let (latency, factors): (i64, String) = conn
            .query_row(
                "SELECT latency_minutes, factors_json FROM sleep_records WHERE id = 's1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!((latency, factors.as_str()), (0, "[]"));
        let (project, interruption): (String, String) = conn
            .query_row(
                "SELECT project, interruption_reason FROM time_entries WHERE id = 't1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!((project.as_str(), interruption.as_str()), ("", ""));
        let (mood_tags, entry_time): (String, Option<String>) = conn
            .query_row(
                "SELECT mood_tags_json, entry_time FROM journal_entries WHERE id = 'j1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!((mood_tags.as_str(), entry_time), ("[]", None));
        // Existing habits get their first schedule version backfilled.
        let versions: i64 = conn
            .query_row(
                "SELECT count(*) FROM habit_schedules WHERE habit_id = 'h1'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(versions, 1);
        // CHECK constraints protect the new columns.
        assert!(
            conn.execute(
                "UPDATE habits SET direction = 'sideways' WHERE id = 'h1'",
                []
            )
            .is_err()
        );
        assert!(
            conn.execute(
                "UPDATE sleep_records SET latency_minutes = 999 WHERE id = 's1'",
                []
            )
            .is_err()
        );
    }

    #[test]
    fn v9_backfills_pause_start_for_legacy_paused_habits() {
        let mut conn = memory();
        migrate_to(&mut conn, 8).unwrap();
        conn.execute(
            "INSERT INTO habits (id, name, schedule_json, target, created_at, paused_until, updated_at)
             VALUES ('h1', 'Test', '{\"type\":\"daily\"}', 1.0, '2026-01-01T00:00:00Z',
                     '2026-02-10', '2026-02-05T00:00:00Z')",
            [],
        )
        .unwrap();
        migrate_to(&mut conn, 9).unwrap();
        let paused_from: Option<String> = conn
            .query_row(
                "SELECT paused_from FROM habits WHERE id = 'h1'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(paused_from.as_deref(), Some("2026-02-05"));
    }

    #[test]
    fn newer_schema_is_rejected() {
        let mut conn = memory();
        conn.pragma_update(None, "user_version", 99).unwrap();
        let error = migrate(&mut conn).unwrap_err();
        assert!(error.to_string().contains("newer"));
    }
}
