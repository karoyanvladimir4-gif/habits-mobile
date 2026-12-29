use std::str::FromStr;

use chrono::NaiveDate;
use habits_domain::ids::JournalEntryId;
use habits_domain::journal::JournalEntry;
use habits_domain::ports::{JournalRepository, RepoResult};
use habits_domain::range::DateRange;
use habits_domain::values::Rating;
use rusqlite::{OptionalExtension, Row, params};

use crate::codec;
use crate::db::SqliteDatabase;
use crate::error::{conversion_error, data_error, invalid_data, map_sqlite_error};

const COLUMNS: &str = "id, entry_date, title, content, mood, tags, created_at, updated_at, \
                       energy, pinned, entry_time, mood_tags_json";

#[derive(Clone)]
pub struct SqliteJournalRepository {
    db: SqliteDatabase,
}

impl SqliteJournalRepository {
    #[must_use]
    pub const fn new(db: SqliteDatabase) -> Self {
        Self { db }
    }
}

fn row_to_journal(row: &Row<'_>) -> rusqlite::Result<JournalEntry> {
    let mood: Option<i64> = row.get(4)?;
    let tags: String = row.get(5)?;
    let energy: Option<i64> = row.get(8)?;
    let rating = |value: i64| -> rusqlite::Result<Rating> {
        let value = u8::try_from(value)
            .map_err(|_| invalid_data(format!("rating out of range: {value}")))?;
        Rating::new(value).map_err(conversion_error)
    };
    Ok(JournalEntry {
        id: JournalEntryId::from_str(&row.get::<_, String>(0)?).map_err(conversion_error)?,
        date: codec::date_from_db(&row.get::<_, String>(1)?).map_err(conversion_error)?,
        title: row.get(2)?,
        content: row.get(3)?,
        mood: mood.map(rating).transpose()?,
        energy: energy.map(rating).transpose()?,
        pinned: row.get::<_, i64>(9)? != 0,
        tags: serde_json::from_str(&tags).map_err(conversion_error)?,
        created_at: codec::instant_from_db(&row.get::<_, String>(6)?).map_err(conversion_error)?,
        updated_at: codec::instant_from_db(&row.get::<_, String>(7)?).map_err(conversion_error)?,
        entry_time: codec::optional_time_from_db(row.get(10)?).map_err(conversion_error)?,
        mood_tags: serde_json::from_str::<Vec<String>>(&row.get::<_, String>(11)?)
            .map_err(conversion_error)?,
    })
}

impl JournalRepository for SqliteJournalRepository {
    fn upsert(&self, entry: &JournalEntry) -> RepoResult<()> {
        self.db.with_connection(|conn| {
            conn.execute(
                "INSERT INTO journal_entries
                     (id, entry_date, title, content, mood, tags, created_at, updated_at, energy,
                      pinned, entry_time, mood_tags_json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
                 ON CONFLICT(entry_date) DO UPDATE SET
                     title = excluded.title,
                     content = excluded.content,
                     mood = excluded.mood,
                     tags = excluded.tags,
                     updated_at = excluded.updated_at,
                     energy = excluded.energy,
                     pinned = excluded.pinned,
                     entry_time = excluded.entry_time,
                     mood_tags_json = excluded.mood_tags_json",
                params![
                    entry.id.to_string(),
                    codec::date_to_db(entry.date),
                    entry.title,
                    entry.content,
                    entry.mood.map(Rating::value),
                    serde_json::to_string(&entry.tags).map_err(data_error)?,
                    codec::instant_to_db(entry.created_at),
                    codec::instant_to_db(entry.updated_at),
                    entry.energy.map(Rating::value),
                    i64::from(entry.pinned),
                    codec::optional_time_to_db(entry.entry_time),
                    serde_json::to_string(&entry.mood_tags).map_err(data_error)?,
                ],
            )
            .map_err(map_sqlite_error)?;
            Ok(())
        })
    }

    fn find_by_date(&self, date: NaiveDate) -> RepoResult<Option<JournalEntry>> {
        self.db.with_connection(|conn| {
            let mut statement = conn
                .prepare(&format!(
                    "SELECT {COLUMNS} FROM journal_entries WHERE entry_date = ?1"
                ))
                .map_err(map_sqlite_error)?;
            statement
                .query_row(params![codec::date_to_db(date)], row_to_journal)
                .optional()
                .map_err(map_sqlite_error)
        })
    }

    fn list_between(&self, range: DateRange) -> RepoResult<Vec<JournalEntry>> {
        self.db.with_connection(|conn| {
            let mut statement = conn
                .prepare(&format!(
                    "SELECT {COLUMNS} FROM journal_entries
                     WHERE entry_date BETWEEN ?1 AND ?2
                     ORDER BY entry_date"
                ))
                .map_err(map_sqlite_error)?;
            let rows = statement
                .query_map(
                    params![
                        codec::date_to_db(range.start()),
                        codec::date_to_db(range.end())
                    ],
                    row_to_journal,
                )
                .map_err(map_sqlite_error)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(map_sqlite_error)
        })
    }

    fn delete(&self, date: NaiveDate) -> RepoResult<bool> {
        self.db.with_connection(|conn| {
            let changed = conn
                .execute(
                    "DELETE FROM journal_entries WHERE entry_date = ?1",
                    params![codec::date_to_db(date)],
                )
                .map_err(map_sqlite_error)?;
            Ok(changed > 0)
        })
    }
}
