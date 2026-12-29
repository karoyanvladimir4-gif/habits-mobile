//! Application layer: use cases orchestrating domain ports.
//!
//! Services depend only on traits declared in `habits-domain` (repositories,
//! clock) or in [`ports`] (backup, report export). Infrastructure adapters are
//! injected from the composition root in the presentation crate.

mod aggregate;
pub mod backup;
pub mod calendar;
pub mod copy;
pub mod data_export;
pub mod diagnostics;
pub mod error;
pub mod habits;
pub mod insights;
pub mod journal;
pub mod ports;
pub mod reminders;
pub mod reports;
pub mod repositories;
pub mod search;
pub mod settings;
pub mod sleep;
pub mod templates;
#[cfg(test)]
pub(crate) mod test_support;
pub mod time_tracking;

pub use backup::BackupUseCase;
pub use calendar::{CalendarDay, CalendarHabit, CalendarMonth, CalendarService, DayHabitStatus};
pub use data_export::{ImportSummary, export_json, import_habits_csv, import_json};
pub use diagnostics::{DiagnosticsCounts, DiagnosticsInput, render_report as render_diagnostics};
pub use error::{AppError, AppResult};
pub use habits::{DifficultySuggestion, HabitOverview, HabitService, NewHabit, TodayHabit};
pub use insights::{
    ActivityDay, DailyProductivity, DaySnapshot, InsightsOverview, InsightsService, MissedHabit,
    OverallProductivity, TimeOfDayInsight,
};
pub use journal::JournalService;
pub use ports::{
    BackupError, BackupInfo, BackupService, ReportFormat, ReportWriter, RestoreOutcome,
};
pub use reminders::ReminderService;
pub use reports::{Report, ReportService};
pub use repositories::{AppRepositories, ReadRepositories};
pub use search::{SearchHit, SearchKind, SearchResults, SearchService};
pub use settings::SettingsService;
pub use sleep::{LogSleep, SleepService};
pub use templates::{HabitSet, HabitTemplate, habit_sets, templates};
pub use time_tracking::TimeTrackingService;
