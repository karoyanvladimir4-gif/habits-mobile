//! SQLite connection management.
//!
//! File databases keep a small pool of open connections. This is important
//! beyond raw open cost: closing the last connection to a WAL database forces
//! SQLite to checkpoint and delete the `-wal`/`-shm` files, so a
//! connect-per-query pattern turns every read into a WAL reset. Reusing
//! connections keeps the WAL warm and makes UI refreshes orders of magnitude
//! cheaper. Background analytics and the UI each borrow a connection for the
//! duration of one operation.
//!
//! In-memory databases (tests) share a single guarded connection.
//!
//! A process-wide `RwLock` coordinates ordinary operations with destructive
//! maintenance such as restoring a backup: every operation takes a read lock,
//! restore takes the write lock and drops all pooled connections first, so no
//! query can race a file replacement.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::Duration;

use habits_domain::RepositoryError;
use rusqlite::Connection;

use crate::error::map_sqlite_error;
use crate::migrations::{LATEST_SCHEMA_VERSION, migrate};
use crate::safety::{recover_corrupt_database, snapshot_before_migration};

const BUSY_TIMEOUT: Duration = Duration::from_secs(5);
/// Upper bound of idle connections kept open per database. Two cover the UI
/// thread and one background analytics worker; keeping the pool small bounds
/// SQLite's page cache, which matters on low-RAM Android phones.
const MAX_IDLE_CONNECTIONS: usize = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntegrityReport {
    pub ok: bool,
    pub messages: Vec<String>,
}

/// Compact database footprint used by the settings screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DatabaseStats {
    pub size_bytes: u64,
    pub schema_version: i64,
    pub habits: u64,
    pub archived_habits: u64,
    pub habit_entries: u64,
    pub sleep_records: u64,
    pub time_entries: u64,
    pub journal_entries: u64,
    pub notifications: u64,
}

#[derive(Clone)]
pub struct SqliteDatabase {
    location: Location,
    coordination: Arc<RwLock<()>>,
    pub(crate) pool: Arc<Mutex<Vec<Connection>>>,
}

#[derive(Clone)]
enum Location {
    File(Arc<PathBuf>),
    /// `None` while a thread-local transaction temporarily owns the connection.
    Memory(Arc<Mutex<Option<Connection>>>),
}

