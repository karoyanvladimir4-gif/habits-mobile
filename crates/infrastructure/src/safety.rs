//! Crash- and corruption-safety helpers around schema upgrades.
//!
//! * Before applying pending migrations to an existing database, a verified
//!   snapshot of the old schema is stored in `<db dir>/backups`.
//! * If the main database file cannot be opened because it is corrupt, the
//!   newest verified snapshot is restored automatically and the damaged file
//!   is kept aside for inspection.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use chrono::Utc;
use habits_domain::RepositoryError;
use rusqlite::Connection;

use crate::backup::{snapshot_to_file, verify_backup_file};
use crate::migrations::LATEST_SCHEMA_VERSION;

const PRE_MIGRATION_PREFIX: &str = "habits-premigrate-";
const PRE_MIGRATION_KEEP: usize = 3;

fn storage(message: impl Into<String>) -> RepositoryError {
    RepositoryError::Storage(message.into())
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut value: OsString = path.as_os_str().to_os_string();
    value.push(suffix);
    PathBuf::from(value)
}

fn backup_directory(db_path: &Path) -> PathBuf {
    db_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .join("backups")
}

/// Saves a standalone snapshot of `conn` before a schema migration changes the
/// file. Fails (and therefore blocks the migration) if the snapshot cannot be
/// written or does not pass the integrity and schema check.
pub(crate) fn snapshot_before_migration(
    conn: &Connection,
    db_path: &Path,
    from_version: i64,
) -> Result<(), RepositoryError> {
    let directory = backup_directory(db_path);
    fs::create_dir_all(&directory).map_err(|error| {
        storage(format!(
            "cannot create backup directory {}: {error}",
            directory.display()
        ))
    })?;
    let stamp = Utc::now().format("%Y%m%d-%H%M%S-%3f");
    let name = format!("{PRE_MIGRATION_PREFIX}v{from_version}-{stamp}.sqlite");
    let target = directory.join(&name);
    if let Err(error) = snapshot_to_file(conn, &target) {
        let _ = fs::remove_file(&target);
        return Err(storage(format!(
            "cannot create pre-migration backup before upgrading schema v{from_version}: {error}"
        )));
    }
    if !verify_backup_file(&target) {
        let _ = fs::remove_file(&target);
        return Err(storage(format!(
            "pre-migration backup {name} failed verification; migration aborted"
        )));
    }
    rotate_pre_migration_backups(&directory);
    tracing::info!(backup = %name, "pre-migration database snapshot created");
    Ok(())
}

fn rotate_pre_migration_backups(directory: &Path) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    let mut snapshots: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension().and_then(|extension| extension.to_str()) == Some("sqlite")
                && path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with(PRE_MIGRATION_PREFIX))
        })
        .collect();
    // Names carry a UTC timestamp, so reverse name order is newest first.
    snapshots.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
    for old in snapshots.into_iter().skip(PRE_MIGRATION_KEEP) {
        let _ = fs::remove_file(old);
    }
}

/// Whether the database file advertises a schema version newer than this build.
/// Such a file must never be replaced by an older snapshot automatically.
pub(crate) fn schema_is_newer(db_path: &Path) -> bool {
    let Ok(conn) = Connection::open_with_flags(
        db_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) else {
        return false;
    };
    conn.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
        .is_ok_and(|version| version > LATEST_SCHEMA_VERSION)
}

/// Copies the newest verified snapshot over a corrupt main database, moving
/// the damaged file (and its WAL sidecars) aside as `*.corrupt-<timestamp>`.
/// Returns the quarantine path, or `None` when no usable snapshot exists.
pub(crate) fn recover_corrupt_database(
    db_path: &Path,
    backup_dir: &Path,
) -> Result<Option<PathBuf>, RepositoryError> {
    if !backup_dir.is_dir() {
        return Ok(None);
    }
    let mut candidates: Vec<(SystemTime, PathBuf)> = fs::read_dir(backup_dir)
        .map_err(|error| storage(format!("cannot read backup directory: {error}")))?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path.extension().and_then(|extension| extension.to_str()) == Some("sqlite")
        })
        .filter_map(|path| {
            let modified = fs::metadata(&path).and_then(|meta| meta.modified()).ok()?;
            Some((modified, path))
        })
        .collect();
    candidates.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));

    let stamp = Utc::now().format("%Y%m%d-%H%M%S");
    let quarantined = with_suffix(db_path, &format!(".corrupt-{stamp}"));
    fs::rename(db_path, &quarantined).map_err(|error| {
        storage(format!(
            "cannot quarantine corrupt database {}: {error}",
            db_path.display()
        ))
    })?;
    for suffix in ["-wal", "-shm"] {
        let sidecar = with_suffix(db_path, suffix);
        if sidecar.exists() {
            let _ = fs::rename(&sidecar, with_suffix(&quarantined, suffix));
        }
    }

    for (_, candidate) in &candidates {
        if !verify_backup_file(candidate) {
            continue;
        }
        let _ = fs::remove_file(db_path);
        if fs::copy(candidate, db_path).is_ok() {
            tracing::warn!(
                snapshot = %candidate.display(),
                "restored database from snapshot after corruption"
            );
            return Ok(Some(quarantined));
        }
    }

    // No usable snapshot: put the original files back so nothing is lost.
    let _ = fs::rename(&quarantined, db_path);
    for suffix in ["-wal", "-shm"] {
        let sidecar = with_suffix(&quarantined, suffix);
        if sidecar.exists() {
            let _ = fs::rename(&sidecar, with_suffix(db_path, suffix));
        }
    }
    Ok(None)
}
