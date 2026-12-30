//! Local reminder generation.
//!
//! Reminders are persisted in SQLite with a `dedupe_key`, so generating them
//! repeatedly (every UI refresh, after a restart) never duplicates a message.
//! Every category is controlled by its own rule (enabled / time / weekdays /
//! frequency) and disabled modules never produce reminders.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use chrono::{DateTime, Datelike as _, FixedOffset, NaiveDate, TimeZone as _, Utc};
use habits_domain::habit::Habit;
use habits_domain::ids::{HabitId, NotificationId};
use habits_domain::notification::{Notification, NotificationKind};
use habits_domain::ports::{
    Clock, HabitEntryRepository, HabitRepository, NotificationRepository, SettingsRepository,
};
use habits_domain::range::DateRange;
use habits_domain::settings::AppSettings;
use serde::Serialize;

use crate::error::AppResult;

/// One future reminder handed to the Android alarm scheduler. JSON field
/// names are camelCase so the Java receiver can read them directly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScheduledReminder {
    /// Stable 30-bit request code (derived from `key`) for `PendingIntent`.
    pub code: i32,
    /// UTC epoch milliseconds when the reminder should fire.
    pub at: i64,
    pub id: String,
    pub title: String,
    pub body: String,
    /// Empty for generic reminders; habit id enables notification actions.
    pub habit_id: String,
    /// Logical calendar day of the occurrence (`YYYY-MM-DD`).
    pub date: String,
    pub key: String,
    pub actions: bool,
    pub channel: String,
}

fn stable_code(key: &str) -> i32 {
    let mut hash: u32 = 2_166_136_261;
    for byte in key.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(16_777_619);
    }
    i32::try_from(hash & 0x3FFF_FFFF).unwrap_or(1).max(1)
}

fn reminder_copy(
    settings: &AppSettings,
    title_variants: [&str; 3],
    body: &str,
    variant: usize,
) -> (String, String) {
    let title = if settings.notifications.hide_content_on_lock_screen {
        "Напоминание о привычке".to_owned()
    } else if settings.notifications.warm_texts {
        title_variants[variant % 3].to_owned()
    } else {
        title_variants[0].to_owned()
    };
    let body = if settings.notifications.hide_content_on_lock_screen {
        "Откройте приложение, чтобы посмотреть детали.".to_owned()
    } else {
        body.to_owned()
    };
    (truncate_chars(&title, 120), truncate_chars(&body, 500))
}

