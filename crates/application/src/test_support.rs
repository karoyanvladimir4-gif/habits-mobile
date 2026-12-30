//! In-memory fakes for application unit tests.

use std::sync::{Arc, Mutex, MutexGuard};

use chrono::{DateTime, NaiveDate, Utc};
use habits_domain::habit::{Habit, HabitChange, HabitSchedule, HabitScheduleVersion};
use habits_domain::habit_entry::HabitEntry;
use habits_domain::ids::{HabitId, NotificationId, SleepRecordId, TimeEntryId};
use habits_domain::journal::JournalEntry;
use habits_domain::notification::Notification;
use habits_domain::ports::{
    Clock, HabitEntryRepository, HabitRepository, JournalRepository, NotificationRepository,
    RepoResult, SettingsRepository, SleepRepository, TimeEntryRepository,
};
use habits_domain::range::DateRange;
use habits_domain::settings::AppSettings;
use habits_domain::sleep::{SleepKind, SleepRecord};
use habits_domain::time_entry::TimeEntry;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().expect("fake repository lock")
}

#[derive(Clone, Default)]
pub struct FakeHabitRepository {
    pub habits: Arc<Mutex<Vec<Habit>>>,
    pub history: Arc<Mutex<Vec<HabitChange>>>,
    pub schedules: Arc<Mutex<std::collections::BTreeMap<HabitId, Vec<HabitScheduleVersion>>>>,
}

impl HabitRepository for FakeHabitRepository {
    fn upsert(&self, habit: &Habit) -> RepoResult<()> {
        let mut habits = lock(&self.habits);
        if let Some(existing) = habits.iter_mut().find(|item| item.id == habit.id) {
            *existing = habit.clone();
        } else {
            habits.push(habit.clone());
        }
        Ok(())
    }

    fn find(&self, id: HabitId) -> RepoResult<Option<Habit>> {
        Ok(lock(&self.habits)
            .iter()
            .find(|habit| habit.id == id)
            .cloned())
    }

    fn list(&self, include_archived: bool) -> RepoResult<Vec<Habit>> {
        let mut habits: Vec<Habit> = lock(&self.habits)
            .iter()
            .filter(|habit| include_archived || habit.is_active())
            .cloned()
            .collect();
        habits.sort_by_key(|habit| {
            (
                habit.archived_at.is_some(),
                !habit.pinned,
                habit.sort_order,
                std::cmp::Reverse(habit.created_at),
                habit.name.to_string(),
            )
        });
        Ok(habits)
    }

    fn append_history(&self, change: &HabitChange) -> RepoResult<()> {
        lock(&self.history).push(change.clone());
        Ok(())
    }

    fn history_for_habit(&self, habit_id: HabitId, limit: usize) -> RepoResult<Vec<HabitChange>> {
        let mut items: Vec<HabitChange> = lock(&self.history)
            .iter()
            .filter(|change| change.habit_id == habit_id)
            .cloned()
            .collect();
        items.sort_by_key(|change| std::cmp::Reverse(change.changed_at));
        items.truncate(limit);
        Ok(items)
    }

    fn archive(&self, id: HabitId, archived_at: DateTime<Utc>) -> RepoResult<()> {
        let mut habits = lock(&self.habits);
        let habit = habits
            .iter_mut()
            .find(|habit| habit.id == id)
            .ok_or_else(|| habits_domain::RepositoryError::NotFound {
                entity: "habit",
                id: id.to_string(),
            })?;
        habit.archived_at = Some(archived_at);
        Ok(())
    }

    fn unarchive(&self, id: HabitId) -> RepoResult<()> {
        let mut habits = lock(&self.habits);
        let habit = habits
            .iter_mut()
            .find(|habit| habit.id == id)
            .ok_or_else(|| habits_domain::RepositoryError::NotFound {
                entity: "habit",
                id: id.to_string(),
            })?;
        habit.archived_at = None;
        Ok(())
    }

    fn delete(&self, id: HabitId) -> RepoResult<()> {
        let mut habits = lock(&self.habits);
        let before = habits.len();
        habits.retain(|habit| habit.id != id);
        if habits.len() == before {
            return Err(habits_domain::RepositoryError::NotFound {
                entity: "habit",
                id: id.to_string(),
            });
        }
        Ok(())
    }

    fn record_schedule(
        &self,
        habit_id: HabitId,
        schedule: &HabitSchedule,
        valid_from: NaiveDate,
    ) -> RepoResult<()> {
        let mut all = lock(&self.schedules);
        let versions = all.entry(habit_id).or_default();
        if let Some(open) = versions
            .iter_mut()
            .find(|v| v.valid_from == valid_from && v.valid_to.is_none())
        {
            open.schedule = schedule.clone();
            return Ok(());
        }
        if let Some(prev) = versions
            .iter_mut()
            .rev()
            .find(|v| v.valid_to.is_none() && v.valid_from < valid_from)
        {
            prev.valid_to = valid_from.pred_opt();
        }
        versions.push(HabitScheduleVersion {
            schedule: schedule.clone(),
            valid_from,
            valid_to: None,
        });
        versions.sort_by_key(|v| v.valid_from);
        Ok(())
    }

