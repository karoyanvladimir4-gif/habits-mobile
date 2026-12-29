//! Ports implemented by infrastructure adapters.
//!
//! Every trait is object safe (`Send + Sync`, no generics) so that the
//! application layer can depend on `Arc<dyn Trait>` and tests can substitute
//! in-memory fakes without touching production code.

use chrono::{DateTime, NaiveDate, Utc};

use crate::error::RepositoryError;
use crate::habit::{Habit, HabitChange, HabitSchedule, HabitScheduleVersion};
use crate::habit_entry::HabitEntry;
use crate::ids::{HabitId, NotificationId, SleepRecordId, TimeEntryId};
use crate::journal::JournalEntry;
use crate::notification::Notification;
use crate::range::DateRange;
use crate::settings::AppSettings;
use crate::sleep::{SleepKind, SleepRecord};
use crate::time_entry::TimeEntry;

pub type RepoResult<T> = Result<T, RepositoryError>;

pub trait HabitRepository: Send + Sync {
    /// Inserts or replaces a habit by id.
    fn upsert(&self, habit: &Habit) -> RepoResult<()>;
    fn find(&self, id: HabitId) -> RepoResult<Option<Habit>>;
    /// Ordered by creation date. Archived habits are hidden unless requested.
    fn list(&self, include_archived: bool) -> RepoResult<Vec<Habit>>;
    fn archive(&self, id: HabitId, archived_at: DateTime<Utc>) -> RepoResult<()>;
    fn unarchive(&self, id: HabitId) -> RepoResult<()>;
    /// Deletes a habit that has no history. Repositories must refuse to delete
    /// a habit while entries reference it.
    fn delete(&self, id: HabitId) -> RepoResult<()>;

    /// Appends a goal/schedule change to the habit's history. Adapters that do
    /// not store history can keep this no-op default.
    fn append_history(&self, _change: &HabitChange) -> RepoResult<()> {
        Ok(())
    }

    /// Most recent changes first, up to `limit` entries.
    fn history_for_habit(&self, _habit_id: HabitId, _limit: usize) -> RepoResult<Vec<HabitChange>> {
        Ok(Vec::new())
    }

    /// Stores a new versioned schedule starting at `valid_from` and closes the
    /// previous open version the day before. Adapters without versioning keep
    /// the default no-op.
    fn record_schedule(
        &self,
        _habit_id: HabitId,
        _schedule: &HabitSchedule,
        _valid_from: NaiveDate,
    ) -> RepoResult<()> {
        Ok(())
    }

    /// All schedule versions of a habit, oldest first.
    fn schedule_versions(&self, _habit_id: HabitId) -> RepoResult<Vec<HabitScheduleVersion>> {
        Ok(Vec::new())
    }
}

pub trait HabitEntryRepository: Send + Sync {
    /// Unique per `(habit_id, date)`: logging twice replaces the entry.
    fn upsert(&self, entry: &HabitEntry) -> RepoResult<()>;
    fn find(&self, habit_id: HabitId, date: NaiveDate) -> RepoResult<Option<HabitEntry>>;
    /// Full history of one habit, oldest first.
    fn list_for_habit(&self, habit_id: HabitId) -> RepoResult<Vec<HabitEntry>>;
    fn list_between(&self, range: DateRange) -> RepoResult<Vec<HabitEntry>>;
    /// Returns `true` when an entry was deleted.
    fn delete(&self, habit_id: HabitId, date: NaiveDate) -> RepoResult<bool>;
}

pub trait SleepRepository: Send + Sync {
    /// Unique per `(date, kind, slot)`; `slot = 0` replaces the primary record.
    fn upsert(&self, record: &SleepRecord) -> RepoResult<()>;
    /// Lowest-slot record for the day (`slot = 0` in practice).
    fn find(&self, date: NaiveDate, kind: SleepKind) -> RepoResult<Option<SleepRecord>>;
    fn list_between(&self, range: DateRange) -> RepoResult<Vec<SleepRecord>>;
    /// Every sleep period of one day ordered by kind and slot.
    fn list_for_date(&self, date: NaiveDate) -> RepoResult<Vec<SleepRecord>>;
    fn delete(&self, id: SleepRecordId) -> RepoResult<bool>;
}

pub trait TimeEntryRepository: Send + Sync {
    fn upsert(&self, entry: &TimeEntry) -> RepoResult<()>;
    fn find(&self, id: TimeEntryId) -> RepoResult<Option<TimeEntry>>;
    fn list_between(&self, range: DateRange) -> RepoResult<Vec<TimeEntry>>;
    fn delete(&self, id: TimeEntryId) -> RepoResult<bool>;
}

pub trait JournalRepository: Send + Sync {
    /// Unique per date: one diary page per day.
    fn upsert(&self, entry: &JournalEntry) -> RepoResult<()>;
    fn find_by_date(&self, date: NaiveDate) -> RepoResult<Option<JournalEntry>>;
    fn list_between(&self, range: DateRange) -> RepoResult<Vec<JournalEntry>>;
    fn delete(&self, date: NaiveDate) -> RepoResult<bool>;
}

pub trait SettingsRepository: Send + Sync {
    /// Returns defaults when nothing was stored yet.
    fn load(&self) -> RepoResult<AppSettings>;
    fn save(&self, settings: &AppSettings) -> RepoResult<()>;
}

pub trait NotificationRepository: Send + Sync {
    /// Inserts unless `dedupe_key` already exists. Returns `true` on insert.
    fn enqueue(&self, notification: &Notification) -> RepoResult<bool>;
    fn pending(&self, now: DateTime<Utc>, limit: usize) -> RepoResult<Vec<Notification>>;
    fn mark_shown(&self, id: NotificationId, shown_at: DateTime<Utc>) -> RepoResult<()>;
    fn prune_shown_before(&self, cutoff: DateTime<Utc>) -> RepoResult<usize>;
    /// How many notifications were scheduled at or after `since` (used for the
    /// daily limit). Adapters without this information report zero.
    fn count_since(&self, _since: DateTime<Utc>) -> RepoResult<u32> {
        Ok(0)
    }
}

/// Source of the current time. Injected so that business logic is testable.
pub trait Clock: Send + Sync {
    fn now_utc(&self) -> DateTime<Utc>;
    /// Current calendar date in the user's local timezone.
    fn today(&self) -> NaiveDate;
}
