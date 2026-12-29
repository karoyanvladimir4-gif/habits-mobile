//! SQLite snapshot, verification and restore.
//!
//! Snapshots are created with SQLite's online backup API (a consistent copy
//! even while WAL is active). Restores are validated on a staging copy first,
//! then performed under an exclusive lock. Before replacing the live file a
//! safety snapshot is taken; if anything fails afterwards the safety snapshot
//! is copied back.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{DateTime, Utc};
use habits_application::ports::{BackupError, BackupInfo, BackupService, RestoreOutcome};
use habits_domain::RepositoryError;
use rusqlite::{Connection, OpenFlags};

use crate::db::{SqliteDatabase, checkpoint_conn, integrity_report};
use crate::error::map_sqlite_error;
use crate::migrations::{LATEST_SCHEMA_VERSION, migrate};

const BACKUP_EXTENSION: &str = "sqlite";

#[derive(Clone)]
pub struct SqliteBackupService {
    db: SqliteDatabase,
    backup_dir: PathBuf,
}

impl SqliteBackupService {
    #[must_use]
    pub fn new(db: SqliteDatabase, backup_dir: impl Into<PathBuf>) -> Self {
        Self {
            db,
            backup_dir: backup_dir.into(),
        }
    }

    #[must_use]
    pub fn backup_directory(&self) -> &Path {
        &self.backup_dir
    }

    fn backup_path(&self, id: &str) -> Result<PathBuf, BackupError> {
        validate_id(id)?;
        Ok(self.backup_dir.join(format!("{id}.{BACKUP_EXTENSION}")))
    }

    fn next_id(&self, label: Option<&str>) -> String {
        let label: String = label
            .unwrap_or("manual")
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .take(24)
            .collect();
        let label = if label.is_empty() {
            "manual".to_owned()
        } else {
            label
        };
        let stamp = Utc::now().format("%Y%m%d-%H%M%S-%3f");
        let base = format!("habits-{stamp}-{label}");
        let mut id = base.clone();
        let mut suffix = 2;
        while self
            .backup_dir
            .join(format!("{id}.{BACKUP_EXTENSION}"))
            .exists()
        {
            id = format!("{base}-{suffix}");
            suffix += 1;
        }
        id
    }

    fn make_backup(&self, label: Option<&str>) -> Result<BackupInfo, BackupError> {
        if self.db.path().is_none() {
            return Err(BackupError::Unsupported);
        }
        fs::create_dir_all(&self.backup_dir)?;
        let id = self.next_id(label);
        let path = self.backup_dir.join(format!("{id}.{BACKUP_EXTENSION}"));

        let outcome = self.db.with_connection(|source| {
            // SQLite's online backup API gives a consistent copy even while
            // WAL is active. The copied journal mode is folded back into the
            // main file so the snapshot is one standalone `.sqlite` file.
            snapshot_to_file(source, &path).map_err(map_sqlite_error)
        });

        if let Err(error) = outcome {
            let _ = fs::remove_file(&path);
            for suffix in ["-wal", "-shm"] {
                let _ = fs::remove_file(with_suffix(&path, suffix));
            }
            return Err(BackupError::Database(error.to_string()));
        }
        if !verify_backup_file(&path) {
            let _ = fs::remove_file(&path);
            return Err(BackupError::Invalid(
                id,
                "new snapshot failed integrity or schema verification".to_owned(),
            ));
        }
        tracing::info!(backup = %id, "database snapshot created");
        backup_info(&path)
    }
}

impl BackupService for SqliteBackupService {
    fn create_backup(&self, label: Option<&str>) -> Result<BackupInfo, BackupError> {
        self.make_backup(label)
    }

    fn list_backups(&self) -> Result<Vec<BackupInfo>, BackupError> {
        if !self.backup_dir.exists() {
            return Ok(Vec::new());
        }
        let mut backups = Vec::new();
        for entry in fs::read_dir(&self.backup_dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|extension| extension.to_str()) != Some(BACKUP_EXTENSION) {
                continue;
            }
            if let Ok(info) = backup_info(&path)
                && validate_id(&info.id).is_ok()
            {
                backups.push(info);
            }
        }
        backups.sort_by(|a, b| {
            b.created_at
                .cmp(&a.created_at)
                .then_with(|| b.id.cmp(&a.id))
        });
        Ok(backups)
    }

    fn verify_backup(&self, id: &str) -> Result<bool, BackupError> {
        let path = self.backup_path(id)?;
        if !path.exists() {
            return Err(BackupError::NotFound(id.to_owned()));
        }
        Ok(verify_backup_file(&path))
    }

    fn delete_backup(&self, id: &str) -> Result<(), BackupError> {
        let path = self.backup_path(id)?;
        if !path.exists() {
            return Err(BackupError::NotFound(id.to_owned()));
        }
        fs::remove_file(&path)?;
        // Snapshots are standalone, but clean up stale sidecars just in case.
        for suffix in ["-wal", "-shm"] {
            let sidecar = with_suffix(&path, suffix);
            if sidecar.exists() {
                let _ = fs::remove_file(sidecar);
            }
        }
        tracing::info!(backup = %id, "database snapshot deleted");
        Ok(())
    }

    fn restore_backup(&self, id: &str) -> Result<RestoreOutcome, BackupError> {
        let candidate_path = self.backup_path(id)?;
        if !candidate_path.exists() {
            return Err(BackupError::NotFound(id.to_owned()));
        }
        if !verify_backup_file(&candidate_path) {
            return Err(BackupError::Invalid(
                id.to_owned(),
                "integrity or schema check failed".to_owned(),
            ));
        }
        self.restore_snapshot_file(&candidate_path, id)
    }
}