impl ReminderService {
    /// Builds the future schedule for the next `days` days for the native
    /// Android alarm scheduler. Quiet hours, disabled rules and the daily
    /// maximum are respected here, before the alarm is even registered.
    pub fn upcoming_schedule(
        &self,
        now_local: DateTime<FixedOffset>,
        days: u32,
    ) -> AppResult<Vec<ScheduledReminder>> {
        let settings = self.settings.load()?;
        let mut result: Vec<ScheduledReminder> = Vec::new();
        if !settings.notifications_enabled {
            return Ok(result);
        }
        let rules = &settings.notifications;
        let global_pause = settings
            .global_pause_from
            .zip(settings.global_pause_until)
            .filter(|(from, until)| from <= until);
        let habits = self.habits.list(false)?;
        let days = days.clamp(1, 31);
        let first_day = now_local.date_naive();
        let entries_end = first_day + chrono::Days::new(u64::from(days));
        let history = reminder_completions(
            self.entries.as_ref(),
            first_day - chrono::Days::new(35),
            entries_end,
        )?;
        let schedules = self.schedule_map(&habits)?;
        let empty_completed: BTreeSet<NaiveDate> = BTreeSet::new();
        let mut per_day: std::collections::BTreeMap<String, u32> =
            std::collections::BTreeMap::new();
        let push = |item: ScheduledReminder,
                    result: &mut Vec<ScheduledReminder>,
                    per_day: &mut std::collections::BTreeMap<String, u32>| {
            if item.at <= now_local.timestamp_millis() {
                return;
            }
            let date = item.date.clone();
            let count = per_day.get(&date).copied().unwrap_or(0);
            if rules.max_per_day > 0 && count >= rules.max_per_day {
                return;
            }
            per_day.insert(date, count + 1);
            result.push(item);
        };

        for offset in 0..i64::from(days) {
            let day =
                now_local.date_naive() + chrono::Days::new(u64::try_from(offset).unwrap_or(0));
            // ---- habit reminders ------------------------------------------------
            if rules.habit_reminders.active_on(day) {
                for habit in &habits {
                    let versions = schedules.get(&habit.id).map_or(&[][..], Vec::as_slice);
                    let completed = history.get(&habit.id).unwrap_or(&empty_completed);
                    if !reminder_due(
                        habit,
                        day,
                        versions,
                        global_pause,
                        completed,
                        settings.week_starts_on,
                    ) {
                        continue;
                    }
                    let mut times = habit.reminder_times_on(day);
                    if times.is_empty()
                        && let Some(time) = rules.habit_reminders.time
                    {
                        times.push(time);
                    }
                    for time in times {
                        if rules.is_quiet_at(time) {
                            continue;
                        }
                        let Some(local) = now_local
                            .offset()
                            .from_local_datetime(&day.and_time(time))
                            .single()
                        else {
                            continue;
                        };
                        let variant = usize::try_from(offset).unwrap_or(0) % 3;
                        let title_variants = [
                            &format!("Пора: {}", habit.name)[..],
                            &format!("Время для привычки «{}»", habit.name)[..],
                            &format!("{} — небольшой шаг сегодня?", habit.name)[..],
                        ];
                        let body = if !habit.motivation.trim().is_empty() {
                            format!("Ваша причина: {}", habit.motivation.trim())
                        } else if !habit.cue.trim().is_empty() {
                            format!("Подсказка: {}", habit.cue.trim())
                        } else {
                            "Отметьте выполнение или загляните в дневник.".to_owned()
                        };
                        let (title, body) = reminder_copy(
                            &settings,
                            [title_variants[0], title_variants[1], title_variants[2]],
                            &body,
                            variant,
                        );
                        let single = habit.reminders.is_empty();
                        let key = if single {
                            format!("habit:{}:{day}", habit.id)
                        } else {
                            format!("habit:{}:{day}:{}", habit.id, time.format("%H%M"))
                        };
                        push(
                            ScheduledReminder {
                                code: stable_code(&key),
                                at: local.timestamp_millis(),
                                id: key.clone(),
                                title,
                                body,
                                habit_id: habit.id.to_string(),
                                date: day.to_string(),
                                key,
                                actions: true,
                                channel: "habits_reminders".to_owned(),
                            },
                            &mut result,
                            &mut per_day,
                        );
                    }
                }
            }
            // ---- generic reminder categories ----------------------------------
            let generic =
                |rule: &habits_domain::settings::NotificationRule,
                 prefix: &str,
                 title: &str,
                 body: &str,
                 result: &mut Vec<ScheduledReminder>,
                 per_day: &mut std::collections::BTreeMap<String, u32>| {
                    if !rule.active_on(day) {
                        return;
                    }
                    let Some(time) = rule.time else { return };
                    if rules.is_quiet_at(time) {
                        return;
                    }
                    let Some(local) = now_local
                        .offset()
                        .from_local_datetime(&day.and_time(time))
                        .single()
                    else {
                        return;
                    };
                    let key = format!("{prefix}:{day}");
                    push(
                        ScheduledReminder {
                            code: stable_code(&key),
                            at: local.timestamp_millis(),
                            id: key.clone(),
                            title: truncate_chars(title, 120),
                            body: truncate_chars(body, 500),
                            habit_id: String::new(),
                            date: day.to_string(),
                            key,
                            actions: false,
                            channel: "habits_reminders".to_owned(),
                        },
                        result,
                        per_day,
                    );
                };
            generic(
                &rules.unfinished_reminder,
                "unfinished",
                "Не закрыто привычек",
                "Отметьте выполнение или пропустите день — без чувства вины.",
                &mut result,
                &mut per_day,
            );
            if settings.features.sleep {
                generic(
                    &rules.sleep_reminder,
                    "sleep",
                    "Пора готовиться ко сну",
                    "Завершите дела и ложитесь отдыхать — сон важнее всего.",
                    &mut result,
                    &mut per_day,
                );
                generic(
                    &rules.wake_reminder,
                    "wake",
                    "Доброе утро",
                    "Запишите прошлую ночь и посмотрите план на день.",
                    &mut result,
                    &mut per_day,
                );
            }
            if settings.features.review {
                generic(
                    &rules.weekly_report,
                    "weekly",
                    "Итоги недели готовы",
                    "Откройте раздел «Обзор», чтобы увидеть итоги недели.",
                    &mut result,
                    &mut per_day,
                );
            }
            if settings.features.insights {
                generic(
                    &rules.progress_update,
                    "progress",
                    "Прогресс за период",
                    "Откройте «Анализ», чтобы увидеть динамику и рекомендации.",
                    &mut result,
                    &mut per_day,
                );
            }
        }
        result.sort_by_key(|item| item.at);
        result.truncate(400);
        Ok(result)
    }
}