impl SqliteDatabase {
    /// Opens (or creates) a file database, applies pending migrations and runs
    /// a fast integrity check.
    ///
    /// When an existing database has pending schema migrations, a verified
    /// snapshot of the previous schema is written to `<db dir>/backups` before
    /// the first migration runs, so an upgrade can always be rolled back.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, RepositoryError> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|error| {
                RepositoryError::Storage(format!(
                    "cannot create database directory {}: {error}",
                    parent.display()
                ))
            })?;
        }

        let mut conn = open_configured(&path)?;
        // WAL is persistent for the database file, so it is set once here.
        let _mode: String = conn
            .query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))
            .map_err(map_sqlite_error)?;
        let current: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .map_err(map_sqlite_error)?;
        if current > 0 && current < LATEST_SCHEMA_VERSION {
            snapshot_before_migration(&conn, &path, current)?;
        }
        migrate(&mut conn)?;
        quick_check(&conn)?;
        tracing::info!(path = %path.display(), "database opened");

        Ok(Self {
            location: Location::File(Arc::new(path)),
            coordination: Arc::new(RwLock::new(())),
            pool: Arc::new(Mutex::new(vec![conn])),
        })
    }

    /// Opens the database and, if the main file is corrupt, restores the newest
    /// verified snapshot from `backup_dir` (quarantining the damaged file).
    ///
    /// Only genuine integrity/corruption errors (`RepositoryError::Integrity`,
    /// produced for a non-database file, a corrupt page or a failed
    /// `quick_check`) trigger recovery. Transient storage failures — a locked
    /// file, disk I/O errors, a failed migration with a conflicting schema — are
    /// returned as-is: quarantining a healthy file in those cases would lose
    /// recent data. A database with a schema newer than this build is never
    /// replaced either. Returns the opened database and the quarantined corrupt
    /// file path when an automatic recovery took place.
    pub fn open_with_recovery(
        path: impl AsRef<Path>,
        backup_dir: impl AsRef<Path>,
    ) -> Result<(Self, Option<PathBuf>), RepositoryError> {
        let path = path.as_ref().to_path_buf();
        match Self::open(&path) {
            Ok(db) => Ok((db, None)),
            Err(error) => {
                if !matches!(error, RepositoryError::Integrity(_))
                    || !path.exists()
                    || crate::safety::schema_is_newer(&path)
                {
                    return Err(error);
                }
                tracing::warn!(%error, "database open failed; trying automatic recovery from snapshots");
                match recover_corrupt_database(&path, backup_dir.as_ref()) {
                    Ok(Some(quarantined)) => {
                        let db = Self::open(&path)?;
                        tracing::warn!(
                            corrupt = %quarantined.display(),
                            "database restored from the newest valid snapshot"
                        );
                        Ok((db, Some(quarantined)))
                    }
                    Ok(None) | Err(_) => Err(error),
                }
            }
        }
    }

    /// In-memory database for tests; clones share the same connection.
    pub fn open_in_memory() -> Result<Self, RepositoryError> {
        let mut conn = Connection::open_in_memory().map_err(map_sqlite_error)?;
        configure(&conn).map_err(map_sqlite_error)?;
        migrate(&mut conn)?;
        quick_check(&conn)?;
        Ok(Self {
            location: Location::Memory(Arc::new(Mutex::new(Some(conn)))),
            coordination: Arc::new(RwLock::new(())),
            pool: Arc::new(Mutex::new(Vec::new())),
        })
    }

    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        match &self.location {
            Location::File(path) => Some(path.as_path()),
            Location::Memory(_) => None,
        }
    }

    /// Identity shared by clones of one logical database. Used to associate a
    /// thread-local transaction with the database it belongs to.
    pub(crate) fn instance_id(&self) -> usize {
        Arc::as_ptr(&self.pool) as usize
    }

    pub fn schema_version(&self) -> Result<i64, RepositoryError> {
        self.with_connection(|conn| {
            conn.query_row("PRAGMA user_version", [], |row| row.get(0))
                .map_err(map_sqlite_error)
        })
    }

    pub fn integrity_check(&self) -> Result<IntegrityReport, RepositoryError> {
        self.with_connection(|conn| integrity_report(conn))
    }

    /// Flushes the WAL into the main database file (no-op in memory).
    pub fn checkpoint(&self) -> Result<(), RepositoryError> {
        if matches!(self.location, Location::Memory(_)) {
            return Ok(());
        }
        self.with_connection(|conn| checkpoint_conn(conn))
    }

    /// Row counts and file size, shown in the "Data" settings card.
    pub fn stats(&self) -> Result<DatabaseStats, RepositoryError> {
        let size_bytes = self
            .path()
            .and_then(|path| fs::metadata(path).ok())
            .map_or(0, |meta| meta.len());
        let schema_version = self.schema_version()?;
        self.with_connection(|conn| {
            conn.query_row(
                "SELECT
                     (SELECT count(*) FROM habits),
                     (SELECT count(*) FROM habits WHERE archived_at IS NOT NULL),
                     (SELECT count(*) FROM habit_entries),
                     (SELECT count(*) FROM sleep_records),
                     (SELECT count(*) FROM time_entries),
                     (SELECT count(*) FROM journal_entries),
                     (SELECT count(*) FROM notifications)",
                [],
                |row| {
                    let count = |index: usize| -> rusqlite::Result<u64> {
                        let value: i64 = row.get(index)?;
                        Ok(u64::try_from(value).unwrap_or(0))
                    };
                    Ok(DatabaseStats {
                        size_bytes,
                        schema_version,
                        habits: count(0)?,
                        archived_habits: count(1)?,
                        habit_entries: count(2)?,
                        sleep_records: count(3)?,
                        time_entries: count(4)?,
                        journal_entries: count(5)?,
                        notifications: count(6)?,
                    })
                },
            )
            .map_err(map_sqlite_error)
        })
    }

    /// Permanently deletes every user record (habits, history, sleep, time,
    /// diary, notifications) and resets settings. The transaction is atomic:
    /// either everything is gone or nothing changed. Backups on disk are NOT
    /// touched here; the caller removes them explicitly after confirmation.
    pub fn wipe_all_data(&self) -> Result<(), RepositoryError> {
        self.with_connection(|conn| {
            let tx = conn.transaction().map_err(map_sqlite_error)?;
            for table in [
                "habit_entries",
                "habit_history",
                "habit_schedules",
                "habits",
                "sleep_records",
                "time_entries",
                "journal_entries",
                "notifications",
                "settings",
            ] {
                tx.execute(&format!("DELETE FROM {table}"), [])
                    .map_err(map_sqlite_error)?;
            }
            tx.commit().map_err(map_sqlite_error)
        })
    }

    /// Rebuilds the database file and refreshes query planner statistics.
    ///
    /// `VACUUM` needs free disk space roughly equal to the database size and
    /// rewrites the file in place, removing free pages left by deleted rows.
    pub fn optimize(&self) -> Result<(), RepositoryError> {
        self.with_connection(|conn| {
            conn.execute_batch(
                "PRAGMA wal_checkpoint(TRUNCATE);
                 PRAGMA optimize;
                 VACUUM;
                 ANALYZE;",
            )
            .map_err(map_sqlite_error)
        })
    }

    /// Runs `operation` with exclusive access to the database file.
    ///
    /// The closure must not call back into [`SqliteDatabase`] methods: that
    /// would try to re-acquire the lock and deadlock.
    pub(crate) fn with_exclusive<T>(
        &self,
        operation: impl FnOnce(&Path) -> Result<T, RepositoryError>,
    ) -> Result<T, RepositoryError> {
        let _guard = self
            .coordination
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        match &self.location {
            Location::File(path) => {
                // Drop pooled handles (and their WAL/shm descriptors) before
                // the caller replaces or deletes the database file.
                self.pool
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clear();
                operation(path.as_path())
            }
            Location::Memory(_) => Err(RepositoryError::Storage(
                "exclusive file access is not available for in-memory databases".to_owned(),
            )),
        }
    }

    /// Runs `operation` on a configured connection borrowed from the pool.
    ///
    /// When the current thread is inside an application transaction for this
    /// database, the operation joins that transaction's connection instead of
    /// borrowing a fresh one, so multi-repository use cases are atomic.
    pub(crate) fn with_connection<T>(
        &self,
        operation: impl FnOnce(&mut Connection) -> Result<T, RepositoryError>,
    ) -> Result<T, RepositoryError> {
        let mut slot = Some(operation);
        if let Some(result) =
            crate::transaction::with_active_transaction(self.instance_id(), |conn| {
                match slot.take() {
                    Some(operation) => operation(conn),
                    None => Err(RepositoryError::Storage(
                        "transaction operation was already consumed".to_owned(),
                    )),
                }
            })
        {
            return result;
        }
        let Some(operation) = slot.take() else {
            return Err(RepositoryError::Storage(
                "transaction operation was already consumed".to_owned(),
            ));
        };
        let _guard = self
            .coordination
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        match &self.location {
            Location::File(path) => {
                let pooled = self
                    .pool
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .pop();
                let mut conn = match pooled {
                    Some(conn) => conn,
                    None => open_configured(path)?,
                };
                let result = operation(&mut conn);
                if !conn.is_autocommit() {
                    // A failed operation must not return a connection with an
                    // open transaction to the pool.
                    let _ = conn.execute_batch("ROLLBACK");
                }
                let mut pool = self.pool.lock().unwrap_or_else(PoisonError::into_inner);
                if pool.len() < MAX_IDLE_CONNECTIONS {
                    pool.push(conn);
                }
                result
            }
            Location::Memory(shared) => {
                let mut guard = shared.lock().unwrap_or_else(PoisonError::into_inner);
                let Some(conn) = guard.as_mut() else {
                    return Err(RepositoryError::Storage(
                        "database is busy inside an active transaction".to_owned(),
                    ));
                };
                operation(conn)
            }
        }
    }
}