    fn schedule_versions(&self, habit_id: HabitId) -> RepoResult<Vec<HabitScheduleVersion>> {
        Ok(lock(&self.schedules)
            .get(&habit_id)
            .cloned()
            .unwrap_or_default())
    }
}

#[derive(Clone, Default)]
pub struct FakeHabitEntryRepository {
    pub entries: Arc<Mutex<Vec<HabitEntry>>>,
}

impl HabitEntryRepository for FakeHabitEntryRepository {
    fn upsert(&self, entry: &HabitEntry) -> RepoResult<()> {
        let mut entries = lock(&self.entries);
        if let Some(existing) = entries
            .iter_mut()
            .find(|item| item.habit_id == entry.habit_id && item.date == entry.date)
        {
            *existing = entry.clone();
        } else {
            entries.push(entry.clone());
        }
        Ok(())
    }

    fn find(&self, habit_id: HabitId, date: NaiveDate) -> RepoResult<Option<HabitEntry>> {
        Ok(lock(&self.entries)
            .iter()
            .find(|entry| entry.habit_id == habit_id && entry.date == date)
            .cloned())
    }

    fn list_for_habit(&self, habit_id: HabitId) -> RepoResult<Vec<HabitEntry>> {
        let mut entries: Vec<HabitEntry> = lock(&self.entries)
            .iter()
            .filter(|entry| entry.habit_id == habit_id)
            .cloned()
            .collect();
        entries.sort_by_key(|entry| entry.date);
        Ok(entries)
    }

    fn list_between(&self, range: DateRange) -> RepoResult<Vec<HabitEntry>> {
        let mut entries: Vec<HabitEntry> = lock(&self.entries)
            .iter()
            .filter(|entry| range.contains(entry.date))
            .cloned()
            .collect();
        entries.sort_by_key(|entry| (entry.date, entry.habit_id));
        Ok(entries)
    }

    fn delete(&self, habit_id: HabitId, date: NaiveDate) -> RepoResult<bool> {
        let mut entries = lock(&self.entries);
        let before = entries.len();
        entries.retain(|entry| !(entry.habit_id == habit_id && entry.date == date));
        Ok(entries.len() < before)
    }
}

#[derive(Clone, Default)]
pub struct FakeSleepRepository {
    pub records: Arc<Mutex<Vec<SleepRecord>>>,
}

impl SleepRepository for FakeSleepRepository {
    fn upsert(&self, record: &SleepRecord) -> RepoResult<()> {
        let mut records = lock(&self.records);
        if let Some(existing) = records.iter_mut().find(|item| {
            item.date == record.date && item.kind == record.kind && item.slot == record.slot
        }) {
            *existing = record.clone();
        } else {
            records.push(record.clone());
        }
        Ok(())
    }

    fn find(&self, date: NaiveDate, kind: SleepKind) -> RepoResult<Option<SleepRecord>> {
        Ok(lock(&self.records)
            .iter()
            .filter(|record| record.date == date && record.kind == kind)
            .min_by_key(|record| record.slot)
            .cloned())
    }

    fn list_between(&self, range: DateRange) -> RepoResult<Vec<SleepRecord>> {
        let mut records: Vec<SleepRecord> = lock(&self.records)
            .iter()
            .filter(|record| range.contains(record.date))
            .cloned()
            .collect();
        records.sort_by_key(|record| (record.date, record.kind.as_str(), record.slot));
        Ok(records)
    }

    fn list_for_date(&self, date: NaiveDate) -> RepoResult<Vec<SleepRecord>> {
        let mut records: Vec<SleepRecord> = lock(&self.records)
            .iter()
            .filter(|record| record.date == date)
            .cloned()
            .collect();
        records.sort_by_key(|record| (record.kind.as_str(), record.slot));
        Ok(records)
    }

    fn delete(&self, id: SleepRecordId) -> RepoResult<bool> {
        let mut records = lock(&self.records);
        let before = records.len();
        records.retain(|record| record.id != id);
        Ok(records.len() < before)
    }
}

#[derive(Clone, Default)]
pub struct FakeTimeEntryRepository {
    pub entries: Arc<Mutex<Vec<TimeEntry>>>,
}

impl TimeEntryRepository for FakeTimeEntryRepository {
    fn upsert(&self, entry: &TimeEntry) -> RepoResult<()> {
        let mut entries = lock(&self.entries);
        if let Some(existing) = entries.iter_mut().find(|item| item.id == entry.id) {
            *existing = entry.clone();
        } else {
            entries.push(entry.clone());
        }
        Ok(())
    }

