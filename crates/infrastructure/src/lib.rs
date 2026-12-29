//! Infrastructure layer.
//!
//! Adapters for the ports declared by the domain and application layers:
//! SQLite repositories, transactional migrations, backup/restore, the system
//! clock and report file export. Nothing here leaks into inner layers.

pub mod backup;
pub mod clock;
mod codec;
pub mod db;
pub mod encrypted_backup;
mod error;
mod migrations;
pub mod report_writer;
pub mod repositories;
mod safety;
mod transaction;

pub use backup::SqliteBackupService;
pub use clock::{FixedClock, SystemClock};
pub use db::{DatabaseStats, IntegrityReport, SqliteDatabase};
pub use encrypted_backup::{
    ENCRYPTED_EXTENSION, EncryptedBackupError, EncryptedBackupService, MIN_PASSPHRASE_CHARS,
    list_encrypted_backups,
};
pub use report_writer::FileReportWriter;
pub use repositories::SqliteRepositories;
pub use transaction::SqliteUnitOfWork;