impl SqliteDatabase {
    /// Borrows a connection (and the matching coordination guard) for a
    /// multi-statement transaction. Used by [`crate::transaction`].
    pub(crate) fn borrow_for_transaction(&self) -> Result<TransactionBorrow<'_>, RepositoryError> {
        match &self.location {
            Location::File(path) => {
                let guard = self
                    .coordination
                    .read()
                    .unwrap_or_else(PoisonError::into_inner);
                let pooled = self
                    .pool
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .pop();
                let conn = match pooled {
                    Some(conn) => conn,
                    None => open_configured(path)?,
                };
                Ok(TransactionBorrow::File {
                    _guard: guard,
                    conn: Some(conn),
                })
            }
            Location::Memory(shared) => {
                let guard = shared.lock().unwrap_or_else(PoisonError::into_inner);
                if guard.is_none() {
                    return Err(RepositoryError::Storage(
                        "database is busy inside an active transaction".to_owned(),
                    ));
                }
                Ok(TransactionBorrow::Memory { _guard: guard })
            }
        }
    }
}

/// Guard that lends a connection to a transaction and puts it back even when
/// the operation fails.
pub(crate) enum TransactionBorrow<'a> {
    File {
        _guard: std::sync::RwLockReadGuard<'a, ()>,
        conn: Option<Connection>,
    },
    Memory {
        _guard: std::sync::MutexGuard<'a, Option<Connection>>,
    },
}