    fn find(&self, id: TimeEntryId) -> RepoResult<Option<TimeEntry>> {
        Ok(lock(&self.entries)
            .iter()
            .find(|entry| entry.id == id)
            .cloned())
    }

    fn list_between(&self, range: DateRange) -> RepoResult<Vec<TimeEntry>> {
        let mut entries: Vec<TimeEntry> = lock(&self.entries)
            .iter()
            .filter(|entry| range.contains(entry.date))
            .cloned()
            .collect();
        entries.sort_by_key(|entry| (entry.date, entry.created_at));
        Ok(entries)
    }

    fn delete(&self, id: TimeEntryId) -> RepoResult<bool> {
        let mut entries = lock(&self.entries);
        let before = entries.len();
        entries.retain(|entry| entry.id != id);
        Ok(entries.len() < before)
    }
}

#[derive(Clone, Default)]
pub struct FakeJournalRepository {
    pub entries: Arc<Mutex<Vec<JournalEntry>>>,
}

impl JournalRepository for FakeJournalRepository {
    fn upsert(&self, entry: &JournalEntry) -> RepoResult<()> {
        let mut entries = lock(&self.entries);
        if let Some(existing) = entries.iter_mut().find(|item| item.date == entry.date) {
            *existing = entry.clone();
        } else {
            entries.push(entry.clone());
        }
        Ok(())
    }

    fn find_by_date(&self, date: NaiveDate) -> RepoResult<Option<JournalEntry>> {
        Ok(lock(&self.entries)
            .iter()
            .find(|entry| entry.date == date)
            .cloned())
    }

    fn list_between(&self, range: DateRange) -> RepoResult<Vec<JournalEntry>> {
        let mut entries: Vec<JournalEntry> = lock(&self.entries)
            .iter()
            .filter(|entry| range.contains(entry.date))
            .cloned()
            .collect();
        entries.sort_by_key(|entry| entry.date);
        Ok(entries)
    }

    fn delete(&self, date: NaiveDate) -> RepoResult<bool> {
        let mut entries = lock(&self.entries);
        let before = entries.len();
        entries.retain(|entry| entry.date != date);
        Ok(entries.len() < before)
    }
}

#[derive(Clone, Default)]
pub struct FakeSettingsRepository {
    pub settings: Arc<Mutex<AppSettings>>,
}

impl SettingsRepository for FakeSettingsRepository {
    fn load(&self) -> RepoResult<AppSettings> {
        Ok(lock(&self.settings).clone())
    }

    fn save(&self, settings: &AppSettings) -> RepoResult<()> {
        *lock(&self.settings) = settings.clone();
        Ok(())
    }
}

#[derive(Clone, Default)]
pub struct FakeNotificationRepository {
    pub notifications: Arc<Mutex<Vec<Notification>>>,
}

impl NotificationRepository for FakeNotificationRepository {
    fn enqueue(&self, notification: &Notification) -> RepoResult<bool> {
        let mut notifications = lock(&self.notifications);
        if notifications
            .iter()
            .any(|item| item.dedupe_key == notification.dedupe_key)
        {
            return Ok(false);
        }
        notifications.push(notification.clone());
        Ok(true)
    }

    fn pending(&self, now: DateTime<Utc>, limit: usize) -> RepoResult<Vec<Notification>> {
        let mut pending: Vec<Notification> = lock(&self.notifications)
            .iter()
            .filter(|item| item.shown_at.is_none() && item.due_at <= now)
            .cloned()
            .collect();
        pending.sort_by_key(|item| item.due_at);
        pending.truncate(limit);
        Ok(pending)
    }

    fn mark_shown(&self, id: NotificationId, shown_at: DateTime<Utc>) -> RepoResult<()> {
        let mut notifications = lock(&self.notifications);
        let item = notifications
            .iter_mut()
            .find(|item| item.id == id)
            .ok_or_else(|| habits_domain::RepositoryError::NotFound {
                entity: "notification",
                id: id.to_string(),
            })?;
        item.shown_at = Some(shown_at);
        Ok(())
    }

    fn prune_shown_before(&self, cutoff: DateTime<Utc>) -> RepoResult<usize> {
        let mut notifications = lock(&self.notifications);
        let before = notifications.len();
        notifications.retain(|item| item.shown_at.is_none_or(|shown| shown >= cutoff));
        Ok(before - notifications.len())
    }
}

#[derive(Debug, Clone)]
pub struct FakeClock {
    pub now: DateTime<Utc>,
    pub today: NaiveDate,
}

impl Clock for FakeClock {
    fn now_utc(&self) -> DateTime<Utc> {
        self.now
    }

    fn today(&self) -> NaiveDate {
        self.today
    }
}

pub fn fake_clock(now: DateTime<Utc>, today: NaiveDate) -> Arc<dyn Clock> {
    Arc::new(FakeClock { now, today })
}
