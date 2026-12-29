use std::str::FromStr;

use chrono::NaiveDate;
use habits_domain::habit_entry::HabitEntry;
use habits_domain::ids::{HabitEntryId, HabitId};
use habits_domain::ports::{HabitEntryRepository, RepoResult};
use habits_domain::range::DateRange;
use rusqlite::{OptionalExtension, Row, params};

use crate::codec;
use crate::db::SqliteDatabase;
use crate::error::{conversion_error, map_sqlite_error};

const COLUMNS: &str =
    "id, habit_id, entry_date, amount, target_snapshot, completed, note, logged_at, skipped";

#[derive(Clone)]
pub struct SqliteHabitEntryRepository {
    db: SqliteDatabase,
}

impl SqliteHabitEntryRepository {
    #[must_use]
    pub const fn new(db: SqliteDatabase) -> Self {
        Self { db }
    }
}

fn row_to_entry(row: &Row<'_>) -> rusqlite::Result<HabitEntry> {
    Ok(HabitEntry {
        id: HabitEntryId::from_str(&row.get::<_, String>(0)?).map_err(conversion_error)?,
        habit_id: HabitId::from_str(&row.get::<_, String>(1)?).map_err(conversion_error)?,
        date: codec::date_from_db(&row.get::<_, String>(2)?).map_err(conversion_error)?,
        amount: row.get(3)?,
        target_snapshot: row.get(4)?,
        completed: row.get::<_, i64>(5)? != 0,
        skipped: row.get::<_, i64>(8)? != 0,
        note: row.get(6)?,
        logged_at: codec::instant_from_db(&row.get::<_, String>(7)?).map_err(conversion_error)?,
    })
}

impl HabitEntryRepository for SqliteHabitEntryRepository {
    fn upsert(&self, entry: &HabitEntry) -> RepoResult<()> {
        self.db.with_connection(|conn| {
            conn.execute(
                "INSERT INTO habit_entries
                     (id, habit_id, entry_date, amount, target_snapshot, completed, note, logged_at, skipped)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT(habit_id, entry_date) DO UPDATE SET
                     amount = excluded.amount,
                     target_snapshot = excluded.target_snapshot,
                     completed = excluded.completed,
                     note = excluded.note,
                     logged_at = excluded.logged_at,
                     skipped = excluded.skipped",
                params![
                    entry.id.to_string(),
                    entry.habit_id.to_string(),
                    codec::date_to_db(entry.date),
                    entry.amount,
                    entry.target_snapshot,
                    i64::from(entry.completed),
                    entry.note,
                    codec::instant_to_db(entry.logged_at),
                    i64::from(entry.skipped),
                ],
            )
            .map_err(map_sqlite_error)?;
            Ok(())
        })
    }

    fn find(&self, habit_id: HabitId, date: NaiveDate) -> RepoResult<Option<HabitEntry>> {
        self.db.with_connection(|conn| {
            let mut statement = conn
                .prepare(&format!(
                    "SELECT {COLUMNS} FROM habit_entries WHERE habit_id = ?1 AND entry_date = ?2"
                ))
                .map_err(map_sqlite_error)?;
            statement
                .query_row(
                    params![habit_id.to_string(), codec::date_to_db(date)],
                    row_to_entry,
                )
                .optional()
                .map_err(map_sqlite_error)
        })
    }

    fn list_for_habit(&self, habit_id: HabitId) -> RepoResult<Vec<HabitEntry>> {
        self.db.with_connection(|conn| {
            let mut statement = conn
                .prepare(&format!(
                    "SELECT {COLUMNS} FROM habit_entries
                     WHERE habit_id = ?1 ORDER BY entry_date"
                ))
                .map_err(map_sqlite_error)?;
            let rows = statement
                .query_map(params![habit_id.to_string()], row_to_entry)
                .map_err(map_sqlite_error)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(map_sqlite_error)
        })
    }

    fn list_between(&self, range: DateRange) -> RepoResult<Vec<HabitEntry>> {
        self.db.with_connection(|conn| {
            let mut statement = conn
                .prepare(&format!(
                    "SELECT {COLUMNS} FROM habit_entries
                     WHERE entry_date BETWEEN ?1 AND ?2
                     ORDER BY entry_date, habit_id"
                ))
                .map_err(map_sqlite_error)?;
            let rows = statement
                .query_map(
                    params![
                        codec::date_to_db(range.start()),
                        codec::date_to_db(range.end())
                    ],
                    row_to_entry,
                )
                .map_err(map_sqlite_error)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(map_sqlite_error)
        })
    }

    fn delete(&self, habit_id: HabitId, date: NaiveDate) -> RepoResult<bool> {
        self.db.with_connection(|conn| {
            let changed = conn
                .execute(
                    "DELETE FROM habit_entries WHERE habit_id = ?1 AND entry_date = ?2",
                    params![habit_id.to_string(), codec::date_to_db(date)],
                )
                .map_err(map_sqlite_error)?;
            Ok(changed > 0)
        })
    }
}
