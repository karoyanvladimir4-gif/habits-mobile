//! Backup use case: a thin application facade over the backup port.

use std::sync::Arc;

use crate::error::{AppError, AppResult};
use crate::ports::{BackupInfo, BackupService, RestoreOutcome};

#[derive(Clone)]
pub struct BackupUseCase {
    backups: Arc<dyn BackupService>,
}

impl BackupUseCase {
    #[must_use]
    pub fn new(backups: Arc<dyn BackupService>) -> Self {
        Self { backups }
    }

    pub fn create(&self, label: Option<&str>) -> AppResult<BackupInfo> {
        self.backups.create_backup(label).map_err(AppError::from)
    }

    pub fn list(&self) -> AppResult<Vec<BackupInfo>> {
        self.backups.list_backups().map_err(AppError::from)
    }

    pub fn verify(&self, id: &str) -> AppResult<bool> {
        self.backups.verify_backup(id).map_err(AppError::from)
    }

    pub fn restore(&self, id: &str) -> AppResult<RestoreOutcome> {
        self.backups.restore_backup(id).map_err(AppError::from)
    }

    pub fn delete(&self, id: &str) -> AppResult<()> {
        self.backups.delete_backup(id).map_err(AppError::from)
    }
}
