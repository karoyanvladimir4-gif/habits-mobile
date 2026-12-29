//! Output ports owned by the application layer and implemented by adapters.

use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use thiserror::Error;

use crate::error::AppResult;

/// Metadata of a database snapshot on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupInfo {
    /// Stable identifier (the file stem).
    pub id: String,
    pub path: PathBuf,
    pub created_at: DateTime<Utc>,
    pub size_bytes: u64,
}

/// Result of a successful restore.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoreOutcome {
    pub restored: BackupInfo,
    /// Snapshot of the database taken right before the restore.
    pub safety_backup: Option<BackupInfo>,
}

#[derive(Debug, Error)]
pub enum BackupError {
    #[error("backups are unavailable for in-memory databases")]
    Unsupported,

    #[error("backup {0} was not found")]
    NotFound(String),

    #[error("backup {0} is invalid: {1}")]
    Invalid(String, String),

    #[error("backup I/O failed: {0}")]
    Io(#[from] std::io::Error),

    #[error("backup database operation failed: {0}")]
    Database(String),
}

/// Creates, verifies and restores database snapshots.
pub trait BackupService: Send + Sync {
    fn create_backup(&self, label: Option<&str>) -> Result<BackupInfo, BackupError>;
    fn list_backups(&self) -> Result<Vec<BackupInfo>, BackupError>;
    /// Integrity and schema compatibility check without modifying anything.
    fn verify_backup(&self, id: &str) -> Result<bool, BackupError>;
    fn restore_backup(&self, id: &str) -> Result<RestoreOutcome, BackupError>;
    /// Removes one snapshot file. Returns `NotFound` when it does not exist.
    fn delete_backup(&self, id: &str) -> Result<(), BackupError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportFormat {
    Markdown,
    Json,
    Csv,
    Html,
}

impl ReportFormat {
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Markdown => "md",
            Self::Json => "json",
            Self::Csv => "csv",
            Self::Html => "html",
        }
    }
}

/// Writes an exported report to the user's filesystem.
pub trait ReportWriter: Send + Sync {
    fn write(
        &self,
        directory: &Path,
        file_stem: &str,
        format: ReportFormat,
        content: &str,
    ) -> Result<PathBuf, std::io::Error>;
}

/// Runs several repository operations as one atomic unit of work.
///
/// SQLite implements this with a single transaction: all repository calls on
/// the same thread join it and a failure rolls everything back. Tests and
/// adapters without transactions can use [`PassThroughUnitOfWork`].
pub trait UnitOfWork: Send + Sync {
    fn run(&self, operation: &mut dyn FnMut() -> AppResult<()>) -> AppResult<()>;
}

/// Default unit of work for adapters without transactional storage.
#[derive(Debug, Default, Clone, Copy)]
pub struct PassThroughUnitOfWork;

impl UnitOfWork for PassThroughUnitOfWork {
    fn run(&self, operation: &mut dyn FnMut() -> AppResult<()>) -> AppResult<()> {
        operation()
    }
}