impl TransactionBorrow<'_> {
    pub(crate) fn take_connection(&mut self) -> Result<Connection, RepositoryError> {
        match self {
            Self::File { conn, .. } => conn.take().ok_or_else(|| {
                RepositoryError::Storage("transaction connection was already taken".to_owned())
            }),
            Self::Memory { _guard: guard } => guard.take().ok_or_else(|| {
                RepositoryError::Storage("database is busy inside an active transaction".to_owned())
            }),
        }
    }

    pub(crate) fn put_connection_back(&mut self, db: &SqliteDatabase, conn: Connection) {
        match self {
            Self::File { .. } => {
                let mut pool = db.pool.lock().unwrap_or_else(PoisonError::into_inner);
                if pool.len() < MAX_IDLE_CONNECTIONS {
                    pool.push(conn);
                }
            }
            Self::Memory { _guard: guard } => {
                **guard = Some(conn);
            }
        }
    }
}

fn open_configured(path: &Path) -> Result<Connection, RepositoryError> {
    let conn = Connection::open(path).map_err(map_sqlite_error)?;
    configure(&conn).map_err(map_sqlite_error)?;
    Ok(conn)
}

/// Applies the low-memory connection settings shared by the phone build and
/// the desktop preview:
/// * `synchronous = NORMAL` is the recommended pairing with WAL: durable
///   against app crashes and noticeably faster on budget flash storage.
/// * `cache_size = -2000` caps SQLite's page cache at 2 MB per connection
///   (the desktop build used 16 MB and up to four pooled connections).
/// * `mmap_size = 0` avoids reserving a large mapping on 32-bit devices.
fn configure(conn: &Connection) -> rusqlite::Result<()> {
    conn.busy_timeout(BUSY_TIMEOUT)?;
    conn.execute_batch(
        "PRAGMA foreign_keys = ON;
         PRAGMA synchronous = NORMAL;
         PRAGMA temp_store = MEMORY;
         PRAGMA cache_size = -2000;
         PRAGMA mmap_size = 0;",
    )
}

pub(crate) fn checkpoint_conn(conn: &Connection) -> Result<(), RepositoryError> {
    // The pragma returns (busy, log_frames, checkpointed_frames).
    let _: (i64, i64, i64) = conn
        .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })
        .map_err(map_sqlite_error)?;
    Ok(())
}

fn pragma_strings(conn: &Connection, pragma: &str) -> Result<Vec<String>, RepositoryError> {
    let mut statement = conn.prepare(pragma).map_err(map_sqlite_error)?;
    let rows = statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(map_sqlite_error)?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(map_sqlite_error)
}

fn quick_check(conn: &Connection) -> Result<(), RepositoryError> {
    let messages = pragma_strings(conn, "PRAGMA quick_check")?;
    if messages.len() == 1 && messages[0] == "ok" {
        Ok(())
    } else {
        Err(RepositoryError::Integrity(messages.join("; ")))
    }
}