impl SqliteBackupService {
    /// Restores a verified standalone SQLite snapshot that lives at `source`.
    ///
    /// Used both by [`Self::restore_backup`] and by encrypted backups, which
    /// decrypt to a private staging file first. `id` names the snapshot in
    /// reports and staging file names.
    pub(crate) fn restore_snapshot_file(
        &self,
        candidate_path: &Path,
        id: &str,
    ) -> Result<RestoreOutcome, BackupError> {
        let Some(_) = self.db.path() else {
            return Err(BackupError::Unsupported);
        };

        let safety = self.make_backup(Some("pre-restore"))?;
        let candidate = backup_info(candidate_path).map(|mut info| {
            id.clone_into(&mut info.id);
            info
        })?;

        // Validate and upgrade a staging copy first: the live file is never
        // touched by a snapshot that cannot be migrated.
        let stamp = Utc::now().format("%Y%m%d-%H%M%S-%3f");
        let staging = self
            .backup_dir
            .join(format!(".restore-{stamp}-{}.tmp", std::process::id()));
        fs::copy(candidate_path, &staging)?;
        let staged = (|| -> Result<(), BackupError> {
            let mut conn = Connection::open(&staging)
                .map_err(|error| BackupError::Database(error.to_string()))?;
            conn.execute_batch("PRAGMA foreign_keys = ON;")
                .map_err(|error| BackupError::Database(error.to_string()))?;
            migrate(&mut conn).map_err(|error| BackupError::Database(error.to_string()))?;
            let report = integrity_report(&conn)
                .map_err(|error| BackupError::Database(error.to_string()))?;
            if !report.ok {
                return Err(BackupError::Invalid(
                    candidate.id.clone(),
                    report.messages.join("; "),
                ));
            }
            Ok(())
        })();
        if let Err(error) = staged {
            let _ = fs::remove_file(&staging);
            return Err(error);
        }

        let safety_path = safety.path.clone();
        let result = self.db.with_exclusive(|live| {
            let outcome = (|| -> Result<(), RepositoryError> {
                {
                    let conn = Connection::open(live).map_err(map_sqlite_error)?;
                    checkpoint_conn(&conn)?;
                }
                remove_sidecars(live)?;
                fs::copy(&staging, live).map_err(|error| {
                    RepositoryError::Storage(format!(
                        "cannot replace database with snapshot: {error}"
                    ))
                })?;
                let conn = Connection::open(live).map_err(map_sqlite_error)?;
                let report = integrity_report(&conn)?;
                if !report.ok {
                    return Err(RepositoryError::Integrity(report.messages.join("; ")));
                }
                // Snapshots are stored without WAL so they stay single files;
                // re-enable WAL on the live database immediately.
                let _mode: String = conn
                    .query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))
                    .map_err(map_sqlite_error)?;
                Ok(())
            })();

            if outcome.is_err() {
                tracing::error!("restore failed; rolling back from the safety snapshot");
                let _ = remove_sidecars(live);
                let _ = fs::copy(&safety_path, live);
            }
            outcome
        });
        let _ = fs::remove_file(&staging);

        result.map_err(|error| {
            BackupError::Database(format!(
                "restore failed: {error} (the pre-restore snapshot is at {})",
                safety.path.display()
            ))
        })?;
        tracing::info!(backup = %candidate.id, "database restored from snapshot");

        Ok(RestoreOutcome {
            restored: candidate,
            safety_backup: Some(safety),
        })
    }
}

/// Copies `source` into a standalone SQLite file at `destination` using
/// SQLite's online backup API, then folds the WAL journal back into the file.
pub(crate) fn snapshot_to_file(source: &Connection, destination: &Path) -> rusqlite::Result<()> {
    let mut target = Connection::open(destination)?;
    {
        let backup = rusqlite::backup::Backup::new(source, &mut target)?;
        backup.run_to_completion(128, Duration::from_millis(10), None)?;
    }
    target.execute_batch(
        "PRAGMA wal_checkpoint(TRUNCATE);
         PRAGMA journal_mode = DELETE;",
    )?;
    Ok(())
}