#[derive(Clone)]
pub struct ReminderService {
    habits: Arc<dyn HabitRepository>,
    entries: Arc<dyn HabitEntryRepository>,
    settings: Arc<dyn SettingsRepository>,
    notifications: Arc<dyn NotificationRepository>,
    clock: Arc<dyn Clock>,
}

fn reminder_completions(
    entries: &dyn HabitEntryRepository,
    start: NaiveDate,
    end: NaiveDate,
) -> AppResult<BTreeMap<HabitId, BTreeSet<NaiveDate>>> {
    let mut result: BTreeMap<HabitId, BTreeSet<NaiveDate>> = BTreeMap::new();
    if start <= end
        && let Ok(range) = DateRange::new(start, end)
    {
        for entry in entries.list_between(range)? {
            if entry.completed && !entry.skipped {
                result.entry(entry.habit_id).or_default().insert(entry.date);
            }
        }
    }
    Ok(result)
}

fn reminder_due(
    habit: &Habit,
    day: NaiveDate,
    versions: &[habits_domain::habit::HabitScheduleVersion],
    global_pause: Option<(NaiveDate, NaiveDate)>,
    completed: &BTreeSet<NaiveDate>,
    week_start: habits_domain::days::DayOfWeek,
) -> bool {
    if !habit.is_active_on(day) || !habit.is_due_on_with(day, versions, global_pause) {
        return false;
    }
    match habit.schedule_on(day, versions) {
        habits_domain::habit::HabitSchedule::TimesPerWeek { times } => {
            let since_monday =
                (day.weekday().num_days_from_monday() + 7 - week_start.index() as u32) % 7;
            let start = day - chrono::Days::new(u64::from(since_monday));
            let end = start + chrono::Days::new(6);
            completed.range(start..=end.min(day)).count() < usize::from(*times)
        }
        habits_domain::habit::HabitSchedule::TimesPerMonth { times } => {
            let start = NaiveDate::from_ymd_opt(day.year(), day.month(), 1).unwrap_or(day);
            completed.range(start..=day).count() < usize::from(*times)
        }
        _ => true,
    }
}

impl ReminderService {
    fn schedule_map(
        &self,
        habits: &[Habit],
    ) -> AppResult<BTreeMap<HabitId, Vec<habits_domain::habit::HabitScheduleVersion>>> {
        let mut map = BTreeMap::new();
        for habit in habits {
            map.insert(habit.id, self.habits.schedule_versions(habit.id)?);
        }
        Ok(map)
    }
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
        if rules.is_quiet_at(now_time) {
            return Ok(0);
        }
        let mut created = 0_u32;
        let day_start = now_local
            .date_naive()
            .and_hms_opt(0, 0, 0)
            .and_then(|naive| now_local.offset().from_local_datetime(&naive).single())
            .map_or(due_at, |instant| instant.with_timezone(&Utc));
        let existing_today = if rules.max_per_day > 0 {
            self.notifications.count_since(day_start)?
        } else {
            0
        };
        if rules.max_per_day > 0 && existing_today >= rules.max_per_day {
            return Ok(0);
        }
        let cap_reached = |created_so_far: u32| {
            rules.max_per_day > 0
                && existing_today.saturating_add(created_so_far) >= rules.max_per_day
        };

