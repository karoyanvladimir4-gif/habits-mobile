//! Composition root: wires SQLite adapters into application services.
//!
//! This is the only place where the presentation layer knows concrete
//! infrastructure types. Everything downstream receives trait objects.

use std::env;
use std::path::PathBuf;
use std::sync::Arc;

use habits_application::{
    AppError, AppRepositories, CalendarService, HabitService, InsightsService, JournalService,
    ReadRepositories, ReminderService, ReportService, SearchService, SettingsService, SleepService,
    TimeTrackingService,
};
use habits_domain::ports::Clock;
use habits_infrastructure::{
    FileReportWriter, SqliteDatabase, SqliteRepositories, SqliteUnitOfWork, SystemClock,
};

#[cfg(target_os = "android")]
mod android_paths {
    use std::path::PathBuf;
    use std::sync::OnceLock;

    static DATA_DIR: OnceLock<PathBuf> = OnceLock::new();
    static EXPORTS_DIR: OnceLock<PathBuf> = OnceLock::new();

    /// Remembers the app-private storage directory and the user-visible
    /// exports directory reported by `AndroidApp` at process start.
    pub fn configure(data_dir: PathBuf, exports_dir: PathBuf) {
        let _ = DATA_DIR.set(data_dir);
        let _ = EXPORTS_DIR.set(exports_dir);
    }

    pub fn data_dir() -> Option<PathBuf> {
        DATA_DIR.get().cloned()
    }

    pub fn exports_dir() -> Option<PathBuf> {
        EXPORTS_DIR.get().cloned()
    }
}

#[derive(Clone)]
pub struct AppServices {
    /// Private application storage: SQLite database, backups, settings.
    pub data_dir: PathBuf,
    /// Where generated reports and exports are written. On Android this is
    /// the app's external files folder (visible over USB / file managers),
    /// so the user can actually get to the exported files.
    pub exports_dir: PathBuf,
    pub db: SqliteDatabase,
    pub repos: AppRepositories,
    pub clock: Arc<dyn Clock>,
    pub habits: HabitService,
    pub sleep: SleepService,
    pub time: TimeTrackingService,
    pub journal: JournalService,
    pub settings: SettingsService,
    pub calendar: CalendarService,
    pub insights: InsightsService,
    pub reports: ReportService,
    pub reminders: ReminderService,
    pub search: SearchService,
}

/// Directory for the database and its backups.
///
/// * Android: the app-private files directory received from `AndroidApp`
///   (see [`configure_android_storage`]).
/// * Desktop preview / tests: `HABITS_DATA_DIR`, otherwise `%APPDATA%\HabitsMobile`
///   on Windows or `~/.local/share/habits-mobile` elsewhere.
#[must_use]
pub fn default_data_dir() -> PathBuf {
    // Portable/dev mode: `HABITS_DATA_DIR=...`.
    if let Some(custom) = env::var_os("HABITS_DATA_DIR") {
        return PathBuf::from(custom);
    }
    #[cfg(target_os = "android")]
    if let Some(dir) = android_paths::data_dir() {
        return dir;
    }
    if let Some(appdata) = env::var_os("APPDATA") {
        return PathBuf::from(appdata).join("HabitsMobile");
    }
    if let Some(xdg) = env::var_os("XDG_DATA_HOME") {
        return PathBuf::from(xdg).join("habits-mobile");
    }
    if let Some(home) = env::var_os("HOME") {
        return PathBuf::from(home).join(".local/share/habits-mobile");
    }
    PathBuf::from("habits-mobile-data")
}

/// Must be called once from `android_main` before any service is built.
#[cfg(target_os = "android")]
pub fn configure_android_storage(data_dir: PathBuf, exports_dir: PathBuf) {
    tracing::info!(data = %data_dir.display(), exports = %exports_dir.display(), "android storage");
    android_paths::configure(data_dir, exports_dir);
}

fn exports_dir(data_dir: &std::path::Path) -> PathBuf {
    #[cfg(target_os = "android")]
    if let Some(dir) = android_paths::exports_dir() {
        return dir;
    }
    data_dir.to_path_buf()
}

pub fn build_services(data_dir: PathBuf) -> Result<AppServices, AppError> {
    let exports_dir = exports_dir(&data_dir);
    let (db, recovered_from) = SqliteDatabase::open_with_recovery(
        data_dir.join("habits.sqlite"),
        data_dir.join("backups"),
    )?;
    if let Some(quarantined) = recovered_from {
        tracing::warn!(corrupt = %quarantined.display(), "database was recovered from a backup snapshot");
    }
    let sqlite = SqliteRepositories::new(db.clone());

    let repos = AppRepositories::new(
        Arc::new(sqlite.habits.clone()),
        Arc::new(sqlite.habit_entries.clone()),
        Arc::new(sqlite.sleep.clone()),
        Arc::new(sqlite.time_entries.clone()),
        Arc::new(sqlite.journal.clone()),
        Arc::new(sqlite.settings.clone()),
        Arc::new(sqlite.notifications.clone()),
    )
    .with_unit_of_work(Arc::new(SqliteUnitOfWork::new(db.clone())));
    let reads: ReadRepositories = repos.reads();
    let clock: Arc<dyn Clock> = Arc::new(SystemClock);

    let habits = HabitService::new(
        Arc::clone(&repos.habits),
        Arc::clone(&repos.habit_entries),
        clock.clone(),
    )
    .with_settings(Arc::clone(&repos.settings));
    let sleep = SleepService::new(Arc::clone(&repos.sleep));
    let time = TimeTrackingService::new(Arc::clone(&repos.time_entries), clock.clone());
    let journal = JournalService::new(Arc::clone(&repos.journal), clock.clone());
    let settings = SettingsService::new(Arc::clone(&repos.settings));
    let calendar = CalendarService::new(reads.clone()).with_clock(clock.clone());
    let search = SearchService::new(reads.clone(), clock.clone());
    let insights = InsightsService::new(reads, clock.clone());
    let reports = ReportService::new(insights.clone(), Arc::new(FileReportWriter));
    let reminders = ReminderService::new(
        Arc::clone(&repos.habits),
        Arc::clone(&repos.habit_entries),
        Arc::clone(&repos.settings),
        Arc::clone(&repos.notifications),
        clock.clone(),
    );

    Ok(AppServices {
        data_dir,
        exports_dir,
        db,
        repos,
        clock,
        habits,
        sleep,
        time,
        journal,
        settings,
        calendar,
        insights,
        reports,
        reminders,
        search,
    })
}
