//! Local reminder generation.
//!
//! Reminders are persisted in SQLite with a `dedupe_key`, so generating them
//! repeatedly (every UI refresh, after a restart) never duplicates a message.
//! Every category is controlled by its own rule (enabled / time / weekdays /
//! frequency) and disabled modules never produce reminders.

use std::collections::BTreeSet;
use std::sync::Arc;

use chrono::{DateTime, FixedOffset, Utc};
use habits_domain::habit::Habit;
use habits_domain::ids::{HabitId, NotificationId};
use habits_domain::notification::{Notification, NotificationKind};
use habits_domain::ports::{
    Clock, HabitEntryRepository, HabitRepository, NotificationRepository, SettingsRepository,
};
use habits_domain::range::DateRange;

use crate::error::AppResult;

#[derive(Clone)]
pub struct ReminderService {
    habits: Arc<dyn HabitRepository>,
    entries: Arc<dyn HabitEntryRepository>,
    settings: Arc<dyn SettingsRepository>,
    notifications: Arc<dyn NotificationRepository>,
    clock: Arc<dyn Clock>,
}

fn truncate_chars(value: &str, max: usize) -> String {
    value.chars().take(max).collect()
}

fn enqueue(
    notifications: &Arc<dyn NotificationRepository>,
    due_at: DateTime<Utc>,
    kind: NotificationKind,
    title: &str,
    body: &str,
    key: &str,
) -> AppResult<bool> {
    let notification = Notification::new(due_at, kind, title, body, key)?;
    Ok(notifications.enqueue(&notification)?)
}