        let global_pause = settings
            .global_pause_from
            .zip(settings.global_pause_until)
            .filter(|(from, until)| from <= until);
        let habits = self.habits.list(false)?;
        let schedules = self.schedule_map(&habits)?;
        let history =
            reminder_completions(self.entries.as_ref(), today - chrono::Days::new(35), today)?;
        let empty_completed = BTreeSet::new();
        let due_today: Vec<&Habit> = habits
            .iter()
            .filter(|habit| {
                let versions = schedules.get(&habit.id).map_or(&[][..], Vec::as_slice);
                let completed = history.get(&habit.id).unwrap_or(&empty_completed);
                reminder_due(
                    habit,
                    today,
                    versions,
                    global_pause,
                    completed,
                    settings.week_starts_on,
                )
            })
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

        // Habit reminders: habit-specific times win over the category time.
        let habit_rule = &rules.habit_reminders;
        if habit_rule.active_on(today) {
            for habit in &due_today {
                if cap_reached(created) {
                    return Ok(usize::try_from(created).unwrap_or(usize::MAX));
                }
                let mut times = habit.reminder_times_on(today);
                if times.is_empty()
                    && let Some(time) = habit_rule.time
                {
                    times.push(time);
                }
                for time in times {
                    if now_time < time || completed.contains(&habit.id) {
                        continue;
                    }
                    let hidden = rules.hide_content_on_lock_screen;
                    let title = if hidden {
                        "Напоминание о привычке".to_owned()
                    } else if rules.warm_texts {
                        let variant = (due_at.timestamp().unsigned_abs() / 86_400) % 3;
                        let phrase = match variant {
                            0 => format!("Пора: {}", habit.name),
                            1 => format!("Время для привычки «{}»", habit.name),
                            _ => format!("{} — небольшой шаг сегодня?", habit.name),
                        };
                        truncate_chars(&phrase, 120)
                    } else {
                        truncate_chars(&format!("Пора: {}", habit.name), 120)
                    };
                    let body = if hidden {
                        "Откройте приложение, чтобы посмотреть детали.".to_owned()
                    } else if rules.warm_texts && !habit.motivation.trim().is_empty() {
                        truncate_chars(&format!("Ваша причина: {}", habit.motivation.trim()), 500)
                    } else if rules.warm_texts && !habit.cue.trim().is_empty() {
                        truncate_chars(&format!("Подсказка: {}", habit.cue.trim()), 500)
                    } else {
                        "Отметьте выполнение или загляните в дневник.".to_owned()
                    };
                    let key = if habit.reminders.is_empty() {
                        format!("habit:{}:{today}", habit.id)
                    } else {
                        format!("habit:{}:{today}:{}", habit.id, time.format("%H%M"))
                    };
                    if enqueue(
                        &self.notifications,
                        due_at,
                        NotificationKind::HabitReminder,
                        &title,
                        &body,
                        &key,
                    )? {
                        created += 1;
                    }
                }
            }
        }

        // One digest when some habits are still open at the end of the day.
        let unfinished = &rules.unfinished_reminder;
        if !cap_reached(created)
            && unfinished.active_on(today)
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
        if !cap_reached(created)
            && settings.features.sleep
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
        if !cap_reached(created)
            && settings.features.sleep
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
        if !cap_reached(created)
            && settings.features.review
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
        if !cap_reached(created)
            && settings.features.insights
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
        Ok(usize::try_from(created).unwrap_or(usize::MAX))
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

