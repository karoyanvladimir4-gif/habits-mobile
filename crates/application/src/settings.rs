//! User preferences.

use std::sync::Arc;

use habits_domain::ports::SettingsRepository;
use habits_domain::settings::AppSettings;

use crate::error::AppResult;

#[derive(Clone)]
pub struct SettingsService {
    settings: Arc<dyn SettingsRepository>,
}

impl SettingsService {
    #[must_use]
    pub fn new(settings: Arc<dyn SettingsRepository>) -> Self {
        Self { settings }
    }

    /// Loads settings and repairs them (missing lists, legacy layout migration,
    /// out-of-range values) so callers always receive a valid snapshot.
    pub fn load(&self) -> AppResult<AppSettings> {
        let mut settings = self.settings.load()?;
        settings.normalize();
        Ok(settings)
    }

    /// Normalizes, validates and stores the settings. The normalized snapshot
    /// is what callers should cache afterwards.
    pub fn save(&self, settings: &AppSettings) -> AppResult<AppSettings> {
        // Validate first so invalid input is reported instead of silently
        // repaired; then store the normalized snapshot.
        settings.validate()?;
        let mut normalized = settings.clone();
        normalized.normalize();
        normalized.validate()?;
        self.settings.save(&normalized)?;
        Ok(normalized)
    }

    pub fn set_backup_directory(&self, directory: Option<String>) -> AppResult<AppSettings> {
        let mut settings = self.load()?;
        settings.backup_directory = directory;
        self.save(&settings)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use habits_domain::days::DayOfWeek;
    use habits_domain::settings::{HOME_CARDS, SETTINGS_VERSION};

    use super::*;
    use crate::test_support::FakeSettingsRepository;

    #[test]
    fn settings_round_trip_and_validate() {
        let repo = Arc::new(FakeSettingsRepository::default());
        let service = SettingsService::new(repo);
        assert_eq!(service.load().unwrap(), AppSettings::default());

        let settings = AppSettings {
            week_starts_on: DayOfWeek::Sunday,
            notifications_enabled: false,
            daily_reminder_time: None,
            backup_directory: Some("backups".to_owned()),
            ..AppSettings::default()
        };
        let stored = service.save(&settings).unwrap();
        assert_eq!(stored, settings);
        assert_eq!(service.load().unwrap(), stored);

        let too_long = AppSettings {
            backup_directory: Some("x".repeat(501)),
            ..AppSettings::default()
        };
        assert!(service.save(&too_long).is_err());
    }

    #[test]
    fn backup_directory_can_be_updated_independently() {
        let service = SettingsService::new(Arc::new(FakeSettingsRepository::default()));
        let updated = service
            .set_backup_directory(Some("D:/Backups".to_owned()))
            .unwrap();
        assert_eq!(updated.backup_directory.as_deref(), Some("D:/Backups"));
        assert_eq!(
            service.load().unwrap().backup_directory.as_deref(),
            Some("D:/Backups")
        );
    }

    #[test]
    fn legacy_settings_are_migrated_on_load() {
        let repo = Arc::new(FakeSettingsRepository::default());
        *repo.settings.lock().unwrap() = AppSettings {
            settings_version: 1,
            daily_reminder_time: Some(chrono::NaiveTime::from_hms_opt(21, 0, 0).unwrap()),
            today_blocks: vec![
                "time".into(),
                "habits".into(),
                "balance".into(),
                "sleep".into(),
                "journal".into(),
            ],
            ..AppSettings::default()
        };
        let service = SettingsService::new(repo.clone());
        let loaded = service.load().unwrap();
        assert_eq!(loaded.settings_version, SETTINGS_VERSION);
        assert_eq!(loaded.home_cards.len(), HOME_CARDS.len());
        assert_eq!(loaded.home_cards[0].id, "time");
        assert_eq!(
            loaded.notifications.habit_reminders.time,
            chrono::NaiveTime::from_hms_opt(21, 0, 0)
        );
        // Saving persists the migrated snapshot.
        let saved = service.save(&loaded).unwrap();
        assert_eq!(saved.settings_version, SETTINGS_VERSION);
        assert_eq!(
            repo.settings.lock().unwrap().settings_version,
            SETTINGS_VERSION
        );
    }
}