pub(crate) fn integrity_report(conn: &Connection) -> Result<IntegrityReport, RepositoryError> {
    let integrity = pragma_strings(conn, "PRAGMA integrity_check")?;
    let mut foreign_keys = Vec::new();
    {
        let mut statement = conn
            .prepare("PRAGMA foreign_key_check")
            .map_err(map_sqlite_error)?;
        let rows = statement
            .query_map([], |row| {
                let table: String = row.get(0)?;
                let rowid: Option<i64> = row.get(1)?;
                let parent: String = row.get(2)?;
                let fk: i64 = row.get(3)?;
                Ok(format!(
                    "foreign key violation in {table} row {rowid:?} referencing {parent} (fk {fk})"
                ))
            })
            .map_err(map_sqlite_error)?;
        for row in rows {
            foreign_keys.push(row.map_err(map_sqlite_error)?);
        }
    }

    let integrity_ok = !integrity.is_empty() && integrity.iter().all(|message| message == "ok");
    let ok = integrity_ok && foreign_keys.is_empty();
    let mut messages = Vec::new();
    if ok {
        messages.push("ok".to_owned());
    } else {
        messages.extend(integrity);
        messages.extend(foreign_keys);
    }
    Ok(IntegrityReport { ok, messages })
}

#[cfg(test)]
mod tests {
    use habits_application::ports::BackupService as _;
    use tempfile::tempdir;

    use super::*;
    use crate::migrations::LATEST_SCHEMA_VERSION;

    #[test]
    fn file_database_has_latest_schema_and_is_healthy() {
        let dir = tempdir().unwrap();
        let db = SqliteDatabase::open(dir.path().join("nested/habits.sqlite")).unwrap();
        assert_eq!(db.schema_version().unwrap(), LATEST_SCHEMA_VERSION);
        let report = db.integrity_check().unwrap();
        assert!(report.ok, "{:?}", report.messages);
        assert!(db.path().is_some());
    }