fn backup_info(path: &Path) -> Result<BackupInfo, BackupError> {
    let metadata = fs::metadata(path)?;
    let id = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .ok_or_else(|| {
            BackupError::Invalid(
                path.display().to_string(),
                "backup file name is not valid UTF-8".to_owned(),
            )
        })?
        .to_owned();
    let created_at = metadata
        .modified()
        .map_or_else(|_| Utc::now(), DateTime::<Utc>::from);
    Ok(BackupInfo {
        id,
        path: path.to_path_buf(),
        created_at,
        size_bytes: metadata.len(),
    })
}

/// Checks integrity and schema compatibility without modifying the file.
pub(crate) fn verify_backup_file(path: &Path) -> bool {
    let Ok(conn) = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) else {
        return false;
    };
    let integrity = conn.query_row("PRAGMA integrity_check", [], |row| row.get::<_, String>(0));
    let version = conn.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0));
    match (integrity, version) {
        (Ok(message), Ok(version)) => {
            message == "ok" && (1..=LATEST_SCHEMA_VERSION).contains(&version)
        }
        _ => false,
    }
}

fn validate_id(id: &str) -> Result<(), BackupError> {
    let valid = !id.is_empty()
        && id.len() <= 200
        && !id.starts_with('.')
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if valid {
        Ok(())
    } else {
        Err(BackupError::Invalid(
            id.to_owned(),
            "backup id may only contain ASCII letters, digits, '-' and '_'".to_owned(),
        ))
    }
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut value: OsString = path.as_os_str().to_os_string();
    value.push(suffix);
    PathBuf::from(value)
}