    #[test]
    fn quiet_hours_suppress_reminders_across_midnight() {
        let fixture = fixture();
        {
            let mut stored = fixture.settings.settings.lock().unwrap();
            stored.notifications.quiet_hours_enabled = true;
            stored.notifications.quiet_start = Some(NaiveTime::from_hms_opt(19, 0, 0).unwrap());
            stored.notifications.quiet_end = Some(NaiveTime::from_hms_opt(7, 0, 0).unwrap());
        }
        fixture.habits.habits.lock().unwrap().push(habit("Вода"));
        assert_eq!(fixture.service.generate_due(local(20, 0)).unwrap(), 0);
        assert_eq!(fixture.service.generate_due(local(23, 30)).unwrap(), 0);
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
    fn multiple_reminders_and_warm_texts_are_used() {
        let fixture = fixture();
        let mut water = habit("Вода");
        water.motivation = "Больше энергии".into();
        water.reminders = vec![
            habits_domain::habit::HabitReminder {
                time: NaiveTime::from_hms_opt(7, 0, 0).unwrap(),
                days: 0x7F,
                enabled: true,
                label: String::new(),
            },
            habits_domain::habit::HabitReminder {
                time: NaiveTime::from_hms_opt(21, 0, 0).unwrap(),
                days: 0x7F,
                enabled: true,
                label: String::new(),
            },
        ];
        fixture.habits.habits.lock().unwrap().push(water);
        // At 07:05 only the morning reminder fires.
        assert_eq!(fixture.service.generate_due(local(7, 5)).unwrap(), 1);
        // At 21:05 the evening reminder joins in.
        assert_eq!(fixture.service.generate_due(local(21, 5)).unwrap(), 1);
        let notifications = fixture.notifications.notifications.lock().unwrap().clone();
        assert_eq!(notifications.len(), 2);
        assert!(
            notifications
                .iter()
                .any(|item| item.body.contains("Больше энергии"))
        );
        assert!(
            notifications
                .iter()
                .any(|item| item.dedupe_key.ends_with(":0700"))
        );
        assert!(
            notifications
                .iter()
                .any(|item| item.dedupe_key.ends_with(":2100"))
        );
    }

    #[test]
    fn upcoming_schedule_lists_future_habit_reminders_with_actions() {
        let fixture = fixture();
        let mut water = habit("Вода");
        water.reminder = Some(NaiveTime::from_hms_opt(7, 0, 0).unwrap());
        fixture.habits.habits.lock().unwrap().push(water);
        let items = fixture.service.upcoming_schedule(local(6, 0), 2).unwrap();
        assert_eq!(items.len(), 2);
        assert!(items.iter().all(|item| item.actions && item.code > 0));
        assert!(items.iter().all(|item| item.title.contains("Вода")));
        assert!(items.iter().all(|item| item.habit_id.len() > 10));
        assert_ne!(items[0].code, items[1].code);
        // Quiet hours filter the schedule before alarms are registered.
        {
            let mut stored = fixture.settings.settings.lock().unwrap();
            stored.notifications.quiet_hours_enabled = true;
            stored.notifications.quiet_start = Some(NaiveTime::from_hms_opt(6, 30, 0).unwrap());
            stored.notifications.quiet_end = Some(NaiveTime::from_hms_opt(8, 0, 0).unwrap());
        }
        assert_eq!(
            fixture
                .service
                .upcoming_schedule(local(6, 0), 2)
                .unwrap()
                .len(),
            0
        );
    }

    #[test]
    fn hidden_content_and_daily_cap_are_respected() {
        let fixture = fixture();
        fixture
            .habits
            .habits
            .lock()
            .unwrap()
            .push(habit("Секретная привычка"));
        {
            let mut settings = fixture.settings.settings.lock().unwrap();
            settings.notifications.hide_content_on_lock_screen = true;
            settings.notifications.max_per_day = 1;
        }
        assert_eq!(fixture.service.generate_due(local(20, 0)).unwrap(), 1);
        // The daily cap is reached after one notification in this call.
        let notifications = fixture.notifications.notifications.lock().unwrap().clone();
        assert_eq!(notifications.len(), 1);
        assert!(!notifications[0].title.contains("Секретная"));
        assert_eq!(notifications[0].title, "Напоминание о привычке");
    }
}
