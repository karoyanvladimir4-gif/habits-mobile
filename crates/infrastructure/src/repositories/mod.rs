//! SQLite implementations of the domain repository ports.
//!
//! Every adapter owns a clone of [`SqliteDatabase`]; clones share the same
//! file path (or in-memory connection) and coordination lock.

mod habit_entries;
mod habits;
mod journal;
mod notifications;
mod settings;
mod sleep;
mod time_entries;

pub use habit_entries::SqliteHabitEntryRepository;
pub use habits::SqliteHabitRepository;
pub use journal::SqliteJournalRepository;
pub use notifications::SqliteNotificationRepository;
pub use settings::SqliteSettingsRepository;
pub use sleep::SqliteSleepRepository;
pub use time_entries::SqliteTimeEntryRepository;

use crate::db::SqliteDatabase;

/// Convenience bundle used by the composition root and integration tests.
#[derive(Clone)]
pub struct SqliteRepositories {
    pub habits: SqliteHabitRepository,
    pub habit_entries: SqliteHabitEntryRepository,
    pub sleep: SqliteSleepRepository,
    pub time_entries: SqliteTimeEntryRepository,
    pub journal: SqliteJournalRepository,
    pub settings: SqliteSettingsRepository,
    pub notifications: SqliteNotificationRepository,
}

impl SqliteRepositories {
    #[must_use]
    pub fn new(db: SqliteDatabase) -> Self {
        Self {
            habits: SqliteHabitRepository::new(db.clone()),
            habit_entries: SqliteHabitEntryRepository::new(db.clone()),
            sleep: SqliteSleepRepository::new(db.clone()),
            time_entries: SqliteTimeEntryRepository::new(db.clone()),
            journal: SqliteJournalRepository::new(db.clone()),
            settings: SqliteSettingsRepository::new(db.clone()),
            notifications: SqliteNotificationRepository::new(db),
        }
    }
}
