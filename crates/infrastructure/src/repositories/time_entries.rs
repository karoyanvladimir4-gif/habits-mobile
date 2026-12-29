use std::str::FromStr;

use habits_domain::ids::TimeEntryId;
use habits_domain::ports::{RepoResult, TimeEntryRepository};
use habits_domain::range::DateRange;
use habits_domain::time_entry::{TimeCategory, TimeEntry};
use habits_domain::values::Minutes;
use rusqlite::{OptionalExtension, Row, params};

use crate::codec;
use crate::db::SqliteDatabase;
use crate::error::{conversion_error, invalid_data, map_sqlite_error};

const COLUMNS: &str = "id, entry_date, category, activity, minutes, note, created_at";

#[derive(Clone)]
pub struct SqliteTimeEntryRepository {
    db: SqliteDatabase,
}

impl SqliteTimeEntryRepository {
    #[must_use]
    pub const fn new(db: SqliteDatabase) -> Self {
        Self { db }
    }
}

fn row_to_time_entry(row: &Row<'_>) -> rusqlite::Result<TimeEntry> {
    let category: String = row.get(2)?;
    let category = TimeCategory::parse(&category)
        .ok_or_else(|| invalid_data(format!("unknown time category {category}")))?;
    let minutes: i64 = row.get(4)?;
    let minutes = u32::try_from(minutes)
        .map_err(|_| invalid_data(format!("tracked minutes out of range: {minutes}")))?;
    Ok(TimeEntry {
        id: TimeEntryId::from_str(&row.get::<_, String>(0)?).map_err(conversion_error)?,
        date: codec::date_from_db(&row.get::<_, String>(1)?).map_err(conversion_error)?,
        category,
        activity: row.get(3)?,
        minutes: Minutes::new(minutes).map_err(conversion_error)?,
        note: row.get(5)?,
        created_at: codec::instant_from_db(&row.get::<_, String>(6)?).map_err(conversion_error)?,
    })
}

impl TimeEntryRepository for SqliteTimeEntryRepository {
    fn upsert(&self, entry: &TimeEntry) -> RepoResult<()> {
        self.db.with_connection(|conn| {
            conn.execute(
                "INSERT INTO time_entries
                     (id, entry_date, category, activity, minutes, note, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(id) DO UPDATE SET
                     entry_date = excluded.entry_date,
                     category = excluded.category,
                     activity = excluded.activity,
                     minutes = excluded.minutes,
                     note = excluded.note",
                params![
                    entry.id.to_string(),
                    codec::date_to_db(entry.date),
                    entry.category.as_str(),
                    entry.activity,
                    entry.minutes.value(),
                    entry.note,
                    codec::instant_to_db(entry.created_at),
                ],
            )
            .map_err(map_sqlite_error)?;
            Ok(())
        })
    }

    fn find(&self, id: TimeEntryId) -> RepoResult<Option<TimeEntry>> {
        self.db.with_connection(|conn| {
            let mut statement = conn
                .prepare(&format!("SELECT {COLUMNS} FROM time_entries WHERE id = ?1"))
                .map_err(map_sqlite_error)?;
            statement
                .query_row(params![id.to_string()], row_to_time_entry)
                .optional()
                .map_err(map_sqlite_error)
        })
    }

    fn list_between(&self, range: DateRange) -> RepoResult<Vec<TimeEntry>> {
        self.db.with_connection(|conn| {
            let mut statement = conn
                .prepare(&format!(
                    "SELECT {COLUMNS} FROM time_entries
                     WHERE entry_date BETWEEN ?1 AND ?2
                     ORDER BY entry_date, created_at"
                ))
                .map_err(map_sqlite_error)?;
            let rows = statement
                .query_map(
                    params![
                        codec::date_to_db(range.start()),
                        codec::date_to_db(range.end())
                    ],
                    row_to_time_entry,
                )
                .map_err(map_sqlite_error)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(map_sqlite_error)
        })
    }

    fn delete(&self, id: TimeEntryId) -> RepoResult<bool> {
        self.db.with_connection(|conn| {
            let changed = conn
                .execute(
                    "DELETE FROM time_entries WHERE id = ?1",
                    params![id.to_string()],
                )
                .map_err(map_sqlite_error)?;
            Ok(changed > 0)
        })
    }
}