fn remove_sidecars(path: &Path) -> Result<(), RepositoryError> {
    for suffix in ["-wal", "-shm"] {
        let sidecar = with_suffix(path, suffix);
        match fs::remove_file(&sidecar) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(RepositoryError::Storage(format!(
                    "cannot remove {}: {error}",
                    sidecar.display()
                )));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use chrono::{NaiveDate, TimeZone, Utc};
    use habits_domain::habit::{Habit, HabitSchedule};
    use habits_domain::journal::JournalEntry;
    use habits_domain::ports::{HabitRepository, JournalRepository};
    use habits_domain::values::{HabitName, TargetAmount};
    use tempfile::tempdir;

    use super::*;
    use crate::repositories::SqliteRepositories;

    struct Fixture {
        _dir: tempfile::TempDir,
        db: SqliteDatabase,
        repos: SqliteRepositories,
        backups: SqliteBackupService,
    }

    fn fixture() -> Fixture {
        let dir = tempdir().unwrap();
        let db = SqliteDatabase::open(dir.path().join("habits.sqlite")).unwrap();
        let repos = SqliteRepositories::new(db.clone());
        let backups = SqliteBackupService::new(db.clone(), dir.path().join("backups"));
        Fixture {
            _dir: dir,
            db,
            repos,
            backups,
        }
    }

    fn habit(name: &str) -> Habit {
        Habit::new(
            HabitName::new(name).unwrap(),
            HabitSchedule::Daily,
            TargetAmount::one(),
            Utc.with_ymd_and_hms(2026, 1, 1, 12, 0, 0).unwrap(),
        )
        .unwrap()
    }

    fn active_habits(repos: &SqliteRepositories) -> Vec<String> {
        repos
            .habits
            .list(false)
            .unwrap()
            .into_iter()
            .map(|habit| habit.name.to_string())
            .collect()
    }

    #[test]
    fn restore_after_stats_and_optimize_works() {
        let fixture = fixture();
        fixture.repos.habits.upsert(&habit("Чтение")).unwrap();
        let backup = fixture.backups.create_backup(Some("manual")).unwrap();
        let _ = fixture.db.stats().unwrap();
        let _ = fixture.db.integrity_check().unwrap();
        fixture.db.optimize().unwrap();
        let _ = fixture.db.stats().unwrap();
        let _ = fixture.backups.list_backups().unwrap();
        let outcome = fixture.backups.restore_backup(&backup.id).unwrap();
        assert_eq!(outcome.restored.id, backup.id);
    }

    #[test]
    fn backup_and_restore_round_trip() {
        let fixture = fixture();
        let first = habit("Чтение");
        fixture.repos.habits.upsert(&first).unwrap();

        let backup = fixture.backups.create_backup(Some("test")).unwrap();
        assert!(backup.size_bytes > 0);
        assert!(fixture.backups.verify_backup(&backup.id).unwrap());
        assert_eq!(fixture.backups.list_backups().unwrap().len(), 1);

        fixture.repos.habits.upsert(&habit("Бег")).unwrap();
        assert_eq!(active_habits(&fixture.repos).len(), 2);

        let outcome = fixture.backups.restore_backup(&backup.id).unwrap();
        assert_eq!(outcome.restored.id, backup.id);
        assert!(outcome.safety_backup.is_some());
        assert_eq!(active_habits(&fixture.repos), vec!["Чтение"]);
        assert!(fixture.db.integrity_check().unwrap().ok);
    }

    #[test]
    fn corrupt_snapshot_is_rejected_without_touching_live_data() {
        let fixture = fixture();
        fixture.repos.habits.upsert(&habit("Чтение")).unwrap();
        fs::create_dir_all(fixture.backups.backup_directory()).unwrap();
        fs::write(
            fixture
                .backups
                .backup_directory()
                .join("habits-broken.sqlite"),
            b"this is not a database",
        )
        .unwrap();

        assert!(!fixture.backups.verify_backup("habits-broken").unwrap());
        let error = fixture.backups.restore_backup("habits-broken").unwrap_err();
        assert!(matches!(error, BackupError::Invalid(..)));
        assert_eq!(active_habits(&fixture.repos), vec!["Чтение"]);
    }

    #[test]
    fn unknown_and_unsafe_ids_are_rejected() {
        let fixture = fixture();
        assert!(matches!(
            fixture.backups.verify_backup("missing"),
            Err(BackupError::NotFound(_))
        ));
        assert!(matches!(
            fixture.backups.verify_backup("../escape"),
            Err(BackupError::Invalid(..))
        ));
    }

    #[test]
    fn in_memory_databases_cannot_be_backed_up() {
        let db = SqliteDatabase::open_in_memory().unwrap();
        let dir = tempdir().unwrap();
        let backups = SqliteBackupService::new(db, dir.path());
        assert!(matches!(
            backups.create_backup(None),
            Err(BackupError::Unsupported)
        ));
    }

    #[test]
    fn snapshot_is_a_single_standalone_file() {
        let fixture = fixture();
        fixture.repos.habits.upsert(&habit("Чтение")).unwrap();
        let backup = fixture.backups.create_backup(Some("standalone")).unwrap();

        let sidecars: Vec<_> = fs::read_dir(fixture.backups.backup_directory())
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.ends_with("-wal") || name.ends_with("-shm"))
            .collect();
        assert!(
            sidecars.is_empty(),
            "backup left WAL sidecars: {sidecars:?}"
        );

        // Copy only the main file elsewhere and read it without any sidecar.
        let copy_dir = tempdir().unwrap();
        let copied = copy_dir.path().join("copy.sqlite");
        fs::copy(&backup.path, &copied).unwrap();
        let conn = Connection::open_with_flags(
            &copied,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .unwrap();
        let count: i64 = conn
            .query_row("SELECT count(*) FROM habits", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 1);
        let mode: String = conn
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))
            .unwrap();
        assert_eq!(mode.to_lowercase(), "delete");
    }

    #[test]
    fn listing_ignores_unrelated_files() {
        let fixture = fixture();
        fs::create_dir_all(fixture.backups.backup_directory()).unwrap();
        fs::write(fixture.backups.backup_directory().join("notes.txt"), "hi").unwrap();
        assert_eq!(fixture.backups.list_backups().unwrap().len(), 0);
    }

    #[test]
    fn backups_can_be_deleted_and_missing_ones_report_not_found() {
        let fixture = fixture();
        let info = fixture.backups.create_backup(Some("temp")).unwrap();
        let path = fixture
            .backups
            .backup_directory()
            .join(format!("{}.sqlite", info.id));
        assert!(path.exists());
        fixture.backups.delete_backup(&info.id).unwrap();
        assert!(!path.exists());
        assert!(matches!(
            fixture.backups.delete_backup(&info.id),
            Err(BackupError::NotFound(_))
        ));
        assert!(fixture.backups.delete_backup("../escape").is_err());
    }

    #[test]
    fn journal_entries_survive_restore() {
        let fixture = fixture();

        let date = NaiveDate::from_ymd_opt(2026, 2, 1).unwrap();
        let now = Utc.with_ymd_and_hms(2026, 2, 1, 20, 0, 0).unwrap();
        let entry = JournalEntry::new(date, "", "Первый текст", None, &[], now).unwrap();
        fixture.repos.journal.upsert(&entry).unwrap();
        let backup = fixture.backups.create_backup(Some("journal")).unwrap();

        let mut changed = entry.clone();
        changed
            .edit("", "Изменённый текст", None, &[], now)
            .unwrap();
        fixture.repos.journal.upsert(&changed).unwrap();
        fixture.backups.restore_backup(&backup.id).unwrap();

        let restored = fixture.repos.journal.find_by_date(date).unwrap().unwrap();
        assert_eq!(restored.content, "Первый текст");
    }
}