impl ReminderService {
    #[must_use]
    pub fn new(
        habits: Arc<dyn HabitRepository>,
        entries: Arc<dyn HabitEntryRepository>,
        settings: Arc<dyn SettingsRepository>,
        notifications: Arc<dyn NotificationRepository>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            habits,
            entries,
            settings,
            notifications,
            clock,
        }
    }

    /// Enqueues every reminder that is due at `now_local` according to the
    /// user's notification rules. Returns how many new notifications were added.
    pub fn generate_due(&self, now_local: DateTime<FixedOffset>) -> AppResult<usize> {
        let settings = self.settings.load()?;
        if !settings.notifications_enabled {
            return Ok(0);
        }
        let rules = &settings.notifications;
        let now_time = now_local.time();
        let today = now_local.date_naive();
        let due_at = now_local.with_timezone(&Utc);
        let mut created = 0;

        let habits = self.habits.list(false)?;
        let due_today: Vec<&Habit> = habits
            .iter()
            .filter(|habit| habit.is_active_on(today) && habit.is_due_on(today))
            .collect();
        let completed: BTreeSet<HabitId> = if due_today.is_empty() {
            BTreeSet::new()
        } else {
            self.entries
                .list_between(DateRange::single(today))?
                .into_iter()
                .filter(|entry| entry.completed)
                .map(|entry| entry.habit_id)
                .collect()
        };

        // Habit reminders: habit-specific time wins over the category time.
        let habit_rule = &rules.habit_reminders;
        if habit_rule.active_on(today) {
            for habit in &due_today {
                let Some(time) = habit.reminder.or(habit_rule.time) else {
                    continue;
                };
                if now_time < time || completed.contains(&habit.id) {
                    continue;
                }
                let title = truncate_chars(&format!("Пора: {}", habit.name), 120);
                if enqueue(
                    &self.notifications,
                    due_at,
                    NotificationKind::HabitReminder,
                    &title,
                    "Отметьте выполнение или загляните в дневник.",
                    &format!("habit:{}:{today}", habit.id),
                )? {
                    created += 1;
                }
            }
        }

        // One digest when some habits are still open at the end of the day.
        let unfinished = &rules.unfinished_reminder;
        if unfinished.active_on(today)
            && unfinished.time.is_some_and(|time| now_time >= time)
            && !due_today.is_empty()
        {
            let remaining = due_today
                .iter()
                .filter(|habit| !completed.contains(&habit.id))
                .count();
            if remaining > 0 {
                let title = format!("Не закрыто привычек: {remaining}");
                if enqueue(
                    &self.notifications,
                    due_at,
                    NotificationKind::System,
                    &title,
                    "Отметьте выполнение или пропустите день — без чувства вины.",
                    &format!("unfinished:{today}"),
                )? {
                    created += 1;
                }
            }
        }

        // Bedtime reminder only while sleep tracking is enabled.
        let sleep_rule = &rules.sleep_reminder;
        if settings.features.sleep
            && sleep_rule.active_on(today)
            && sleep_rule.time.is_some_and(|time| now_time >= time)
            && enqueue(
                &self.notifications,
                due_at,
                NotificationKind::System,
                "Пора готовиться ко сну",
                "Завершите дела и ложитесь отдыхать — сон важнее всего.",
                &format!("sleep:{today}"),
            )?
        {
            created += 1;
        }

        // Wake-up reminder (also sleep-only).
        let wake_rule = &rules.wake_reminder;
        if settings.features.sleep
            && wake_rule.active_on(today)
            && wake_rule.time.is_some_and(|time| now_time >= time)
            && enqueue(
                &self.notifications,
                due_at,
                NotificationKind::System,
                "Доброе утро",
                "Запишите прошлую ночь и посмотрите план на день.",
                &format!("wake:{today}"),
            )?
        {
            created += 1;
        }

        // Weekly review digest respects the dedicated rule and the review module.
        let report_rule = &rules.weekly_report;
        if settings.features.review
            && report_rule.active_on(today)
            && report_rule.time.is_some_and(|time| now_time >= time)
        {
            let key = format!("weekly-report:{}", report_rule.period_key(today));
            let body = if settings.auto_weekly_report {
                "Markdown-отчёт за прошлую неделю сохранён в папку reports. Итоги также доступны в разделе «Обзор»."
            } else {
                "Итоги недели готовы в разделе «Обзор»."
            };
            if enqueue(
                &self.notifications,
                due_at,
                NotificationKind::DailySummary,
                "Итоги недели готовы",
                body,
                &key,
            )? {
                created += 1;
            }
        }

        // Periodic progress nudge respects the analytics module switch.
        let progress_rule = &rules.progress_update;
        if settings.features.insights
            && progress_rule.active_on(today)
            && progress_rule.time.is_some_and(|time| now_time >= time)
        {
            let key = format!("progress:{}", progress_rule.period_key(today));
            if enqueue(
                &self.notifications,
                due_at,
                NotificationKind::DailySummary,
                "Прогресс за период",
                "Откройте «Анализ», чтобы увидеть динамику и рекомендации.",
                &key,
            )? {
                created += 1;
            }
        }

        if created > 0 {
            tracing::info!(created, "local reminders enqueued");
        }
        Ok(created)
    }

    /// Event-driven "daily goals reached" notification. Deduplicated for the
    /// current repetition period of the `goal_reached` rule.
    pub fn notify_goal_reached(
        &self,
        now_local: DateTime<FixedOffset>,
        summary: &str,
    ) -> AppResult<bool> {
        let settings = self.settings.load()?;
        if !settings.notifications_enabled {
            return Ok(false);
        }
        let rule = &settings.notifications.goal_reached;
        let today = now_local.date_naive();
        if !rule.active_on(today) {
            return Ok(false);
        }
        let key = format!("goal:{}", rule.period_key(today));
        let body = truncate_chars(summary, 500);
        enqueue(
            &self.notifications,
            now_local.with_timezone(&Utc),
            NotificationKind::DailySummary,
            "Дневные цели выполнены",
            &body,
            &key,
        )
    }

    pub fn pending(&self, limit: usize) -> AppResult<Vec<Notification>> {
        Ok(self.notifications.pending(self.clock.now_utc(), limit)?)
    }

    pub fn mark_shown(&self, id: NotificationId) -> AppResult<()> {
        self.notifications.mark_shown(id, self.clock.now_utc())?;
        Ok(())
    }

    /// Re-queues a reminder to fire again after `minutes` ("Позже").
    pub fn snooze(&self, notification: &Notification, minutes: i64) -> AppResult<bool> {
        let due_at = self.clock.now_utc() + chrono::TimeDelta::minutes(minutes);
        let dedupe_key = format!("snooze:{}:{}", notification.id, due_at.timestamp());
        let copy = Notification::new(
            due_at,
            notification.kind,
            &notification.title,
            &notification.body,
            &dedupe_key,
        )?;
        Ok(self.notifications.enqueue(&copy)?)
    }

    /// Removes already shown notifications older than `days`.
    pub fn prune(&self, days: u32) -> AppResult<usize> {
        let cutoff = self.clock.now_utc() - chrono::TimeDelta::days(i64::from(days));
        Ok(self.notifications.prune_shown_before(cutoff)?)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chrono::{NaiveDate, NaiveTime, TimeZone};
    use habits_domain::habit::{Habit, HabitSchedule};
    use habits_domain::habit_entry::HabitEntry;
    use habits_domain::settings::NotificationRule;
    use habits_domain::values::{HabitName, TargetAmount};

    use super::*;
    use crate::test_support::{
        FakeHabitEntryRepository, FakeHabitRepository, FakeNotificationRepository,
        FakeSettingsRepository, fake_clock,
    };

    fn date() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 2, 1).unwrap()
    }

    fn offset() -> FixedOffset {
        FixedOffset::east_opt(3 * 3600).unwrap()
    }

    fn habit(name: &str) -> Habit {
        Habit::new(
            HabitName::new(name).unwrap(),
            HabitSchedule::Daily,
            TargetAmount::one(),
            Utc.with_ymd_and_hms(2026, 1, 1, 12, 0, 0).unwrap(),
        )
        .unwrap()
    }

    struct Fixture {
        service: ReminderService,
        habits: Arc<FakeHabitRepository>,
        entries: Arc<FakeHabitEntryRepository>,
        settings: Arc<FakeSettingsRepository>,
        notifications: Arc<FakeNotificationRepository>,
    }

    fn fixture() -> Fixture {
        let habits = Arc::new(FakeHabitRepository::default());
        let entries = Arc::new(FakeHabitEntryRepository::default());
        let settings = Arc::new(FakeSettingsRepository::default());
        {
            let mut stored = settings.settings.lock().unwrap();
            stored.daily_reminder_time = Some(NaiveTime::from_hms_opt(20, 0, 0).unwrap());
        }
        let notifications = Arc::new(FakeNotificationRepository::default());
        let clock = fake_clock(Utc.with_ymd_and_hms(2026, 2, 1, 17, 30, 0).unwrap(), date());
        let service = ReminderService::new(
            habits.clone(),
            entries.clone(),
            settings.clone(),
            notifications.clone(),
            clock,
        );
        Fixture {
            service,
            habits,
            entries,
            settings,
            notifications,
        }
    }

    fn local(hour: u32, minute: u32) -> DateTime<FixedOffset> {
        offset()
            .with_ymd_and_hms(2026, 2, 1, hour, minute, 0)
            .unwrap()
    }

    #[test]
    fn reminders_are_generated_once_after_the_configured_time() {
        let fixture = fixture();
        fixture.habits.habits.lock().unwrap().push(habit("Чтение"));

        assert_eq!(fixture.service.generate_due(local(19, 59)).unwrap(), 0);
        assert_eq!(fixture.service.generate_due(local(20, 0)).unwrap(), 1);
        assert_eq!(fixture.service.generate_due(local(20, 5)).unwrap(), 0);
        assert_eq!(fixture.notifications.notifications.lock().unwrap().len(), 1);

        let pending = fixture.service.pending(10).unwrap();
        assert_eq!(pending.len(), 1);
        assert!(pending[0].title.contains("Чтение"));
        fixture.service.mark_shown(pending[0].id).unwrap();
        assert_eq!(fixture.service.pending(10).unwrap(), Vec::new());
    }

    #[test]
    fn habit_reminder_time_overrides_the_global_one() {
        let fixture = fixture();
        let mut early = habit("Зарядка");
        early.reminder = Some(NaiveTime::from_hms_opt(7, 0, 0).unwrap());
        let mut late = habit("Чтение");
        late.reminder = Some(NaiveTime::from_hms_opt(21, 30, 0).unwrap());
        {
            let mut habits = fixture.habits.habits.lock().unwrap();
            habits.push(early);
            habits.push(late);
        }
        // Global time is 20:00. At 20:05 only the 07:00 habit is due.
        assert_eq!(fixture.service.generate_due(local(20, 5)).unwrap(), 1);
        let pending = fixture.service.pending(10).unwrap();
        assert_eq!(pending.len(), 1);
        assert!(pending[0].title.contains("Зарядка"));
        // At 21:30 the late habit joins in; the first one is not duplicated.
        assert_eq!(fixture.service.generate_due(local(21, 30)).unwrap(), 1);
        assert_eq!(fixture.notifications.notifications.lock().unwrap().len(), 2);
        let titles: Vec<String> = fixture
            .notifications
            .notifications
            .lock()
            .unwrap()
            .iter()
            .map(|item| item.title.clone())
            .collect();
        assert!(titles.iter().any(|title| title.contains("Зарядка")));
        assert!(titles.iter().any(|title| title.contains("Чтение")));
    }

    #[test]
    fn leap_day_reminders_use_the_local_date_and_snooze_requeues() {
        let fixture = fixture();
        let mut old = habit("Чтение");
        old.created_at = Utc.with_ymd_and_hms(2023, 1, 1, 12, 0, 0).unwrap();
        fixture.habits.habits.lock().unwrap().push(old);

        let leap_day = offset()
            .with_ymd_and_hms(2024, 2, 29, 20, 0, 0)
            .single()
            .unwrap();
        assert_eq!(fixture.service.generate_due(leap_day).unwrap(), 1);
        // Generating again on the same day (later time) does not duplicate.
        let later = offset()
            .with_ymd_and_hms(2024, 2, 29, 23, 59, 0)
            .single()
            .unwrap();
        assert_eq!(fixture.service.generate_due(later).unwrap(), 0);
        let pending = fixture.service.pending(10).unwrap();
        assert_eq!(pending.len(), 1);
        assert!(pending[0].dedupe_key.ends_with(":2024-02-29"));
        assert_eq!(
            pending[0].due_at,
            Utc.with_ymd_and_hms(2024, 2, 29, 17, 0, 0).unwrap(),
            "20:00 at UTC+03:00 is 17:00 UTC"
        );

        assert!(fixture.service.snooze(&pending[0], 30).unwrap());
        assert_eq!(fixture.notifications.notifications.lock().unwrap().len(), 2);
        // A timezone change (UTC+03:00 -> UTC+05:00) on the next day is a new
        // local date and therefore a new reminder.
        let plus_five = FixedOffset::east_opt(5 * 3600).unwrap();
        let next_day = plus_five
            .with_ymd_and_hms(2024, 3, 1, 20, 0, 0)
            .single()
            .unwrap();
        assert_eq!(fixture.service.generate_due(next_day).unwrap(), 1);
    }

    #[test]
    fn bedtime_reminder_respects_rule_and_sleep_feature_switch() {
        let enabled = fixture();
        {
            let mut stored = enabled.settings.settings.lock().unwrap();
            stored.notifications.sleep_reminder = NotificationRule::new(
                true,
                Some(NaiveTime::from_hms_opt(20, 15, 0).unwrap()),
                0x7F,
                habits_domain::settings::NotificationFrequency::Daily,
            );
        }
        assert_eq!(enabled.service.generate_due(local(20, 20)).unwrap(), 1);
        let pending = enabled.service.pending(10).unwrap();
        assert_eq!(pending.len(), 1);
        assert!(pending[0].dedupe_key.starts_with("sleep:"));

        let disabled = fixture();
        {
            let mut stored = disabled.settings.settings.lock().unwrap();
            stored.notifications.sleep_reminder = NotificationRule::new(
                true,
                Some(NaiveTime::from_hms_opt(20, 15, 0).unwrap()),
                0x7F,
                habits_domain::settings::NotificationFrequency::Daily,
            );
            stored.features.sleep = false;
        }
        assert_eq!(disabled.service.generate_due(local(20, 20)).unwrap(), 0);
        assert!(
            disabled
                .notifications
                .notifications
                .lock()
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn notification_rules_control_time_weekdays_and_frequency() {
        let fixture = fixture();
        fixture.habits.habits.lock().unwrap().push(habit("Чтение"));
        {
            let mut stored = fixture.settings.settings.lock().unwrap();
            // Habit reminders only on Mondays (2026-02-01 is a Sunday).
            stored.notifications.habit_reminders.days = 0b0000_0001;
        }
        assert_eq!(fixture.service.generate_due(local(21, 0)).unwrap(), 0);

        {
            let mut stored = fixture.settings.settings.lock().unwrap();
            stored.notifications.habit_reminders.days = 0x7F;
            // Turn the category off: nothing fires through it.
            stored.notifications.habit_reminders.enabled = false;
        }
        assert_eq!(fixture.service.generate_due(local(21, 0)).unwrap(), 0);

        {
            let mut stored = fixture.settings.settings.lock().unwrap();
            stored.notifications.habit_reminders.enabled = true;
            stored.notifications.habit_reminders.time =
                Some(NaiveTime::from_hms_opt(21, 30, 0).unwrap());
        }
        // 21:10 is before the new category time and the habit has no own time.
        assert_eq!(fixture.service.generate_due(local(21, 10)).unwrap(), 0);
        assert_eq!(fixture.service.generate_due(local(21, 30)).unwrap(), 1);
    }

    #[test]
    fn unfinished_digest_and_wake_reminder_generate_once() {
        let fixture = fixture();
        fixture.habits.habits.lock().unwrap().push(habit("Вода"));
        {
            let mut stored = fixture.settings.settings.lock().unwrap();
            stored.notifications.habit_reminders.enabled = false;
            stored.notifications.unfinished_reminder = NotificationRule::new(
                true,
                Some(NaiveTime::from_hms_opt(21, 0, 0).unwrap()),
                0x7F,
                habits_domain::settings::NotificationFrequency::Daily,
            );
            stored.notifications.wake_reminder = NotificationRule::new(
                true,
                Some(NaiveTime::from_hms_opt(8, 0, 0).unwrap()),
                0x7F,
                habits_domain::settings::NotificationFrequency::Daily,
            );
        }
        // Before 21:00: nothing (wake at 08:00 is also due, so set the time later).
        {
            let mut stored = fixture.settings.settings.lock().unwrap();
            stored.notifications.wake_reminder.time =
                Some(NaiveTime::from_hms_opt(22, 0, 0).unwrap());
        }
        assert_eq!(fixture.service.generate_due(local(20, 59)).unwrap(), 0);
        assert_eq!(fixture.service.generate_due(local(21, 0)).unwrap(), 1);
        // Completing the habit does not remove an already generated digest;
        // a new digest is not generated twice for the same day.
        assert_eq!(fixture.service.generate_due(local(21, 5)).unwrap(), 0);
        let keys: Vec<String> = fixture
            .notifications
            .notifications
            .lock()
            .unwrap()
            .iter()
            .map(|item| item.dedupe_key.clone())
            .collect();
        assert!(keys.iter().any(|key| key.starts_with("unfinished:")));
        assert_eq!(fixture.service.generate_due(local(22, 0)).unwrap(), 1);
        let keys: Vec<String> = fixture
            .notifications
            .notifications
            .lock()
            .unwrap()
            .iter()
            .map(|item| item.dedupe_key.clone())
            .collect();
        assert!(keys.iter().any(|key| key.starts_with("wake:")));
    }

    #[test]
    fn goal_notification_is_deduplicated_per_period() {
        let fixture = fixture();
        assert!(
            fixture
                .service
                .notify_goal_reached(local(12, 0), "Все цели на сегодня выполнены.")
                .unwrap()
        );
        assert!(
            !fixture
                .service
                .notify_goal_reached(local(13, 0), "Повтор.")
                .unwrap()
        );
        {
            let mut stored = fixture.settings.settings.lock().unwrap();
            stored.notifications.goal_reached.enabled = false;
        }
        assert!(
            !fixture
                .service
                .notify_goal_reached(local(14, 0), "Выключено.")
                .unwrap()
        );
    }

    #[test]
    fn snooze_requeues_a_reminder_for_later() {
        let fixture = fixture();
        fixture.habits.habits.lock().unwrap().push(habit("Вода"));
        assert_eq!(fixture.service.generate_due(local(20, 0)).unwrap(), 1);
        let first = fixture.service.pending(10).unwrap().remove(0);
        fixture.service.mark_shown(first.id).unwrap();
        assert_eq!(fixture.service.pending(10).unwrap(), Vec::new());

        assert!(fixture.service.snooze(&first, 30).unwrap());
        // Not visible before its new due time (30 minutes later).
        assert_eq!(fixture.service.pending(10).unwrap(), Vec::new());
        // A second snooze of the same reminder is deduplicated.
        assert!(!fixture.service.snooze(&first, 30).unwrap());
        assert_eq!(fixture.notifications.notifications.lock().unwrap().len(), 2);
    }

    #[test]
    fn disabled_notifications_generate_nothing() {
        let fixture = fixture();
        fixture
            .settings
            .settings
            .lock()
            .unwrap()
            .notifications_enabled = false;
        fixture.habits.habits.lock().unwrap().push(habit("Бег"));
        assert_eq!(fixture.service.generate_due(local(21, 0)).unwrap(), 0);
        assert!(
            fixture
                .notifications
                .notifications
                .lock()
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn completed_habits_are_not_reminded() {
        let fixture = fixture();
        let habit = habit("Вода");
        fixture.habits.habits.lock().unwrap().push(habit.clone());
        fixture
            .entries
            .entries
            .lock()
            .unwrap()
            .push(HabitEntry::log(&habit, date(), 1.0, "", Utc::now()).unwrap());
        assert_eq!(fixture.service.generate_due(local(21, 0)).unwrap(), 0);
        assert!(
            fixture
                .notifications
                .notifications
                .lock()
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn pruning_removes_only_shown_old_notifications() {
        let fixture = fixture();
        let mut old = Notification::new(
            Utc.with_ymd_and_hms(2025, 1, 1, 10, 0, 0).unwrap(),
            NotificationKind::System,
            "Старое",
            "",
            "old-1",
        )
        .unwrap();
        old.shown_at = Some(Utc.with_ymd_and_hms(2025, 1, 1, 10, 0, 0).unwrap());
        fixture
            .notifications
            .notifications
            .lock()
            .unwrap()
            .push(old);
        assert_eq!(fixture.service.prune(30).unwrap(), 1);
        assert!(
            fixture
                .notifications
                .notifications
                .lock()
                .unwrap()
                .is_empty()
        );
    }
}
