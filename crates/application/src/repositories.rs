//! Repository bundles used for dependency injection.
//!
//! Adapters are injected as trait objects from the composition root; services
//! then take only the ports they actually need.

use std::sync::Arc;

use habits_domain::ports::{
    HabitEntryRepository, HabitRepository, JournalRepository, NotificationRepository,
    SettingsRepository, SleepRepository, TimeEntryRepository,
};

use crate::error::AppResult;
use crate::ports::{PassThroughUnitOfWork, UnitOfWork};

/// Everything the application can talk to.
#[derive(Clone)]
pub struct AppRepositories {
    pub habits: Arc<dyn HabitRepository>,
    pub habit_entries: Arc<dyn HabitEntryRepository>,
    pub sleep: Arc<dyn SleepRepository>,
    pub time_entries: Arc<dyn TimeEntryRepository>,
    pub journal: Arc<dyn JournalRepository>,
    pub settings: Arc<dyn SettingsRepository>,
    pub notifications: Arc<dyn NotificationRepository>,
    /// Atomic multi-repository operations (no-op unless a transactional adapter
    /// is attached with [`AppRepositories::with_unit_of_work`]).
    pub unit_of_work: Arc<dyn UnitOfWork>,
}

impl AppRepositories {
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        habits: Arc<dyn HabitRepository>,
        habit_entries: Arc<dyn HabitEntryRepository>,
        sleep: Arc<dyn SleepRepository>,
        time_entries: Arc<dyn TimeEntryRepository>,
        journal: Arc<dyn JournalRepository>,
        settings: Arc<dyn SettingsRepository>,
        notifications: Arc<dyn NotificationRepository>,
    ) -> Self {
        Self {
            habits,
            habit_entries,
            sleep,
            time_entries,
            journal,
            settings,
            notifications,
            unit_of_work: Arc::new(PassThroughUnitOfWork),
        }
    }

    /// Attaches a transactional unit of work (the SQLite composition root does).
    #[must_use]
    pub fn with_unit_of_work(mut self, unit_of_work: Arc<dyn UnitOfWork>) -> Self {
        self.unit_of_work = unit_of_work;
        self
    }

    /// Runs `operation` atomically. Repository calls made synchronously inside
    /// the closure join the same transaction.
    pub fn atomically(&self, mut operation: impl FnMut() -> AppResult<()>) -> AppResult<()> {
        self.unit_of_work.run(&mut operation)
    }

    /// The read-only subset used by calendar and insight projections.
    #[must_use]
    pub fn reads(&self) -> ReadRepositories {
        ReadRepositories {
            habits: Arc::clone(&self.habits),
            habit_entries: Arc::clone(&self.habit_entries),
            sleep: Arc::clone(&self.sleep),
            time_entries: Arc::clone(&self.time_entries),
            journal: Arc::clone(&self.journal),
            settings: Some(Arc::clone(&self.settings)),
        }
    }
}

#[derive(Clone)]
pub struct ReadRepositories {
    pub habits: Arc<dyn HabitRepository>,
    pub habit_entries: Arc<dyn HabitEntryRepository>,
    pub sleep: Arc<dyn SleepRepository>,
    pub time_entries: Arc<dyn TimeEntryRepository>,
    pub journal: Arc<dyn JournalRepository>,
    /// Optional settings source used for the global pause in projections.
    pub settings: Option<Arc<dyn SettingsRepository>>,
}

impl ReadRepositories {
    #[must_use]
    pub fn new(
        habits: Arc<dyn HabitRepository>,
        habit_entries: Arc<dyn HabitEntryRepository>,
        sleep: Arc<dyn SleepRepository>,
        time_entries: Arc<dyn TimeEntryRepository>,
        journal: Arc<dyn JournalRepository>,
    ) -> Self {
        Self {
            habits,
            habit_entries,
            sleep,
            time_entries,
            journal,
            settings: None,
        }
    }

    #[must_use]
    pub fn with_settings(mut self, settings: Arc<dyn SettingsRepository>) -> Self {
        self.settings = Some(settings);
        self
    }
}