    #[test]
    fn data_persists_across_reopen() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("habits.sqlite");
        {
            let db = SqliteDatabase::open(&path).unwrap();
            db.with_connection(|conn| {
                conn.execute(
                    "INSERT INTO settings (key, value) VALUES ('probe', 'value')",
                    [],
                )
                .map_err(map_sqlite_error)?;
                Ok(())
            })
            .unwrap();
        }
        let db = SqliteDatabase::open(&path).unwrap();
        let value: String = db
            .with_connection(|conn| {
                conn.query_row(
                    "SELECT value FROM settings WHERE key = 'probe'",
                    [],
                    |row| row.get(0),
                )
                .map_err(map_sqlite_error)
            })
            .unwrap();
        assert_eq!(value, "value");
    }

    #[test]
    fn memory_clones_share_state() {
        let db = SqliteDatabase::open_in_memory().unwrap();
        let clone = db.clone();
        db.with_connection(|conn| {
            conn.execute("INSERT INTO settings (key, value) VALUES ('a', 'b')", [])
                .map_err(map_sqlite_error)?;
            Ok(())
        })
        .unwrap();
        let value: String = clone
            .with_connection(|conn| {
                conn.query_row("SELECT value FROM settings WHERE key = 'a'", [], |row| {
                    row.get(0)
                })
                .map_err(map_sqlite_error)
            })
            .unwrap();
        assert_eq!(value, "b");
        assert!(clone.path().is_none());
    }

    #[test]
    fn exclusive_access_rejects_memory_databases() {
        let db = SqliteDatabase::open_in_memory().unwrap();
        let result = db.with_exclusive(|_| Ok(()));
        assert!(result.is_err());
    }

    #[test]
    fn exclusive_access_can_replace_a_file() {
        let dir = tempdir().unwrap();
        let db = SqliteDatabase::open(dir.path().join("habits.sqlite")).unwrap();
        let path = db
            .with_exclusive(|path| {
                assert!(path.exists());
                Ok(path.to_path_buf())
            })
            .unwrap();
        assert!(path.ends_with("habits.sqlite"));
    }

    #[test]
    fn sequential_operations_reuse_one_connection() {
        let dir = tempdir().unwrap();
        let db = SqliteDatabase::open(dir.path().join("habits.sqlite")).unwrap();
        for _ in 0..50 {
            let version = db.schema_version().unwrap();
            assert_eq!(version, LATEST_SCHEMA_VERSION);
        }
        let pooled = db.pool.lock().unwrap().len();
        assert_eq!(
            pooled, 1,
            "a warm pool must not open a connection per query"
        );
    }

    #[test]
    fn exclusive_access_drops_pooled_handles() {
        let dir = tempdir().unwrap();
        let db = SqliteDatabase::open(dir.path().join("habits.sqlite")).unwrap();
        db.schema_version().unwrap();
        assert_eq!(db.pool.lock().unwrap().len(), 1);
        db.with_exclusive(|_| Ok(())).unwrap();
        assert_eq!(db.pool.lock().unwrap().len(), 0);
        // The database still works after the pooled handles were dropped.
        assert_eq!(db.schema_version().unwrap(), LATEST_SCHEMA_VERSION);
    }

    #[test]
    fn existing_database_is_snapshotted_before_migration() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("habits.sqlite");
        {
            let mut conn = Connection::open(&path).unwrap();
            configure(&conn).unwrap();
            crate::migrations::migrate_to(&mut conn, 5).unwrap();
            conn.execute(
                "INSERT INTO settings (key, value) VALUES ('before_upgrade', 'kept')",
                [],
            )
            .unwrap();
        }
        let db = SqliteDatabase::open(&path).unwrap();
        assert_eq!(db.schema_version().unwrap(), LATEST_SCHEMA_VERSION);
        let backup_dir = dir.path().join("backups");
        let snapshots: Vec<_> = fs::read_dir(&backup_dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.path())
            .filter(|entry| {
                entry
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with("habits-premigrate-v5-"))
            })
            .collect();
        assert_eq!(snapshots.len(), 1, "one pre-migration snapshot expected");
        let snapshot =
            Connection::open_with_flags(&snapshots[0], rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
                .unwrap();
        let version: i64 = snapshot
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, 5, "snapshot must keep the old schema version");
        let value: String = snapshot
            .query_row(
                "SELECT value FROM settings WHERE key = 'before_upgrade'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(value, "kept", "snapshot must contain the pre-upgrade data");
        // The upgraded database still has the row.
        let value: String = db
            .with_connection(|conn| {
                conn.query_row(
                    "SELECT value FROM settings WHERE key = 'before_upgrade'",
                    [],
                    |row| row.get(0),
                )
                .map_err(map_sqlite_error)
            })
            .unwrap();
        assert_eq!(value, "kept");
    }

    #[test]
    fn fresh_database_does_not_create_pre_migration_snapshot() {
        let dir = tempdir().unwrap();
        let _db = SqliteDatabase::open(dir.path().join("fresh.sqlite")).unwrap();
        assert!(!dir.path().join("backups").exists());
    }

    #[test]
    fn failed_migration_leaves_the_previous_schema_and_data_intact() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("habits.sqlite");
        {
            let mut conn = Connection::open(&path).unwrap();
            configure(&conn).unwrap();
            crate::migrations::migrate_to(&mut conn, 5).unwrap();
            // A leftover table with the name migration v6 wants to create
            // makes the v6 script fail after several ALTER TABLE statements.
            conn.execute_batch("CREATE TABLE habit_history (unexpected TEXT);")
                .unwrap();
        }
        let result = SqliteDatabase::open(&path);
        assert!(
            result.is_err(),
            "migration must fail on the conflicting table"
        );
        let conn = Connection::open(&path).unwrap();
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, 5, "failed migration must not bump user_version");
        let mut statement = conn.prepare("PRAGMA table_info(habits)").unwrap();
        let columns: Vec<String> = statement
            .query_map([], |row| row.get::<_, String>(1))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert!(
            !columns.iter().any(|column| column == "min_amount"),
            "ALTER TABLE statements of the failed migration must be rolled back"
        );
        // The pre-migration snapshot was still written for the failed attempt.
        let backups: Vec<_> = fs::read_dir(dir.path().join("backups"))
            .unwrap()
            .flatten()
            .collect();
        assert_eq!(backups.len(), 1);
    }

    #[test]
    fn corrupt_database_is_restored_from_newest_valid_snapshot() {
        use habits_domain::habit::{Habit, HabitSchedule};
        use habits_domain::ports::HabitRepository;
        use habits_domain::values::{HabitName, TargetAmount};

        let dir = tempdir().unwrap();
        let path = dir.path().join("habits.sqlite");
        let backup_dir = dir.path().join("backups");
        {
            let db = SqliteDatabase::open(&path).unwrap();
            let repos = crate::repositories::SqliteRepositories::new(db.clone());
            let habit = Habit::new(
                HabitName::new("Чтение").unwrap(),
                HabitSchedule::Daily,
                TargetAmount::one(),
                chrono::Utc::now(),
            )
            .unwrap();
            repos.habits.upsert(&habit).unwrap();
            let backups = crate::backup::SqliteBackupService::new(db.clone(), backup_dir.clone());
            backups.create_backup(Some("manual")).unwrap();
        }
        // Simulate a power loss that left garbage in the main database file.
        fs::write(&path, b"this is not a sqlite database at all").unwrap();
        let (db, quarantined) = SqliteDatabase::open_with_recovery(&path, &backup_dir).unwrap();
        let quarantined = quarantined.expect("corrupt file must be quarantined");
        assert!(quarantined.exists());
        let repos = crate::repositories::SqliteRepositories::new(db.clone());
        assert_eq!(repos.habits.list(true).unwrap().len(), 1);
        assert!(db.integrity_check().unwrap().ok);
    }

    #[test]
    fn corrupt_database_without_valid_snapshot_keeps_original_file() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("habits.sqlite");
        fs::create_dir_all(dir.path().join("backups")).unwrap();
        fs::write(dir.path().join("backups").join("broken.sqlite"), b"junk").unwrap();
        fs::write(&path, b"junk database").unwrap();
        assert!(SqliteDatabase::open_with_recovery(&path, dir.path().join("backups")).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"junk database");
        let leftovers: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().contains(".corrupt-"))
            .collect();
        assert!(leftovers.is_empty(), "original file must be put back");
    }

    #[test]
    fn failed_migration_is_not_mistaken_for_corruption_by_recovery() {
        use habits_domain::habit::{Habit, HabitSchedule};
        use habits_domain::ports::HabitRepository;
        use habits_domain::values::{HabitName, TargetAmount};

        let dir = tempdir().unwrap();
        let path = dir.path().join("habits.sqlite");
        let backup_dir = dir.path().join("backups");
        // A valid older snapshot exists and would be restored if recovery ran.
        {
            let other = dir.path().join("snapshot-source.sqlite");
            let db = SqliteDatabase::open(&other).unwrap();
            let repos = crate::repositories::SqliteRepositories::new(db.clone());
            let habit = Habit::new(
                HabitName::new("Из копии").unwrap(),
                HabitSchedule::Daily,
                TargetAmount::one(),
                chrono::Utc::now(),
            )
            .unwrap();
            repos.habits.upsert(&habit).unwrap();
            fs::create_dir_all(&backup_dir).unwrap();
            let snapshot = crate::backup::SqliteBackupService::new(db.clone(), backup_dir.clone());
            snapshot.create_backup(Some("older")).unwrap();
        }
        // The live database is a healthy v5 file whose v6 migration fails
        // because a conflicting table already uses the migration's table name.
        {
            let mut conn = Connection::open(&path).unwrap();
            configure(&conn).unwrap();
            crate::migrations::migrate_to(&mut conn, 5).unwrap();
            conn.execute_batch("CREATE TABLE habit_history (unexpected TEXT);")
                .unwrap();
        }
        let result = SqliteDatabase::open_with_recovery(&path, &backup_dir);
        assert!(
            result.is_err(),
            "a schema failure must be reported, not hidden"
        );
        // The database still has its v5 schema and was NOT replaced by the
        // v6 snapshot that contains the "Из копии" habit. (Opening the file
        // switches it to WAL mode, so only the schema and data are compared.)
        let conn = Connection::open(&path).unwrap();
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, 5, "the live v5 database must not be replaced");
        let mut statement = conn.prepare("PRAGMA table_info(habits)").unwrap();
        let has_min_amount = statement
            .query_map([], |row| row.get::<_, String>(1))
            .unwrap()
            .filter_map(Result::ok)
            .any(|column| column == "min_amount");
        assert!(
            !has_min_amount,
            "the v6 snapshot from backups must not have been copied over the live file"
        );
        let quarantined: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().contains(".corrupt-"))
            .collect();
        assert!(
            quarantined.is_empty(),
            "a migration failure must not quarantine a healthy database"
        );
    }

    #[test]
    fn newer_schema_is_never_replaced_by_an_older_snapshot() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("habits.sqlite");
        let backup_dir = dir.path().join("backups");
        {
            let db = SqliteDatabase::open(&path).unwrap();
            let backups = crate::backup::SqliteBackupService::new(db.clone(), backup_dir.clone());
            backups.create_backup(Some("manual")).unwrap();
            db.with_connection(|conn| {
                conn.execute_batch("PRAGMA user_version = 999;")
                    .map_err(map_sqlite_error)
            })
            .unwrap();
        }
        let result = SqliteDatabase::open_with_recovery(&path, &backup_dir);
        assert!(result.is_err());
        let conn = Connection::open(&path).unwrap();
        let version: i64 = conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, 999);
    }

    #[test]
    fn concurrent_readers_share_a_bounded_pool() {
        let dir = tempdir().unwrap();
        let db = SqliteDatabase::open(dir.path().join("habits.sqlite")).unwrap();
        let handles: Vec<_> = (0..8)
            .map(|_| {
                let db = db.clone();
                std::thread::spawn(move || {
                    for _ in 0..40 {
                        assert_eq!(db.schema_version().unwrap(), LATEST_SCHEMA_VERSION);
                    }
                })
            })
            .collect();
        for handle in handles {
            handle.join().unwrap();
        }
        assert!(db.pool.lock().unwrap().len() <= MAX_IDLE_CONNECTIONS);
    }

    #[test]
    fn wipe_all_data_clears_every_user_table_atomically() {
        let db = SqliteDatabase::open_in_memory().unwrap();
        db.with_connection(|conn| {
            conn.execute_batch(
                "INSERT INTO habits (id, name, schedule_json, target, created_at)
                     VALUES ('h1', 'Вода', '{\"type\":\"daily\"}', 1.0, '2026-01-01T00:00:00Z');
                 INSERT INTO habit_entries (id, habit_id, entry_date, amount, target_snapshot, completed, logged_at)
                     VALUES ('e1', 'h1', '2026-01-02', 1.0, 1.0, 1, '2026-01-02T00:00:00Z');
                 INSERT INTO habit_schedules (habit_id, schedule_json, valid_from)
                     VALUES ('h1', '{\"type\":\"daily\"}', '2026-01-01');
                 INSERT INTO journal_entries (id, entry_date, content, created_at, updated_at)
                     VALUES ('j1', '2026-01-02', 'Текст', '2026-01-02T00:00:00Z', '2026-01-02T00:00:00Z');
                 INSERT INTO settings (key, value) VALUES ('app_settings', '{}');",
            )
            .map_err(map_sqlite_error)?;
            Ok(())
        })
        .unwrap();
        db.wipe_all_data().unwrap();
        let stats = db.stats().unwrap();
        assert_eq!(stats.habits, 0);
        assert_eq!(stats.habit_entries, 0);
        assert_eq!(stats.journal_entries, 0);
        db.with_connection(|conn| {
            let settings: i64 = conn
                .query_row("SELECT count(*) FROM settings", [], |row| row.get(0))
                .map_err(map_sqlite_error)?;
            let schedules: i64 = conn
                .query_row("SELECT count(*) FROM habit_schedules", [], |row| row.get(0))
                .map_err(map_sqlite_error)?;
            Ok((settings, schedules))
        })
        .map(|(settings, schedules)| {
            assert_eq!(settings, 0);
            assert_eq!(schedules, 0);
        })
        .unwrap();
    }
}
