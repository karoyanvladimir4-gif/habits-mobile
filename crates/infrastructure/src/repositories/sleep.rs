use std::str::FromStr;

use chrono::NaiveDate;
use habits_domain::ids::SleepRecordId;
use habits_domain::ports::{RepoResult, SleepRepository};
use habits_domain::range::DateRange;
use habits_domain::sleep::{SleepKind, SleepRecord};
use habits_domain::values::Rating;
use rusqlite::{OptionalExtension, Row, params};

use crate::codec;
use crate::db::SqliteDatabase;
use crate::error::{conversion_error, invalid_data, map_sqlite_error};

const COLUMNS: &str = "id, sleep_date, kind, bedtime, wake_time, quality, note, slot, \
                       latency_minutes, awakenings, awakening_minutes, factors_json, updated_at";

#[derive(Clone)]
pub struct SqliteSleepRepository {
    db: SqliteDatabase,
}

impl SqliteSleepRepository {
    #[must_use]
    pub const fn new(db: SqliteDatabase) -> Self {
        Self { db }
    }
}

fn row_to_sleep(row: &Row<'_>) -> rusqlite::Result<SleepRecord> {
    let kind: String = row.get(2)?;
    let kind = SleepKind::parse(&kind)
        .ok_or_else(|| invalid_data(format!("unknown sleep kind {kind}")))?;
    let quality: i64 = row.get(5)?;
    let quality = u8::try_from(quality)
        .map_err(|_| invalid_data(format!("sleep quality out of range: {quality}")))?;
    let slot: i64 = row.get(7)?;
    let slot = u32::try_from(slot)
        .map_err(|_| invalid_data(format!("sleep slot out of range: {slot}")))?;
    let latency: i64 = row.get(8)?;
    let awakenings: i64 = row.get(9)?;
    let awakening_minutes: i64 = row.get(10)?;
    let factors_json: String = row.get(11)?;
    let updated_at: Option<String> = row.get(12)?;
    let latency_minutes = u16::try_from(latency)
        .map_err(|_| invalid_data(format!("sleep latency out of range: {latency}")))?;
    let awakenings = u16::try_from(awakenings)
        .map_err(|_| invalid_data(format!("sleep awakenings out of range: {awakenings}")))?;
    let awakening_minutes = u16::try_from(awakening_minutes).map_err(|_| {
        invalid_data(format!(
            "sleep awake minutes out of range: {awakening_minutes}"
        ))
    })?;
    Ok(SleepRecord {
        id: SleepRecordId::from_str(&row.get::<_, String>(0)?).map_err(conversion_error)?,
        date: codec::date_from_db(&row.get::<_, String>(1)?).map_err(conversion_error)?,
        kind,
        bedtime: codec::fixed_offset_from_db(&row.get::<_, String>(3)?)
            .map_err(conversion_error)?,
        wake_time: codec::fixed_offset_from_db(&row.get::<_, String>(4)?)
            .map_err(conversion_error)?,
        quality: Rating::new(quality).map_err(conversion_error)?,
        note: row.get(6)?,
        slot,
        latency_minutes,
        awakenings,
        awakening_minutes,
        factors: serde_json::from_str(&factors_json).map_err(conversion_error)?,
        updated_at: updated_at
            .map(|value| codec::instant_from_db(&value))
            .transpose()
            .map_err(conversion_error)?,
    })
}

impl SleepRepository for SqliteSleepRepository {
    fn upsert(&self, record: &SleepRecord) -> RepoResult<()> {
        self.db.with_connection(|conn| {
            conn.execute(
                "INSERT INTO sleep_records
                     (id, sleep_date, kind, bedtime, wake_time, quality, note, slot,
                      latency_minutes, awakenings, awakening_minutes, factors_json, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                 ON CONFLICT(sleep_date, kind, slot) DO UPDATE SET
                     bedtime = excluded.bedtime,
                     wake_time = excluded.wake_time,
                     quality = excluded.quality,
                     note = excluded.note,
                     latency_minutes = excluded.latency_minutes,
                     awakenings = excluded.awakenings,
                     awakening_minutes = excluded.awakening_minutes,
                     factors_json = excluded.factors_json,
                     updated_at = excluded.updated_at",
                params![
                    record.id.to_string(),
                    codec::date_to_db(record.date),
                    record.kind.as_str(),
                    codec::fixed_offset_to_db(record.bedtime),
                    codec::fixed_offset_to_db(record.wake_time),
                    record.quality.value(),
                    record.note,
                    record.slot,
                    i64::from(record.latency_minutes),
                    i64::from(record.awakenings),
                    i64::from(record.awakening_minutes),
                    serde_json::to_string(&record.factors).map_err(crate::error::data_error)?,
                    record.updated_at.map_or_else(
                        || codec::fixed_offset_to_db(record.wake_time),
                        codec::instant_to_db,
                    ),
                ],
            )
            .map_err(map_sqlite_error)?;
            Ok(())
        })
    }

    fn find(&self, date: NaiveDate, kind: SleepKind) -> RepoResult<Option<SleepRecord>> {
        self.db.with_connection(|conn| {
            let mut statement = conn
                .prepare(&format!(
                    "SELECT {COLUMNS} FROM sleep_records
                     WHERE sleep_date = ?1 AND kind = ?2
                     ORDER BY slot
                     LIMIT 1"
                ))
                .map_err(map_sqlite_error)?;
            statement
                .query_row(
                    params![codec::date_to_db(date), kind.as_str()],
                    row_to_sleep,
                )
                .optional()
                .map_err(map_sqlite_error)
        })
    }

    fn list_between(&self, range: DateRange) -> RepoResult<Vec<SleepRecord>> {
        self.db.with_connection(|conn| {
            let mut statement = conn
                .prepare(&format!(
                    "SELECT {COLUMNS} FROM sleep_records
                     WHERE sleep_date BETWEEN ?1 AND ?2
                     ORDER BY sleep_date, kind, slot"
                ))
                .map_err(map_sqlite_error)?;
            let rows = statement
                .query_map(
                    params![
                        codec::date_to_db(range.start()),
                        codec::date_to_db(range.end())
                    ],
                    row_to_sleep,
                )
                .map_err(map_sqlite_error)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(map_sqlite_error)
        })
    }

    fn list_for_date(&self, date: NaiveDate) -> RepoResult<Vec<SleepRecord>> {
        self.db.with_connection(|conn| {
            let mut statement = conn
                .prepare(&format!(
                    "SELECT {COLUMNS} FROM sleep_records
                     WHERE sleep_date = ?1
                     ORDER BY kind, slot"
                ))
                .map_err(map_sqlite_error)?;
            let rows = statement
                .query_map(params![codec::date_to_db(date)], row_to_sleep)
                .map_err(map_sqlite_error)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(map_sqlite_error)
        })
    }

    fn delete(&self, id: SleepRecordId) -> RepoResult<bool> {
        self.db.with_connection(|conn| {
            let changed = conn
                .execute(
                    "DELETE FROM sleep_records WHERE id = ?1",
                    params![id.to_string()],
                )
                .map_err(map_sqlite_error)?;
            Ok(changed > 0)
        })
    }
}
