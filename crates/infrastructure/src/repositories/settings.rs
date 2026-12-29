use habits_domain::RepositoryError;
use habits_domain::ports::{RepoResult, SettingsRepository};
use habits_domain::settings::AppSettings;
use rusqlite::{OptionalExtension, params};

use crate::db::SqliteDatabase;
use crate::error::map_sqlite_error;

const SETTINGS_KEY: &str = "app_settings";
/// Copy of a settings blob that could not be read as JSON, kept for support.
const CORRUPT_BACKUP_KEY: &str = "app_settings_corrupt";

#[derive(Clone)]
pub struct SqliteSettingsRepository {
    db: SqliteDatabase,
}

impl SqliteSettingsRepository {
    #[must_use]
    pub const fn new(db: SqliteDatabase) -> Self {
        Self { db }
    }
}

impl SettingsRepository for SqliteSettingsRepository {
    /// Loads preferences defensively:
    /// * missing row → defaults;
    /// * valid JSON with broken or out-of-range fields → repaired field by
    ///   field, repaired blob is saved back;
    /// * unreadable JSON → defaults, raw blob preserved under
    ///   `app_settings_corrupt` so nothing is silently lost.
    fn load(&self) -> RepoResult<AppSettings> {
        self.db.with_connection(|conn| {
            let value: Option<String> = conn
                .query_row(
                    "SELECT value FROM settings WHERE key = ?1",
                    params![SETTINGS_KEY],
                    |row| row.get(0),
                )
                .optional()
                .map_err(map_sqlite_error)?;
            let Some(json) = value else {
                return Ok(AppSettings::default());
            };
            // Fast path: a clean, current blob needs no repair and no write.
            if let Ok(settings) = serde_json::from_str::<AppSettings>(&json) {
                let mut normalized = settings.clone();
                normalized.normalize();
                if normalized == settings && settings.validate().is_ok() {
                    return Ok(settings);
                }
                let repaired = serde_json::to_string(&normalized).map_err(|error| {
                    RepositoryError::Storage(format!("cannot serialise settings: {error}"))
                })?;
                conn.execute(
                    "INSERT INTO settings (key, value) VALUES (?1, ?2)
                     ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                    params![SETTINGS_KEY, repaired],
                )
                .map_err(map_sqlite_error)?;
                return Ok(normalized);
            }
            // Slow path: salvage every field that still parses.
            if serde_json::from_str::<serde_json::Value>(&json).is_err() {
                conn.execute(
                    "INSERT OR IGNORE INTO settings (key, value) VALUES (?1, ?2)",
                    params![CORRUPT_BACKUP_KEY, json],
                )
                .map_err(map_sqlite_error)?;
                return Ok(AppSettings::default());
            }
            let (mut settings, _repaired) = AppSettings::from_json_lenient(&json);
            settings.normalize();
            let repaired_json = serde_json::to_string(&settings).map_err(|error| {
                RepositoryError::Storage(format!("cannot serialise settings: {error}"))
            })?;
            conn.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![SETTINGS_KEY, repaired_json],
            )
            .map_err(map_sqlite_error)?;
            Ok(settings)
        })
    }

    fn save(&self, settings: &AppSettings) -> RepoResult<()> {
        let json = serde_json::to_string(settings).map_err(|error| {
            RepositoryError::Storage(format!("cannot serialise settings: {error}"))
        })?;
        self.db.with_connection(|conn| {
            conn.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![SETTINGS_KEY, json],
            )
            .map_err(map_sqlite_error)?;
            Ok(())
        })
    }
}
