use std::str::FromStr;

use chrono::{DateTime, Utc};
use habits_domain::ids::NotificationId;
use habits_domain::notification::{Notification, NotificationKind};
use habits_domain::ports::{NotificationRepository, RepoResult};
use rusqlite::{Row, params};

use crate::codec;
use crate::db::SqliteDatabase;
use crate::error::{conversion_error, invalid_data, map_sqlite_error};

const COLUMNS: &str = "id, due_at, kind, title, body, dedupe_key, shown_at";

#[derive(Clone)]
pub struct SqliteNotificationRepository {
    db: SqliteDatabase,
}

impl SqliteNotificationRepository {
    #[must_use]
    pub const fn new(db: SqliteDatabase) -> Self {
        Self { db }
    }
}

fn row_to_notification(row: &Row<'_>) -> rusqlite::Result<Notification> {
    let kind: String = row.get(2)?;
    let kind = NotificationKind::parse(&kind)
        .ok_or_else(|| invalid_data(format!("unknown notification kind {kind}")))?;
    let shown_at: Option<String> = row.get(6)?;
    Ok(Notification {
        id: NotificationId::from_str(&row.get::<_, String>(0)?).map_err(conversion_error)?,
        due_at: codec::instant_from_db(&row.get::<_, String>(1)?).map_err(conversion_error)?,
        kind,
        title: row.get(3)?,
        body: row.get(4)?,
        dedupe_key: row.get(5)?,
        shown_at: shown_at
            .map(|value| codec::instant_from_db(&value))
            .transpose()
            .map_err(conversion_error)?,
    })
}

impl NotificationRepository for SqliteNotificationRepository {
    fn enqueue(&self, notification: &Notification) -> RepoResult<bool> {
        self.db.with_connection(|conn| {
            let changed = conn
                .execute(
                    "INSERT OR IGNORE INTO notifications
                         (id, due_at, kind, title, body, dedupe_key, shown_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        notification.id.to_string(),
                        codec::instant_to_db(notification.due_at),
                        notification.kind.as_str(),
                        notification.title,
                        notification.body,
                        notification.dedupe_key,
                        notification.shown_at.map(codec::instant_to_db),
                    ],
                )
                .map_err(map_sqlite_error)?;
            Ok(changed > 0)
        })
    }

    fn pending(&self, now: DateTime<Utc>, limit: usize) -> RepoResult<Vec<Notification>> {
        self.db.with_connection(|conn| {
            let mut statement = conn
                .prepare(&format!(
                    "SELECT {COLUMNS} FROM notifications
                     WHERE shown_at IS NULL AND due_at <= ?1
                     ORDER BY due_at LIMIT ?2"
                ))
                .map_err(map_sqlite_error)?;
            let rows = statement
                .query_map(
                    params![
                        codec::instant_to_db(now),
                        i64::try_from(limit).unwrap_or(i64::MAX)
                    ],
                    row_to_notification,
                )
                .map_err(map_sqlite_error)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(map_sqlite_error)
        })
    }

    fn mark_shown(&self, id: NotificationId, shown_at: DateTime<Utc>) -> RepoResult<()> {
        self.db.with_connection(|conn| {
            let changed = conn
                .execute(
                    "UPDATE notifications SET shown_at = ?2 WHERE id = ?1",
                    params![id.to_string(), codec::instant_to_db(shown_at)],
                )
                .map_err(map_sqlite_error)?;
            if changed == 0 {
                return Err(habits_domain::RepositoryError::NotFound {
                    entity: "notification",
                    id: id.to_string(),
                });
            }
            Ok(())
        })
    }

    fn prune_shown_before(&self, cutoff: DateTime<Utc>) -> RepoResult<usize> {
        self.db.with_connection(|conn| {
            let changed = conn
                .execute(
                    "DELETE FROM notifications WHERE shown_at IS NOT NULL AND shown_at < ?1",
                    params![codec::instant_to_db(cutoff)],
                )
                .map_err(map_sqlite_error)?;
            Ok(changed)
        })
    }

    fn count_since(&self, since: DateTime<Utc>) -> RepoResult<u32> {
        self.db.with_connection(|conn| {
            let count: i64 = conn
                .query_row(
                    "SELECT count(*) FROM notifications WHERE due_at >= ?1",
                    params![codec::instant_to_db(since)],
                    |row| row.get(0),
                )
                .map_err(map_sqlite_error)?;
            Ok(u32::try_from(count).unwrap_or(u32::MAX))
        })
    }
}
