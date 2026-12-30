//! Habit use cases: create, archive, log, unlog, today's board.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use chrono::{Datelike as _, Days, NaiveDate, NaiveTime};
use habits_domain::days::DayOfWeek;
use habits_domain::habit::{
    Habit, HabitChange, HabitDirection, HabitLevel, HabitReminder, HabitSchedule, HabitSubtask,
    ROUTINES,
};
use habits_domain::habit_entry::{HabitDifficulty, HabitEntry};
use habits_domain::ids::HabitId;
use habits_domain::ports::{Clock, HabitEntryRepository, HabitRepository, SettingsRepository};
use habits_domain::range::DateRange;
use habits_domain::streak::StreakUnit;
use habits_domain::values::{HabitName, TargetAmount};
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

/// Largest valid habit icon id (the authored icon set has ids 0..=20).
pub const HABIT_ICON_MAX: u32 = 20;

/// Input for creating a habit. Plain strings are validated by the domain.
#[derive(Debug, Clone, PartialEq)]
pub struct NewHabit {
    pub name: String,
    pub schedule: HabitSchedule,
    pub target: f64,
    pub description: String,
    pub category: String,
    pub unit: String,
    pub color: String,
    /// Icon id from the authored icon set (`0` = colour dot).
    pub icon: u32,
    pub reminder: Option<NaiveTime>,
    pub paused_until: Option<NaiveDate>,
    pub goal_total: Option<f64>,
    pub challenge_days: Option<u16>,
    pub min_amount: Option<f64>,
    pub stretch_amount: Option<f64>,
    pub goal_deadline: Option<NaiveDate>,
    pub negative: bool,
    pub routine: String,
    pub subtasks: Vec<HabitSubtask>,
    pub weekday_targets: std::collections::BTreeMap<DayOfWeek, f64>,
    /// Habit suggested next after this one is completed (morning/evening chain).
    pub next_habit_id: Option<HabitId>,
    /// First planned date (inclusive).
    pub start_date: Option<NaiveDate>,
    /// Last planned date (inclusive).
    pub end_date: Option<NaiveDate>,
    /// `AtLeast` (default) or `AtMost` target.
    pub direction: HabitDirection,
    /// Why this habit matters.
    pub motivation: String,
    /// Habit stacking cue ("after breakfast").
    pub cue: String,
    /// If-then coping plan.
    pub if_then: String,
    /// Additional reminders.
    pub reminders: Vec<HabitReminder>,
}

impl NewHabit {
    #[must_use]
    pub fn simple(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            schedule: HabitSchedule::Daily,
            target: 1.0,
            description: String::new(),
            category: String::new(),
            unit: "раз".to_owned(),
            color: habits_domain::habit::DEFAULT_HABIT_COLOR.to_owned(),
            icon: 0,
            reminder: None,
            paused_until: None,
            goal_total: None,
            challenge_days: None,
            min_amount: None,
            stretch_amount: None,
            goal_deadline: None,
            negative: false,
            routine: String::new(),
            subtasks: Vec::new(),
            weekday_targets: std::collections::BTreeMap::new(),
            next_habit_id: None,
            start_date: None,
            end_date: None,
            direction: HabitDirection::AtLeast,
            motivation: String::new(),
            cue: String::new(),
            if_then: String::new(),
            reminders: Vec::new(),
        }
    }
}

/// Result of a difficulty check for a habit: raise the target when it is
/// consistently easy, lower it when it is regularly missed.
#[derive(Debug, Clone, PartialEq)]
pub struct DifficultySuggestion {
    /// `"raise"` or `"lower"`.
    pub kind: String,
    pub current_target: f64,
    pub suggested_target: f64,
    /// Share of due days completed in the analysed window (`0.0..=1.0`).
    pub completion_rate: f64,
    pub due_days: u32,
}

impl DifficultySuggestion {
    #[must_use]
    pub fn is_raise(&self) -> bool {
        self.kind == "raise"
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TodayHabit {
    pub habit: Habit,
    pub entry: Option<HabitEntry>,
    pub current_streak: u32,
    pub longest_streak: u32,
    pub streak_unit: StreakUnit,
    /// Today is marked as a skipped (excused) day.
    #[serde(default)]
    pub skipped: bool,
    /// Progress toward today's target in percent (`0..=100`, may be capped).
    #[serde(default)]
    pub progress_percent: u8,
}

impl TodayHabit {
    #[must_use]
    pub fn is_completed(&self) -> bool {
        self.entry.as_ref().is_some_and(|entry| entry.completed)
    }
}

/// A habit with its streaks and list-screen statistics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HabitOverview {
    pub habit: Habit,
    pub current_streak: u32,
    pub longest_streak: u32,
    pub streak_unit: StreakUnit,
    /// All-time completed entries.
    pub total_completed: u32,
    /// Completed entries in the current week.
    pub week_done: u32,
    /// Weekly quota for `TimesPerWeek` habits, if any.
    pub week_quota: Option<u8>,
    /// Whether any entry exists (a habit with history cannot be deleted).
    pub has_entries: bool,
    /// Pause end date, if the habit is on a break.
    pub paused_until: Option<chrono::NaiveDate>,
    /// Long-term goal and collected amount, if configured.
    pub goal_total: Option<f64>,
    pub goal_amount: f64,
    /// Challenge length in days and completed days so far.
    pub challenge_days: Option<u16>,
    pub challenge_done: u32,
    /// Deadline for `goal_total`, if set.
    #[serde(default)]
    pub goal_deadline: Option<NaiveDate>,
    /// Forecast date when `goal_total` will be reached at the recent pace.
    #[serde(default)]
    pub goal_forecast_date: Option<NaiveDate>,
    /// Recent average amount per calendar day used for the forecast.
    #[serde(default)]
    pub goal_daily_rate: f64,
    /// Excused (skipped) days.
    #[serde(default)]
    pub skipped_total: u32,
    /// Days completed at the minimal level only.
    #[serde(default)]
    pub minimum_days: u32,
    /// Days above the normal target (stretch level).
    #[serde(default)]
    pub stretch_days: u32,
    /// Days with some progress below the target / minimum.
    #[serde(default)]
    pub partial_days: u32,
    /// Share of expected days completed in the last 30 days (`0..=100`).
    /// More forgiving than a raw streak and shown next to it.
    #[serde(default)]
    pub stability_percent: f64,
    /// Average self-reported difficulty (1 easy .. 3 hard) over rated days.
    #[serde(default)]
    pub average_difficulty: Option<f64>,
    /// Whether a freeze (excused miss) was used in the current month.
    #[serde(default)]
    pub freezes_used_this_month: u32,
}

/// Dates for the streak calculation: completed (normal, stretch, and the
/// minimal version for positive habits), lapses for habits to give up, and
/// excused days.
fn streak_sets(
    habit: &Habit,
    entries: &[HabitEntry],
    today: NaiveDate,
    versions: &[habits_domain::habit::HabitScheduleVersion],
    global_pause: Option<(NaiveDate, NaiveDate)>,
) -> (
    BTreeSet<NaiveDate>,
    BTreeSet<NaiveDate>,
    BTreeSet<NaiveDate>,
) {
    let skipped: BTreeSet<NaiveDate> = entries
        .iter()
        .filter(|entry| entry.skipped)
        .map(|entry| entry.date)
        .collect();
    if habit.negative {
        // A day without a recorded lapse is a clean day if it is actually a
        // due day of the habit (lifecycle, schedule versions, pauses). Today
        // only counts once it is marked as a clean day.
        let relapsed: BTreeSet<NaiveDate> = entries
            .iter()
            .filter(|entry| !entry.skipped && !entry.completed && entry.amount > 0.0)
            .map(|entry| entry.date)
            .collect();
        let mut clean = BTreeSet::new();
        let creation = habit
            .start_date
            .map_or(habit.created_at.date_naive(), |start| {
                start.max(habit.created_at.date_naive())
            });
        let end = habit.end_date.map_or(today, |end| end.min(today));
        if today >= creation && creation <= end {
            let mut date = creation;
            while date <= end {
                let explicit_clean = entries
                    .iter()
                    .any(|entry| entry.date == date && !entry.skipped && entry.completed);
                let past = date < today;
                if habit.is_due_on_with(date, versions, global_pause)
                    && !skipped.contains(&date)
                    && !relapsed.contains(&date)
                    && (past || explicit_clean)
                {
                    clean.insert(date);
                }
                let Some(next) = date.succ_opt() else {
                    break;
                };
                date = next;
            }
        }
        return (clean, relapsed, skipped);
    }
    let completed: BTreeSet<NaiveDate> = entries
        .iter()
        .filter(|entry| {
            !entry.skipped
                && (entry.completed
                    || habit
                        .min_amount
                        .is_some_and(|min| entry.amount > 0.0 && entry.amount >= min))
        })
        .map(|entry| entry.date)
        .collect();
    (completed, BTreeSet::new(), skipped)
}

/// Forecast for a cumulative goal at the recent pace (last 30 days).
/// Returns `(eta, daily_rate)`; both `None`/`0` when there is not enough data.
fn goal_forecast(
    habit: &Habit,
    entries: &[HabitEntry],
    goal_amount: f64,
    today: NaiveDate,
    completed_dates: &BTreeSet<NaiveDate>,
) -> (Option<NaiveDate>, f64) {
    let Some(goal) = habit.goal_total else {
        return (None, 0.0);
    };
    if goal_amount >= goal {
        return (Some(today), 0.0);
    }
    let created = habit
        .start_date
        .map_or(habit.created_at.date_naive(), |start| {
            start.max(habit.created_at.date_naive())
        });
    let window_start = today - Days::new(29);
    let effective_start = created.max(window_start);
    let days = (today - effective_start).num_days() + 1;
    if days <= 0 {
        return (None, 0.0);
    }
    let recent: f64 = if habit.negative {
        completed_dates
            .iter()
            .filter(|date| **date >= effective_start && **date <= today)
            .count() as f64
    } else {
        entries
            .iter()
            .filter(|entry| {
                !entry.skipped
                    && entry.date >= effective_start
                    && entry.date <= today
                    && entry.amount.is_finite()
            })
            .map(|entry| entry.amount)
            .sum()
    };
    let rate = recent / days as f64;
    if !rate.is_finite() || rate <= 0.0 {
        return (None, 0.0);
    }
    let remaining = goal - goal_amount;
    let days_needed = (remaining / rate).ceil().max(1.0);
    let days_needed = i64::try_from(days_needed as u64).unwrap_or(i64::MAX);
    (today.checked_add_days(Days::new(days_needed as u64)), rate)
}

fn format_schedule_change(schedule: &HabitSchedule) -> String {
    match schedule {
        HabitSchedule::Daily => "ежедневно".to_owned(),
        HabitSchedule::Weekdays { days } => {
            let names: Vec<&str> = DayOfWeek::ALL
                .iter()
                .filter(|day| days.contains(day))
                .map(|day| weekday_short(*day))
                .collect();
            format!("по дням: {}", names.join(", "))
        }
        HabitSchedule::TimesPerWeek { times } => format!("{times} раз в неделю"),
        HabitSchedule::EveryNDays { interval, .. } => format!("каждые {interval} дн."),
        HabitSchedule::MonthDays { days } => {
            let list: Vec<String> = days.iter().map(u8::to_string).collect();
            format!("числа месяца: {}", list.join(", "))
        }
        HabitSchedule::TimesPerMonth { times } => format!("{times} раз в месяц"),
        HabitSchedule::NthWeekdayOfMonth { ordinal, weekday } => {
            let ordinal_text = match *ordinal {
                -1 => "последний".to_owned(),
                1 => "первый".to_owned(),
                2 => "второй".to_owned(),
                3 => "третий".to_owned(),
                4 => "четвёртый".to_owned(),
                5 => "пятый".to_owned(),
                other => other.to_string(),
            };
            format!("{ordinal_text} {}", weekday_short(*weekday))
        }
    }
}

fn routine_label(routine: &str) -> &'static str {
    if !ROUTINES.contains(&routine) {
        return "";
    }
    match routine {
        "morning" => "утро",
        "day" => "день",
        "evening" => "вечер",
        _ => "",
    }
}

fn weekday_short(day: DayOfWeek) -> &'static str {
    match day {
        DayOfWeek::Monday => "Пн",
        DayOfWeek::Tuesday => "Вт",
        DayOfWeek::Wednesday => "Ср",
        DayOfWeek::Thursday => "Чт",
        DayOfWeek::Friday => "Пт",
        DayOfWeek::Saturday => "Сб",
        DayOfWeek::Sunday => "Вс",
    }
}

fn number_text(value: f64) -> String {
    if (value - value.round()).abs() < 1e-9 {
        format!("{}", value.round() as i64)
    } else {
        format!("{value:.2}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    }
}

fn optional_number_text(value: Option<f64>) -> String {
    value.map_or_else(String::new, number_text)
}

fn optional_date_text(value: Option<NaiveDate>) -> String {
    value.map_or_else(String::new, |date| date.to_string())
}

fn subtasks_text(subtasks: &[HabitSubtask]) -> String {
    subtasks
        .iter()
        .map(HabitSubtask::summary)
        .collect::<Vec<_>>()
        .join("; ")
}

fn weekday_targets_text(habit: &Habit) -> String {
    let mut parts: Vec<String> = habit
        .weekday_targets
        .iter()
        .map(|(day, value)| format!("{} {}", weekday_short(*day), number_text(*value)))
        .collect();
    parts.sort();
    parts.join(", ")
}

/// Loads the relevant history for `habits` with a single query.
///
/// Only entries between the earliest creation date and `today` are needed for
/// streaks, so this avoids one query per habit.
fn load_history(
    entries: &dyn HabitEntryRepository,
    habits: &[Habit],
    today: NaiveDate,
) -> AppResult<BTreeMap<HabitId, Vec<HabitEntry>>> {
    let Some(start) = habits
        .iter()
        .map(|habit| habit.created_at.date_naive())
        .min()
    else {
        return Ok(BTreeMap::new());
    };
    if start > today {
        return Ok(BTreeMap::new());
    }
    let range = DateRange::new(start, today)?;
    let wanted: BTreeSet<HabitId> = habits.iter().map(|habit| habit.id).collect();
    let mut grouped: BTreeMap<HabitId, Vec<HabitEntry>> = BTreeMap::new();
    for entry in entries.list_between(range)? {
        if wanted.contains(&entry.habit_id) {
            grouped.entry(entry.habit_id).or_default().push(entry);
        }
    }
    Ok(grouped)
}

#[derive(Clone)]
pub struct HabitService {
    habits: Arc<dyn HabitRepository>,
    entries: Arc<dyn HabitEntryRepository>,
    clock: Arc<dyn Clock>,
    settings: Option<Arc<dyn SettingsRepository>>,
}

impl HabitService {
    #[must_use]
    pub fn new(
        habits: Arc<dyn HabitRepository>,
        entries: Arc<dyn HabitEntryRepository>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            habits,
            entries,
            clock,
            settings: None,
        }
    }

    #[must_use]
    pub fn with_settings(mut self, settings: Arc<dyn SettingsRepository>) -> Self {
        self.settings = Some(settings);
        self
    }

    fn global_pause(&self) -> Option<(NaiveDate, NaiveDate)> {
        self.settings
            .as_ref()
            .and_then(|settings| settings.load().ok())
            .and_then(|settings| {
                settings
                    .global_pause_from
                    .zip(settings.global_pause_until)
                    .filter(|(from, until)| from <= until)
            })
    }

    pub fn create_habit(&self, command: NewHabit) -> AppResult<Habit> {
        let mut habit = Habit::new(
            HabitName::new(command.name)?,
            command.schedule,
            TargetAmount::new(command.target)?,
            self.clock.now_utc(),
        )?
        .with_details(
            &command.description,
            &command.category,
            &command.unit,
            &command.color,
            command.reminder,
        )?;
        habit.icon = command.icon.min(HABIT_ICON_MAX);
        habit.set_plan(
            command.paused_until,
            command.goal_total,
            command.challenge_days,
        )?;
        habit.apply_extended(
            command.min_amount,
            command.stretch_amount,
            command.goal_deadline,
            command.negative,
            &command.routine,
            command.subtasks,
            command.weekday_targets,
        )?;
        habit.apply_context(
            command.start_date,
            command.end_date,
            command.direction,
            &command.motivation,
            &command.cue,
            &command.if_then,
            command.reminders,
        )?;
        let today = self.clock.today();
        habit.set_pause_range(command.paused_until.map(|_| today), command.paused_until);
        self.apply_next_habit_link(&mut habit, command.next_habit_id)?;
        let next_order = self
            .habits
            .list(true)?
            .iter()
            .map(|item| item.sort_order)
            .max()
            .unwrap_or(-1)
            .saturating_add(1);
        habit.sort_order = next_order;
        self.habits.upsert(&habit)?;
        self.habits.record_schedule(
            habit.id,
            &habit.schedule,
            habit
                .start_date
                .unwrap_or_else(|| habit.created_at.date_naive()),
        )?;
        tracing::info!(habit = %habit.id, "habit created");
        Ok(habit)
    }

    /// Versioned schedule history of a habit (oldest first).
    pub fn schedule_history(
        &self,
        id: HabitId,
    ) -> AppResult<Vec<habits_domain::habit::HabitScheduleVersion>> {
        self.require_habit(id)?;
        Ok(self.habits.schedule_versions(id)?)
    }

    pub fn list_habits(&self, include_archived: bool) -> AppResult<Vec<Habit>> {
        Ok(self.habits.list(include_archived)?)
    }

    pub fn get_habit(&self, id: HabitId) -> AppResult<Habit> {
        self.require_habit(id)
    }

    pub fn archive_habit(&self, id: HabitId) -> AppResult<()> {
        self.require_habit(id)?;
        self.habits.archive(id, self.clock.now_utc())?;
        Ok(())
    }

    pub fn unarchive_habit(&self, id: HabitId) -> AppResult<()> {
        self.habits.unarchive(id)?;
        Ok(())
    }

    /// Updates every editable field while keeping the identity and history.
    /// Changes to goals, schedule and rules are written to the change log.
    pub fn update_habit(&self, id: HabitId, command: NewHabit) -> AppResult<Habit> {
        let previous = self.require_habit(id)?;
        let mut habit = previous.clone();
        habit.apply_details(
            HabitName::new(command.name)?,
            command.schedule,
            TargetAmount::new(command.target)?,
            &command.description,
            &command.category,
            &command.unit,
            &command.color,
            command.reminder,
        )?;
        habit.icon = command.icon.min(HABIT_ICON_MAX);
        habit.set_plan(
            command.paused_until,
            command.goal_total,
            command.challenge_days,
        )?;
        habit.apply_extended(
            command.min_amount,
            command.stretch_amount,
            command.goal_deadline,
            command.negative,
            &command.routine,
            command.subtasks,
            command.weekday_targets,
        )?;
        habit.apply_context(
            command.start_date,
            command.end_date,
            command.direction,
            &command.motivation,
            &command.cue,
            &command.if_then,
            command.reminders,
        )?;
        if command.paused_until == previous.paused_until {
            habit.paused_from = previous.paused_from;
            habit.paused_until = previous.paused_until;
        } else {
            let today = self.clock.today();
            habit.set_pause_range(command.paused_until.map(|_| today), command.paused_until);
        }
        self.apply_next_habit_link(&mut habit, command.next_habit_id)?;
        let changed_at = self.clock.now_utc();
        habit.touch(changed_at);
        self.record_changes(&previous, &habit, changed_at)?;
        self.habits.upsert(&habit)?;
        if previous.schedule != habit.schedule {
            self.habits
                .record_schedule(habit.id, &habit.schedule, self.clock.today())?;
        }
        tracing::info!(habit = %habit.id, "habit updated");
        Ok(habit)
    }

    /// Copies a habit's settings and schedule without any history.
    pub fn duplicate_habit(&self, id: HabitId) -> AppResult<Habit> {
        let source = self.require_habit(id)?;
        let mut command = NewHabit::simple(&format!("{} (копия)", source.name.as_str()));
        command.schedule = source.schedule.clone();
        command.target = source.target.value();
        command.description.clone_from(&source.description);
        command.category.clone_from(&source.category);
        command.unit.clone_from(&source.unit);
        command.color.clone_from(&source.color);
        command.icon = source.icon;
        command.reminder = source.reminder;
        command.min_amount = source.min_amount;
        command.stretch_amount = source.stretch_amount;
        command.goal_total = source.goal_total;
        command.challenge_days = source.challenge_days;
        command.goal_deadline = source.goal_deadline;
        command.negative = source.negative;
        command.routine.clone_from(&source.routine);
        command.subtasks.clone_from(&source.subtasks);
        command.weekday_targets = source.weekday_targets.clone();
        command.start_date = source.start_date;
        command.end_date = source.end_date;
        command.direction = source.direction;
        command.motivation.clone_from(&source.motivation);
        command.cue.clone_from(&source.cue);
        command.if_then.clone_from(&source.if_then);
        command.reminders.clone_from(&source.reminders);
        self.create_habit(command)
    }

    /// Pauses every active habit through `until` (inclusive), or lifts a
    /// global pause when `None`. Returns how many habits changed.
    pub fn apply_global_pause(&self, until: Option<NaiveDate>) -> AppResult<usize> {
        let mut changed = 0;
        let today = self.clock.today();
        for mut habit in self.habits.list(false)? {
            if habit.paused_until != until {
                habit.set_pause_range(until.map(|_| today), until);
                habit.touch(self.clock.now_utc());
                self.habits.upsert(&habit)?;
                changed += 1;
            }
        }
        Ok(changed)
    }

    /// Whether `candidate` is reachable from `start` through `next_habit_id`.
    fn chain_contains(&self, start: HabitId, target: HabitId) -> AppResult<bool> {
        let mut cursor = Some(start);
        let mut hops = 0_u16;
        while let Some(id) = cursor {
            if id == target {
                return Ok(true);
            }
            hops += 1;
            if hops > 500 {
                return Ok(true);
            }
            cursor = self.habits.find(id)?.and_then(|habit| habit.next_habit_id);
        }
        Ok(false)
    }

    /// Validates and stores the "next habit" link: it must point to another
    /// existing habit, never to the habit itself.
    fn apply_next_habit_link(
        &self,
        habit: &mut Habit,
        next_habit_id: Option<HabitId>,
    ) -> AppResult<()> {
        let Some(next_id) = next_habit_id else {
            habit.next_habit_id = None;
            return Ok(());
        };
        if next_id == habit.id {
            return Err(AppError::invalid(
                "Привычка не может быть следующей сама для себя.",
            ));
        }
        if self.habits.find(next_id)?.is_none() {
            return Err(AppError::invalid(
                "Связанная следующая привычка не найдена — выберите другую.",
            ));
        }
        // Reject chains of any length that would return to this habit.
        if self.chain_contains(next_id, habit.id)? {
            return Err(AppError::invalid(
                "Цепочка привычек образует цикл — выберите другую следующую привычку.",
            ));
        }
        habit.next_habit_id = Some(next_id);
        Ok(())
    }

    fn record_changes(
        &self,
        previous: &Habit,
        habit: &Habit,
        changed_at: chrono::DateTime<chrono::Utc>,
    ) -> AppResult<()> {
        let mut changes: Vec<(&str, String, String)> = Vec::new();
        let mut push = |field: &'static str, old: String, new: String| {
            if old != new {
                changes.push((field, old, new));
            }
        };
        push(
            "Название",
            previous.name.to_string(),
            habit.name.to_string(),
        );
        push(
            "Расписание",
            format_schedule_change(&previous.schedule),
            format_schedule_change(&habit.schedule),
        );
        push(
            "Цель",
            format!("{} {}", number_text(previous.target.value()), previous.unit),
            format!("{} {}", number_text(habit.target.value()), habit.unit),
        );
        if previous.unit != habit.unit {
            push("Единица", previous.unit.clone(), habit.unit.clone());
        }
        push(
            "Цель всего",
            optional_number_text(previous.goal_total),
            optional_number_text(habit.goal_total),
        );
        push(
            "Дедлайн цели",
            optional_date_text(previous.goal_deadline),
            optional_date_text(habit.goal_deadline),
        );
        push(
            "Минимальная версия",
            optional_number_text(previous.min_amount),
            optional_number_text(habit.min_amount),
        );
        push(
            "Сверх цели",
            optional_number_text(previous.stretch_amount),
            optional_number_text(habit.stretch_amount),
        );
        push(
            "Испытание",
            previous
                .challenge_days
                .map_or_else(String::new, |days| days.to_string()),
            habit
                .challenge_days
                .map_or_else(String::new, |days| days.to_string()),
        );
        push(
            "Пауза до",
            optional_date_text(previous.paused_until),
            optional_date_text(habit.paused_until),
        );
        push(
            "Распорядок",
            routine_label(&previous.routine).to_owned(),
            routine_label(&habit.routine).to_owned(),
        );
        push(
            "Тип",
            if previous.negative {
                "отказ"
            } else {
                "позитивная"
            }
            .to_owned(),
            if habit.negative {
                "отказ"
            } else {
                "позитивная"
            }
            .to_owned(),
        );
        push(
            "Подзадачи",
            subtasks_text(&previous.subtasks),
            subtasks_text(&habit.subtasks),
        );
        push(
            "Цели по дням",
            weekday_targets_text(previous),
            weekday_targets_text(habit),
        );
        for (field, old_value, new_value) in changes {
            self.habits.append_history(&HabitChange::new(
                habit.id, changed_at, field, &old_value, &new_value,
            ))?;
        }
        Ok(())
    }

    /// Change log of a habit, most recent first.
    pub fn history_for_habit(&self, id: HabitId, limit: usize) -> AppResult<Vec<HabitChange>> {
        self.require_habit(id)?;
        Ok(self.habits.history_for_habit(id, limit)?)
    }

    /// Changes the target (used by difficulty suggestions) and logs it.
    pub fn adjust_target(&self, id: HabitId, new_target: f64) -> AppResult<Habit> {
        let previous = self.require_habit(id)?;
        let mut habit = previous.clone();
        habit.target = TargetAmount::new(new_target)?;
        if let Some(min) = habit.min_amount
            && min > new_target
        {
            habit.min_amount = Some(new_target);
        }
        if let Some(stretch) = habit.stretch_amount
            && stretch < new_target
        {
            habit.stretch_amount = Some(new_target);
        }
        let changed_at = self.clock.now_utc();
        habit.touch(changed_at);
        self.record_changes(&previous, &habit, changed_at)?;
        self.habits.upsert(&habit)?;
        Ok(habit)
    }

    /// Moves a habit up or down inside its pinned/unpinned group and rewrites
    /// the manual order. Returns `false` when it already is at the edge.
    pub fn reorder_habit(&self, id: HabitId, delta: i8) -> AppResult<bool> {
        let habit = self.require_habit(id)?;
        let mut all: Vec<Habit> = self.habits.list(false)?;
        let group: Vec<usize> = all
            .iter()
            .enumerate()
            .filter(|(_, item)| item.pinned == habit.pinned && item.archived_at.is_none())
            .map(|(index, _)| index)
            .collect();
        let Some(position) = group.iter().position(|index| all[*index].id == id) else {
            return Ok(false);
        };
        let target_position = if delta < 0 {
            position.checked_sub(1)
        } else {
            Some(position + 1).filter(|next| *next < group.len())
        };
        let Some(target_position) = target_position else {
            return Ok(false);
        };
        let current_index = group[position];
        let other_index = group[target_position];
        // Use the current list order as the source of truth for the first
        // reorder so legacy habits with equal `sort_order` keep their order.
        let mut ordered: Vec<Habit> = Vec::with_capacity(all.len());
        for item in &all {
            ordered.push(item.clone());
        }
        let a = ordered[current_index].clone();
        let b = ordered[other_index].clone();
        ordered[current_index] = b;
        ordered[other_index] = a;
        // Pinned habits keep their group at the top; numbers are assigned
        // across the whole list in display order.
        ordered.sort_by_key(|item| std::cmp::Reverse(item.pinned));
        // `sort_by_key` is stable, so the swap inside the group is preserved.
        let now = self.clock.now_utc();
        for (order, item) in ordered.iter_mut().enumerate() {
            item.sort_order = i64::try_from(order).unwrap_or(i64::MAX);
            item.touch(now);
        }
        for item in &ordered {
            self.habits.upsert(item)?;
        }
        // Keep `all` sorted for the borrow checker independent of the loop above.
        all.clear();
        Ok(true)
    }

    /// Difficulty suggestion based on the last 14 days (at least 7 due days).
    pub fn difficulty_suggestion(
        &self,
        id: HabitId,
        today: NaiveDate,
    ) -> AppResult<Option<DifficultySuggestion>> {
        let habit = self.require_habit(id)?;
        if habit.negative {
            return Ok(None);
        }
        let start = (today - Days::new(13)).max(habit.created_at.date_naive());
        if start > today {
            return Ok(None);
        }
        let range = DateRange::new(start, today)?;
        // `list_between` returns entries of every habit: keep only this one.
        let entries: Vec<HabitEntry> = self
            .entries
            .list_between(range)?
            .into_iter()
            .filter(|entry| entry.habit_id == id)
            .collect();
        let versions = self.habits.schedule_versions(id)?;
        let global_pause = self.global_pause();
        let mut due_days = 0_u32;
        let mut done_days = 0_u32;
        for date in range.iter_dates() {
            if !habit.is_due_on_with(date, &versions, global_pause) {
                continue;
            }
            due_days += 1;
            if entries
                .iter()
                .any(|entry| entry.date == date && entry.completed && !entry.skipped)
            {
                done_days += 1;
            }
        }
        if due_days < 7 {
            return Ok(None);
        }
        let rate = f64::from(done_days) / f64::from(due_days);
        let current = habit.target.value();
        if rate >= 0.9 {
            let raw = if current < 2.0 {
                current + 1.0
            } else {
                current * 1.2
            };
            let suggested = if (current - current.round()).abs() < 1e-9 {
                raw.round().max(current + 1.0)
            } else {
                (raw * 2.0).round() / 2.0
            };
            if suggested > current {
                return Ok(Some(DifficultySuggestion {
                    kind: "raise".to_owned(),
                    current_target: current,
                    suggested_target: suggested,
                    completion_rate: rate,
                    due_days,
                }));
            }
        } else if rate <= 0.5 && current > 1.0 {
            let min_floor = habit.min_amount.unwrap_or(1.0);
            let raw = (current * 0.75).max(min_floor).max(1.0);
            let suggested = if (current - current.round()).abs() < 1e-9 {
                raw.round().clamp(1.0, current - 1.0)
            } else {
                ((raw * 2.0).round() / 2.0).clamp(0.5, current - 0.5)
            };
            if suggested < current {
                return Ok(Some(DifficultySuggestion {
                    kind: "lower".to_owned(),
                    current_target: current,
                    suggested_target: suggested,
                    completion_rate: rate,
                    due_days,
                }));
            }
        }
        Ok(None)
    }

    /// Sets the category (bulk editing) with validation and a history entry.
    pub fn set_category(&self, id: HabitId, category: &str) -> AppResult<Habit> {
        let previous = self.require_habit(id)?;
        let mut habit = previous.clone();
        habit.category = habits_domain::values::optional_text(category, "category", 60)?;
        let changed_at = self.clock.now_utc();
        habit.touch(changed_at);
        self.record_changes(&previous, &habit, changed_at)?;
        self.habits.upsert(&habit)?;
        Ok(habit)
    }

    pub fn set_pinned(&self, id: HabitId, pinned: bool) -> AppResult<()> {
        let mut habit = self.require_habit(id)?;
        habit.set_pinned(pinned);
        habit.touch(self.clock.now_utc());
        self.habits.upsert(&habit)?;
        Ok(())
    }

    /// Pauses the habit through `until` (inclusive) or lifts the pause.
    pub fn set_paused_until(&self, id: HabitId, until: Option<NaiveDate>) -> AppResult<()> {
        let mut habit = self.require_habit(id)?;
        let today = self.clock.today();
        habit.set_pause_range(until.map(|_| today), until);
        habit.touch(self.clock.now_utc());
        self.habits.upsert(&habit)?;
        Ok(())
    }

    /// Deletes a habit that has no entries. Habits with history are kept for
    /// good: the user archives them instead.
    pub fn delete_habit(&self, id: HabitId) -> AppResult<()> {
        let _ = self.require_habit(id)?;
        if !self.entries.list_for_habit(id)?.is_empty() {
            return Err(AppError::invalid(
                "У привычки уже есть история — удалить её нельзя. Используйте архив.",
            ));
        }
        self.habits.delete(id)?;
        tracing::info!(habit = %id, "empty habit deleted");
        Ok(())
    }

    /// Adds one unit of progress; logging the first unit creates the entry.
    pub fn increment_habit(&self, id: HabitId, date: NaiveDate) -> AppResult<HabitEntry> {
        self.increment_habit_with_offset(id, date, None)
    }

    /// Adds one unit and remembers the local UTC offset for time-of-day stats.
    pub fn increment_habit_with_offset(
        &self,
        id: HabitId,
        date: NaiveDate,
        offset_minutes: Option<i32>,
    ) -> AppResult<HabitEntry> {
        let habit = self.require_habit(id)?;
        let now = self.clock.now_utc();
        if habit.negative {
            return self.log_habit_detailed(id, date, None, "", None, offset_minutes);
        }
        let entry = if let Some(existing) = self.entries.find(id, date)? {
            let next_amount = existing.amount + 1.0;
            let existing_offset = existing.timezone_offset_minutes;
            let mut updated = existing.with_amount_for(&habit, next_amount, now)?;
            updated.timezone_offset_minutes = existing_offset.or(offset_minutes);
            updated.push_event(now, next_amount, 1.0);
            updated
        } else {
            let mut created = HabitEntry::log(&habit, date, 1.0, "", now)?;
            created.timezone_offset_minutes = offset_minutes;
            created
        };
        self.entries.upsert(&entry)?;
        self.entries
            .find(id, date)?
            .ok_or_else(|| AppError::NotFound(format!("entry for habit {id} on {date}")))
    }

    /// Removes one unit of progress; at zero the entry is deleted. This is
    /// the inline "−" control on the Today card.
    pub fn decrement_habit(&self, id: HabitId, date: NaiveDate) -> AppResult<Option<HabitEntry>> {
        let habit = self.require_habit(id)?;
        let Some(existing) = self.entries.find(id, date)? else {
            return Ok(None);
        };
        if existing.skipped || habit.negative {
            return Ok(Some(existing));
        }
        let next_amount = existing.amount - 1.0;
        if next_amount <= 0.0 {
            self.entries.delete(id, date)?;
            return Ok(None);
        }
        let now = self.clock.now_utc();
        let mut updated = existing.with_amount_for(&habit, next_amount, now)?;
        updated.push_event(now, next_amount, -1.0);
        self.entries.upsert(&updated)?;
        Ok(Some(updated))
    }

    /// Logs the minimal version for a hard day (keeps the streak alive without
    /// counting as a full completion).
    pub fn log_minimum_habit(&self, id: HabitId, date: NaiveDate) -> AppResult<HabitEntry> {
        self.log_minimum_habit_with_offset(id, date, None)
    }

    pub fn log_minimum_habit_with_offset(
        &self,
        id: HabitId,
        date: NaiveDate,
        offset_minutes: Option<i32>,
    ) -> AppResult<HabitEntry> {
        let habit = self.require_habit(id)?;
        let amount = habit.min_amount.ok_or_else(|| {
            AppError::invalid("У привычки не задана минимальная версия — измените её в редакторе.")
        })?;
        self.log_habit_detailed(id, date, Some(amount), "", None, offset_minutes)
    }

    /// Explicitly sets the amount logged for a day (inline editing).
    pub fn set_entry_amount(
        &self,
        id: HabitId,
        date: NaiveDate,
        amount: f64,
    ) -> AppResult<Option<HabitEntry>> {
        let habit = self.require_habit(id)?;
        if amount <= 0.0 {
            self.entries.delete(id, date)?;
            return Ok(None);
        }
        let now = self.clock.now_utc();
        let previous_amount = self
            .entries
            .find(id, date)?
            .map_or(0.0, |existing| existing.amount);
        let mut entry = match self.entries.find(id, date)? {
            Some(existing) => existing.with_amount_for(&habit, amount, now)?,
            None => HabitEntry::log(&habit, date, amount, "", now)?,
        };
        entry.push_event(now, amount, amount - previous_amount);
        self.entries.upsert(&entry)?;
        self.entries.find(id, date).map_err(AppError::from)
    }

    /// Suggests the next action after completing a habit: the explicitly
    /// linked habit when set, otherwise the next unfinished habit of the same
    /// routine in manual order.
    pub fn next_action_after(
        &self,
        completed_id: HabitId,
        today: NaiveDate,
        week_start: DayOfWeek,
    ) -> AppResult<Option<Habit>> {
        let board = self.today(today, week_start)?;
        let Some(position) = board.iter().position(|item| item.habit.id == completed_id) else {
            return Ok(None);
        };
        let current = &board[position].habit;
        if let Some(next_id) = current.next_habit_id
            && let Some(next) = board
                .iter()
                .find(|item| item.habit.id == next_id && !item.is_completed() && !item.skipped)
        {
            return Ok(Some(next.habit.clone()));
        }
        // Same routine, after the current habit in display order.
        let next_in_routine = board
            .iter()
            .skip(position + 1)
            .find(|item| {
                !item.is_completed()
                    && !item.skipped
                    && !current.routine.is_empty()
                    && item.habit.routine == current.routine
            })
            .map(|item| item.habit.clone());
        if next_in_routine.is_some() {
            return Ok(next_in_routine);
        }
        // If the habit has no routine, fall back to the very next unfinished
        // habit in the list so the user always gets a gentle suggestion.
        if current.routine.is_empty() {
            return Ok(board
                .iter()
                .skip(position + 1)
                .find(|item| !item.is_completed() && !item.skipped)
                .map(|item| item.habit.clone()));
        }
        Ok(None)
    }

    /// Evening checklist: the due habits of the `evening` routine, including
    /// their completion state, for the wind-down ritual before sleep.
    pub fn evening_ritual(
        &self,
        today: NaiveDate,
        week_start: DayOfWeek,
    ) -> AppResult<Vec<TodayHabit>> {
        Ok(self
            .today(today, week_start)?
            .into_iter()
            .filter(|item| item.habit.routine == "evening")
            .collect())
    }

    /// The next unfinished habit for right now: prefer an unfinished habit
    /// whose reminder time is at or after `now_time` (earliest first);
    /// otherwise the first unfinished habit in Today order.
    pub fn next_up(
        &self,
        today: NaiveDate,
        now_time: NaiveTime,
        week_start: DayOfWeek,
    ) -> AppResult<Option<Habit>> {
        let board = self.today(today, week_start)?;
        let mut upcoming: Vec<(NaiveTime, &Habit)> = Vec::new();
        for item in &board {
            if item.is_completed() || item.skipped {
                continue;
            }
            if let Some(time) = item
                .habit
                .reminder_times_on(today)
                .into_iter()
                .filter(|time| *time >= now_time)
                .min()
            {
                upcoming.push((time, &item.habit));
            }
        }
        upcoming.sort_by_key(|(time, _)| *time);
        if let Some((_, habit)) = upcoming.first() {
            return Ok(Some((*habit).clone()));
        }
        Ok(board
            .into_iter()
            .find(|item| !item.is_completed() && !item.skipped)
            .map(|item| item.habit))
    }

    /// "Сложный день": marks every due habit that has a minimal version as
    /// done at its minimum level. Returns how many habits were touched.
    pub fn log_minimum_all(&self, today: NaiveDate, week_start: DayOfWeek) -> AppResult<usize> {
        let board = self.today(today, week_start)?;
        let mut touched = 0;
        for item in board {
            if item.is_completed() || item.skipped {
                continue;
            }
            if let Some(min) = item.habit.min_amount {
                let already_minimum = item.entry.as_ref().is_some_and(|entry| entry.amount >= min);
                if !already_minimum {
                    self.log_minimum_habit(item.habit.id, today)?;
                    touched += 1;
                }
            }
        }
        Ok(touched)
    }

    /// Habits expected today with their entries and streaks.
    pub fn today(&self, today: NaiveDate, week_start: DayOfWeek) -> AppResult<Vec<TodayHabit>> {
        let global_pause = self.global_pause();
        let candidates: Vec<Habit> = self
            .habits
            .list(false)?
            .into_iter()
            .filter(|habit| habit.is_active_on(today))
            .collect();
        let mut schedules = std::collections::BTreeMap::new();
        for habit in &candidates {
            schedules.insert(habit.id, self.habits.schedule_versions(habit.id)?);
        }
        let habits: Vec<Habit> = candidates
            .into_iter()
            .filter(|habit| {
                let versions = schedules.get(&habit.id).map_or(&[][..], Vec::as_slice);
                habit.is_due_on_with(today, versions, global_pause)
            })
            .collect();
        let mut history = load_history(self.entries.as_ref(), &habits, today)?;
        let mut board = Vec::with_capacity(habits.len());
        for habit in habits {
            let entries = history.remove(&habit.id).unwrap_or_default();
            let versions = schedules.get(&habit.id).map_or(&[][..], Vec::as_slice);
            let (completed, relapsed, skipped) =
                streak_sets(&habit, &entries, today, versions, global_pause);
            let entry = entries.iter().find(|entry| entry.date == today).cloned();
            let due_on = |date: NaiveDate| habit.is_due_on_with(date, versions, global_pause);
            let streak =
                habit.streak_with_due(&completed, &relapsed, &skipped, today, week_start, &due_on);
            let skipped_today = entry.as_ref().is_some_and(|entry| entry.skipped);
            let target = habit.target_for(today);
            let amount = entry.as_ref().map_or(0.0, |entry| entry.amount);
            let ratio = if entry.as_ref().is_some_and(|entry| entry.completed) {
                1.0
            } else if entry.as_ref().is_none() || target <= 0.0 {
                0.0
            } else {
                match habit.direction {
                    HabitDirection::AtLeast => amount / target,
                    HabitDirection::AtMost => {
                        if amount <= target {
                            1.0
                        } else {
                            (target / amount).max(0.0)
                        }
                    }
                }
            };
            let progress_percent =
                ((ratio.clamp(0.0, 1.0)) * 100.0).round().clamp(0.0, 100.0) as u8;
            board.push(TodayHabit {
                habit,
                entry,
                current_streak: streak.current,
                longest_streak: streak.longest,
                streak_unit: streak.unit.unwrap_or(StreakUnit::Days),
                skipped: skipped_today,
                progress_percent,
            });
        }
        // Pinned habits first, then unfinished ones, then manual order. This
        // keeps the checkbox list calm: completed items sink to the bottom.
        board.sort_by(|a, b| {
            b.habit
                .pinned
                .cmp(&a.habit.pinned)
                .then_with(|| a.is_completed().cmp(&b.is_completed()))
                .then_with(|| a.habit.sort_order.cmp(&b.habit.sort_order))
                .then_with(|| b.habit.created_at.cmp(&a.habit.created_at))
        });
        Ok(board)
    }

    /// Habits with streaks as of `today`, in repository order.
    pub fn overview(
        &self,
        include_archived: bool,
        today: NaiveDate,
        week_start: DayOfWeek,
    ) -> AppResult<Vec<HabitOverview>> {
        let habits = self.habits.list(include_archived)?;
        let global_pause = self.global_pause();
        let mut history = load_history(self.entries.as_ref(), &habits, today)?;
        let mut schedules = std::collections::BTreeMap::new();
        for habit in &habits {
            schedules.insert(habit.id, self.habits.schedule_versions(habit.id)?);
        }
        let since_week_start =
            (today.weekday().num_days_from_monday() + 7 - week_start.index() as u32) % 7;
        let week_start_date = today - Days::new(u64::from(since_week_start));
        let result = habits
            .into_iter()
            .map(|habit| {
                let entries = history.remove(&habit.id).unwrap_or_default();
                let versions = schedules.get(&habit.id).map_or(&[][..], Vec::as_slice);
                let due_on = |date: NaiveDate| habit.is_due_on_with(date, versions, global_pause);
                let (completed, relapsed, skipped_set) =
                    streak_sets(&habit, &entries, today, versions, global_pause);
                let streak = habit.streak_with_due(
                    &completed,
                    &relapsed,
                    &skipped_set,
                    today,
                    week_start,
                    &due_on,
                );
                let total_completed = u32::try_from(completed.len()).unwrap_or(u32::MAX);
                let week_done = u32::try_from(
                    completed
                        .iter()
                        .filter(|date| **date >= week_start_date && **date <= today)
                        .count(),
                )
                .unwrap_or(u32::MAX);
                let mut goal_amount: f64 = entries
                    .iter()
                    .filter(|entry| !entry.skipped)
                    .map(|entry| entry.amount)
                    .sum();
                if habit.negative {
                    // Clean days include implicit past clean days and count as
                    // one unit of progress for "days without" and challenges.
                    goal_amount = f64::from(total_completed);
                }
                let (goal_forecast_date, goal_daily_rate) =
                    goal_forecast(&habit, &entries, goal_amount, today, &completed);
                let mut minimum_days = 0_u32;
                let mut stretch_days = 0_u32;
                let mut partial_days = 0_u32;
                let mut skipped_total = 0_u32;
                let mut difficulty_sum = 0.0_f64;
                let mut difficulty_count = 0_u32;
                let mut freezes_used_this_month = 0_u32;
                for entry in &entries {
                    if let Some(difficulty) = entry.difficulty {
                        difficulty_sum += f64::from(difficulty.value());
                        difficulty_count += 1;
                    }
                    if entry.skipped
                        && entry.skip_reason == "freeze"
                        && entry.date.year() == today.year()
                        && entry.date.month() == today.month()
                    {
                        freezes_used_this_month += 1;
                    }
                    if entry.skipped {
                        skipped_total += 1;
                        continue;
                    }
                    if entry.amount <= 0.0 && !entry.completed {
                        continue;
                    }
                    match habit.level_for(entry.date, entry.amount) {
                        HabitLevel::Stretch => stretch_days += 1,
                        HabitLevel::Minimum => minimum_days += 1,
                        HabitLevel::Partial => partial_days += 1,
                        HabitLevel::Normal | HabitLevel::None => {}
                    }
                }
                let window_start = today - Days::new(29);
                let window_end = today.max(habit.created_at.date_naive());
                let window_days = u64::try_from((window_end - window_start).num_days() + 1)
                    .unwrap_or(30)
                    .max(1);
                let mut expected_window = 0.0_f64;
                let mut completed_window = 0_u32;
                for offset in 0..window_days {
                    let date = window_start + Days::new(offset);
                    let planned = habit.is_due_on_with(date, versions, global_pause)
                        && !skipped_set.contains(&date);
                    if planned {
                        expected_window += 1.0;
                        if completed.contains(&date) {
                            completed_window += 1;
                        }
                    }
                }
                let stability_percent = if expected_window > 0.0 {
                    (f64::from(completed_window) / expected_window * 100.0).clamp(0.0, 100.0)
                } else {
                    0.0
                };
                let average_difficulty = if difficulty_count == 0 {
                    None
                } else {
                    Some(difficulty_sum / f64::from(difficulty_count))
                };
                HabitOverview {
                    stability_percent,
                    average_difficulty,
                    freezes_used_this_month,
                    week_quota: match habit.schedule {
                        HabitSchedule::TimesPerWeek { times } => Some(times),
                        _ => None,
                    },
                    has_entries: !entries.is_empty(),
                    total_completed,
                    week_done,
                    paused_until: habit.paused_until,
                    goal_total: habit.goal_total,
                    goal_amount,
                    challenge_days: habit.challenge_days,
                    challenge_done: total_completed,
                    goal_deadline: habit.goal_deadline,
                    goal_forecast_date,
                    goal_daily_rate,
                    skipped_total,
                    minimum_days,
                    stretch_days,
                    partial_days,
                    habit,
                    current_streak: streak.current,
                    longest_streak: streak.longest,
                    streak_unit: streak.unit.unwrap_or(StreakUnit::Days),
                }
            })
            .collect();
        Ok(result)
    }

    /// Logs progress. Logging the same day twice updates the entry.
    pub fn log_habit(
        &self,
        habit_id: HabitId,
        date: NaiveDate,
        amount: Option<f64>,
        note: &str,
    ) -> AppResult<HabitEntry> {
        self.log_habit_detailed(habit_id, date, amount, note, None, None)
    }

    /// Logs progress with optional subjective difficulty and the local UTC
    /// offset of the device at the moment of logging.
    pub fn log_habit_detailed(
        &self,
        habit_id: HabitId,
        date: NaiveDate,
        amount: Option<f64>,
        note: &str,
        difficulty: Option<HabitDifficulty>,
        timezone_offset_minutes: Option<i32>,
    ) -> AppResult<HabitEntry> {
        let habit = self.require_habit(habit_id)?;
        let now = self.clock.now_utc();
        let mut entry = if habit.negative && amount.is_none() {
            HabitEntry::clean_day(&habit, date, now)
        } else {
            let amount = amount.unwrap_or_else(|| habit.target_for(date));
            HabitEntry::log(&habit, date, amount, note, now)?
        };
        if let Some(difficulty) = difficulty {
            entry.set_difficulty(Some(difficulty));
        }
        entry.timezone_offset_minutes = timezone_offset_minutes;
        entry.updated_at = now;
        self.entries.upsert(&entry)?;
        self.entries
            .find(habit_id, date)?
            .ok_or_else(|| AppError::NotFound(format!("entry for habit {habit_id} on {date}")))
    }

    /// Changes the subjective difficulty of an existing entry.
    pub fn set_entry_difficulty(
        &self,
        habit_id: HabitId,
        date: NaiveDate,
        difficulty: Option<HabitDifficulty>,
    ) -> AppResult<HabitEntry> {
        let mut entry = self.entries.find(habit_id, date)?.ok_or_else(|| {
            AppError::invalid("Сначала отметьте привычку — затем можно оценить сложность.")
        })?;
        entry.set_difficulty(difficulty);
        entry.updated_at = self.clock.now_utc();
        self.entries.upsert(&entry)?;
        Ok(entry)
    }

    /// Marks a day as a streak freeze (excused miss with reason `freeze`).
    pub fn freeze_habit(&self, habit_id: HabitId, date: NaiveDate) -> AppResult<HabitEntry> {
        let habit = self.require_habit(habit_id)?;
        let now = self.clock.now_utc();
        let mut entry = HabitEntry::skip(&habit, date, "", now)?;
        entry.set_skip_reason("freeze")?;
        entry.updated_at = now;
        self.entries.upsert(&entry)?;
        self.entries
            .find(habit_id, date)?
            .ok_or_else(|| AppError::NotFound(format!("entry for habit {habit_id} on {date}")))
    }

    /// Updates the structured skip reason of an existing skipped entry.
    pub fn set_entry_skip_reason(
        &self,
        habit_id: HabitId,
        date: NaiveDate,
        reason: &str,
    ) -> AppResult<HabitEntry> {
        let mut entry = self.entries.find(habit_id, date)?.ok_or_else(|| {
            AppError::invalid("Сначала отметьте пропуск — затем можно указать причину.")
        })?;
        entry.set_skip_reason(reason)?;
        entry.updated_at = self.clock.now_utc();
        self.entries.upsert(&entry)?;
        Ok(entry)
    }

    /// Checkbox behaviour: removes a completed entry, otherwise logs the target.
    /// For a habit to give up the checkbox marks a clean day.
    pub fn toggle_habit(
        &self,
        habit_id: HabitId,
        date: NaiveDate,
    ) -> AppResult<Option<HabitEntry>> {
        self.toggle_habit_with_offset(habit_id, date, None)
    }

    /// Checkbox toggle that records the local UTC offset on new entries.
    pub fn toggle_habit_with_offset(
        &self,
        habit_id: HabitId,
        date: NaiveDate,
        offset_minutes: Option<i32>,
    ) -> AppResult<Option<HabitEntry>> {
        if let Some(entry) = self.entries.find(habit_id, date)?
            && (entry.completed || entry.skipped)
        {
            self.entries.delete(habit_id, date)?;
            return Ok(None);
        }
        Ok(Some(self.log_habit_detailed(
            habit_id,
            date,
            None,
            "",
            None,
            offset_minutes,
        )?))
    }

    /// Marks the day as skipped (excused): keeps the streak alive.
    pub fn skip_habit(
        &self,
        habit_id: HabitId,
        date: NaiveDate,
        note: &str,
    ) -> AppResult<HabitEntry> {
        let habit = self.require_habit(habit_id)?;
        let entry = HabitEntry::skip(&habit, date, note, self.clock.now_utc())?;
        self.entries.upsert(&entry)?;
        self.entries
            .find(habit_id, date)?
            .ok_or_else(|| AppError::NotFound(format!("entry for habit {habit_id} on {date}")))
    }

    /// Updates the note of an existing entry for the day.
    pub fn set_entry_note(
        &self,
        habit_id: HabitId,
        date: NaiveDate,
        note: &str,
    ) -> AppResult<HabitEntry> {
        let mut entry = self.entries.find(habit_id, date)?.ok_or_else(|| {
            AppError::invalid("Сначала отметьте привычку — затем можно добавить заметку.")
        })?;
        entry.set_note(note)?;
        self.entries.upsert(&entry)?;
        self.entries
            .find(habit_id, date)?
            .ok_or_else(|| AppError::NotFound(format!("entry for habit {habit_id} on {date}")))
    }

    /// Full history of one habit, oldest first (used by the detail panel).
    pub fn entries_for_habit(&self, id: HabitId) -> AppResult<Vec<HabitEntry>> {
        Ok(self.entries.list_for_habit(id)?)
    }

    pub fn unlog_habit(&self, habit_id: HabitId, date: NaiveDate) -> AppResult<bool> {
        Ok(self.entries.delete(habit_id, date)?)
    }

    pub fn entry_for(&self, habit_id: HabitId, date: NaiveDate) -> AppResult<Option<HabitEntry>> {
        Ok(self.entries.find(habit_id, date)?)
    }

    fn require_habit(&self, id: HabitId) -> AppResult<Habit> {
        self.habits
            .find(id)?
            .ok_or_else(|| AppError::NotFound(format!("habit {id}")))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chrono::{NaiveDate, TimeZone, Utc};
    use habits_domain::days::DayOfWeek;

    use super::*;
    use crate::test_support::{FakeHabitEntryRepository, FakeHabitRepository, fake_clock};

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn service() -> (
        HabitService,
        Arc<FakeHabitRepository>,
        Arc<FakeHabitEntryRepository>,
    ) {
        let habits = Arc::new(FakeHabitRepository::default());
        let entries = Arc::new(FakeHabitEntryRepository::default());
        let clock = fake_clock(
            Utc.with_ymd_and_hms(2026, 2, 2, 10, 0, 0).unwrap(),
            date(2026, 2, 2),
        );
        (
            HabitService::new(habits.clone(), entries.clone(), clock),
            habits,
            entries,
        )
    }

    fn weekly_habit() -> NewHabit {
        let mut command = NewHabit::simple("Чтение");
        command.schedule = HabitSchedule::weekdays([DayOfWeek::Monday]).unwrap();
        command.target = 2.0;
        command
    }

    #[test]
    fn create_validates_and_persists() {
        let (service, habits, _) = service();
        let habit = service.create_habit(weekly_habit()).unwrap();
        assert_eq!(habit.name.as_str(), "Чтение");
        assert_eq!(habits.habits.lock().unwrap().len(), 1);

        let mut invalid = NewHabit::simple("   ");
        invalid.target = 1.0;
        assert!(matches!(
            service.create_habit(invalid),
            Err(AppError::Domain(_))
        ));

        let mut invalid_target = NewHabit::simple("Бег");
        invalid_target.target = 0.0;
        assert!(matches!(
            service.create_habit(invalid_target),
            Err(AppError::Domain(_))
        ));
    }

    #[test]
    fn logging_twice_updates_the_same_day() {
        let (service, _, entries) = service();
        let habit = service.create_habit(weekly_habit()).unwrap();
        let first = service
            .log_habit(habit.id, date(2026, 2, 2), Some(1.0), "часть")
            .unwrap();
        assert!(!first.completed);
        let second = service
            .log_habit(habit.id, date(2026, 2, 2), Some(2.0), "готово")
            .unwrap();
        assert!(second.completed);
        assert_eq!(entries.entries.lock().unwrap().len(), 1);
    }

    #[test]
    fn toggle_logs_target_then_removes() {
        let (service, _, _) = service();
        let habit = service.create_habit(weekly_habit()).unwrap();
        service
            .log_habit(habit.id, date(2026, 2, 2), Some(1.0), "")
            .unwrap();

        let completed = service
            .toggle_habit(habit.id, date(2026, 2, 2))
            .unwrap()
            .unwrap();
        assert!(completed.completed);
        assert!(
            service
                .toggle_habit(habit.id, date(2026, 2, 2))
                .unwrap()
                .is_none()
        );
        assert!(
            service
                .entry_for(habit.id, date(2026, 2, 2))
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn today_board_filters_schedule_and_computes_streak() {
        let (service, _, _) = service();
        let habit = service.create_habit(weekly_habit()).unwrap();
        service
            .log_habit(habit.id, date(2026, 2, 2), None, "")
            .unwrap();

        let monday = service.today(date(2026, 2, 2), DayOfWeek::Monday).unwrap();
        assert_eq!(monday.len(), 1);
        assert!(monday[0].is_completed());
        assert_eq!(monday[0].current_streak, 1);

        let tuesday = service.today(date(2026, 2, 3), DayOfWeek::Monday).unwrap();
        assert_eq!(tuesday, Vec::new());
    }

    #[test]
    fn archive_hides_from_list_and_today() {
        let (service, _, _) = service();
        let habit = service.create_habit(weekly_habit()).unwrap();
        service.archive_habit(habit.id).unwrap();
        assert_eq!(service.list_habits(false).unwrap(), Vec::new());
        assert_eq!(service.list_habits(true).unwrap().len(), 1);
        assert_eq!(
            service.today(date(2026, 2, 2), DayOfWeek::Monday).unwrap(),
            Vec::new()
        );
        service.unarchive_habit(habit.id).unwrap();
        assert_eq!(service.list_habits(false).unwrap().len(), 1);
    }

    #[test]
    fn update_habit_changes_fields_and_keeps_history() {
        let (service, _, entries) = service();
        let habit = service.create_habit(weekly_habit()).unwrap();
        let _ = service
            .log_habit(habit.id, date(2026, 2, 2), Some(2.0), "ok")
            .unwrap();

        let mut edited = NewHabit::simple("  Утреннее чтение ");
        edited.target = 3.0;
        edited.unit = "стр.".into();
        edited.category = "Развитие".into();
        edited.description = "20 минут".into();
        edited.color = "#34C759".into();
        edited.reminder = Some(NaiveTime::from_hms_opt(8, 15, 0).unwrap());
        edited.schedule = HabitSchedule::times_per_week(4).unwrap();
        let updated = service.update_habit(habit.id, edited).unwrap();

        assert_eq!(updated.id, habit.id);
        assert_eq!(updated.name.as_str(), "Утреннее чтение");
        assert_eq!(updated.target.value(), 3.0);
        assert_eq!(updated.unit, "стр.");
        assert_eq!(updated.category, "Развитие");
        assert_eq!(updated.color, "#34C759");
        assert_eq!(
            updated.reminder,
            Some(NaiveTime::from_hms_opt(8, 15, 0).unwrap())
        );
        assert_eq!(updated.created_at, habit.created_at);
        assert_eq!(entries.entries.lock().unwrap().len(), 1);
    }

    #[test]
    fn update_habit_rejects_invalid_input_without_changing_stored_habit() {
        let (service, _, _) = service();
        let habit = service.create_habit(weekly_habit()).unwrap();
        let mut bad = NewHabit::simple("Новое имя");
        bad.color = "not-a-color".into();
        assert!(service.update_habit(habit.id, bad).is_err());
        assert_eq!(
            service.list_habits(true).unwrap()[0].name.as_str(),
            "Чтение"
        );
    }

    #[test]
    fn only_empty_habits_can_be_deleted() {
        let (service, _, _) = service();
        let empty = service.create_habit(NewHabit::simple("Пустая")).unwrap();
        service.delete_habit(empty.id).unwrap();
        assert_eq!(service.list_habits(true).unwrap().len(), 0);

        let used = service
            .create_habit(NewHabit::simple("С историей"))
            .unwrap();
        service
            .log_habit(used.id, date(2026, 2, 2), None, "")
            .unwrap();
        let error = service.delete_habit(used.id).unwrap_err();
        assert!(error.user_message().contains("архив"));
        assert_eq!(service.list_habits(true).unwrap().len(), 1);
    }

    #[test]
    fn increment_habit_accumulates_units_until_target() {
        let (service, _, _) = service();
        let mut command = NewHabit::simple("Вода");
        command.target = 3.0;
        let habit = service.create_habit(command).unwrap();
        let day = date(2026, 2, 2);

        let first = service.increment_habit(habit.id, day).unwrap();
        assert_eq!(first.amount, 1.0);
        assert!(!first.completed);
        let second = service.increment_habit(habit.id, day).unwrap();
        assert_eq!(second.amount, 2.0);
        let third = service.increment_habit(habit.id, day).unwrap();
        assert_eq!(third.amount, 3.0);
        assert!(third.completed);
        let fourth = service.increment_habit(habit.id, day).unwrap();
        assert_eq!(fourth.amount, 4.0);
        assert!(fourth.completed);
    }

    #[test]
    fn today_puts_pinned_and_unfinished_habits_first() {
        let habits = Arc::new(FakeHabitRepository::default());
        let entries = Arc::new(FakeHabitEntryRepository::default());
        let clock = fake_clock(
            Utc.with_ymd_and_hms(2026, 2, 2, 10, 0, 0).unwrap(),
            date(2026, 2, 2),
        );
        let service = HabitService::new(habits.clone(), entries.clone(), clock);

        let done = service.create_habit(NewHabit::simple("Сделано")).unwrap();
        let _ = service.create_habit(NewHabit::simple("Открыто")).unwrap();
        let pinned = service
            .create_habit(NewHabit::simple("Закреплено"))
            .unwrap();
        service
            .log_habit(done.id, date(2026, 2, 2), None, "")
            .unwrap();
        service.set_pinned(pinned.id, true).unwrap();

        let order: Vec<String> = service
            .today(date(2026, 2, 2), DayOfWeek::Monday)
            .unwrap()
            .into_iter()
            .map(|item| item.habit.name.to_string())
            .collect();
        assert_eq!(order, vec!["Закреплено", "Открыто", "Сделано"]);
        assert!(service.list_habits(false).unwrap()[0].pinned);
        let _ = done.id;
    }

    #[test]
    fn overview_reports_totals_weekly_progress_and_entries() {
        use chrono::TimeZone as _;

        let habits = Arc::new(FakeHabitRepository::default());
        let entries = Arc::new(FakeHabitEntryRepository::default());
        let clock = fake_clock(
            Utc.with_ymd_and_hms(2026, 2, 4, 10, 0, 0).unwrap(),
            date(2026, 2, 4),
        );
        let service = HabitService::new(habits.clone(), entries, clock);
        let mut command = NewHabit::simple("Спорт");
        command.schedule = HabitSchedule::times_per_week(3).unwrap();
        let habit = service.create_habit(command).unwrap();
        // Backdate creation so entries from the start of the week count.
        habits.habits.lock().unwrap()[0].created_at =
            Utc.with_ymd_and_hms(2026, 1, 1, 9, 0, 0).unwrap();
        // Week of Feb 2..8: two completions.
        service
            .log_habit(habit.id, date(2026, 2, 2), None, "")
            .unwrap();
        service
            .log_habit(habit.id, date(2026, 2, 3), None, "")
            .unwrap();

        let overview = service
            .overview(true, date(2026, 2, 4), DayOfWeek::Monday)
            .unwrap();
        let item = &overview[0];
        assert_eq!(item.total_completed, 2);
        assert_eq!(item.week_done, 2);
        assert_eq!(item.week_quota, Some(3));
        assert!(item.has_entries);
    }

    #[test]
    fn update_habit_logs_goal_and_schedule_history() {
        let (service, _, _) = service();
        let habit = service.create_habit(weekly_habit()).unwrap();
        let mut edited = NewHabit::simple("Чтение");
        edited.target = 4.0;
        edited.schedule = HabitSchedule::every_n_days(3, date(2026, 2, 2)).unwrap();
        edited.min_amount = Some(2.0);
        edited.stretch_amount = Some(6.0);
        service.update_habit(habit.id, edited).unwrap();
        let history = service.history_for_habit(habit.id, 20).unwrap();
        let fields: Vec<&str> = history.iter().map(|change| change.field.as_str()).collect();
        assert!(fields.contains(&"Цель"), "{fields:?}");
        assert!(fields.contains(&"Расписание"), "{fields:?}");
        assert!(fields.contains(&"Минимальная версия"), "{fields:?}");
        assert!(fields.contains(&"Сверх цели"), "{fields:?}");
        let target_change = history.iter().find(|c| c.field == "Цель").unwrap();
        assert!(target_change.new_value.contains('4'));
    }

    #[test]
    fn adjust_target_changes_goal_clamps_levels_and_logs() {
        let (service, _, _) = service();
        let mut command = NewHabit::simple("Вода");
        command.target = 8.0;
        let habit = service.create_habit(command).unwrap();
        let mut extended = NewHabit::simple("Вода");
        extended.target = 8.0;
        extended.min_amount = Some(4.0);
        extended.stretch_amount = None;
        service.update_habit(habit.id, extended).unwrap();
        let updated = service.adjust_target(habit.id, 3.0).unwrap();
        assert!((updated.target.value() - 3.0).abs() < 1e-9);
        assert_eq!(updated.min_amount, Some(3.0));
    }

    #[test]
    fn minimum_level_keeps_streak_but_is_not_full_completion() {
        let (service, _, _) = service();
        let mut command = NewHabit::simple("Спорт");
        command.target = 10.0;
        let habit = service.create_habit(command).unwrap();
        let mut extended = NewHabit::simple("Спорт");
        extended.target = 10.0;
        extended.min_amount = Some(3.0);
        service.update_habit(habit.id, extended).unwrap();
        let day = date(2026, 2, 2);
        let entry = service.log_minimum_habit(habit.id, day).unwrap();
        assert!((entry.amount - 3.0).abs() < 1e-9);
        assert!(!entry.completed);
        let board = service.today(day, DayOfWeek::Monday).unwrap();
        assert_eq!(board.len(), 1);
        assert!(!board[0].is_completed());
        assert_eq!(board[0].current_streak, 1, "minimum keeps the streak alive");
        let overview = service.overview(false, day, DayOfWeek::Monday).unwrap();
        assert_eq!(overview[0].minimum_days, 1);
        assert_eq!(overview[0].total_completed, 1);
        // Without a minimum configured the action is rejected clearly.
        let plain = service
            .create_habit(NewHabit::simple("Без минимума"))
            .unwrap();
        assert!(service.log_minimum_habit(plain.id, day).is_err());
    }

    #[test]
    fn decrement_removes_units_and_deletes_at_zero() {
        let (service, _, _) = service();
        let mut command = NewHabit::simple("Вода");
        command.target = 3.0;
        let habit = service.create_habit(command).unwrap();
        let day = date(2026, 2, 2);
        service.increment_habit(habit.id, day).unwrap();
        service.increment_habit(habit.id, day).unwrap();
        let after = service.decrement_habit(habit.id, day).unwrap().unwrap();
        assert!((after.amount - 1.0).abs() < 1e-9);
        assert!(service.decrement_habit(habit.id, day).unwrap().is_none());
        assert!(service.entry_for(habit.id, day).unwrap().is_none());
    }

    #[test]
    fn cumulative_goal_forecast_appears_after_progress() {
        let (service, habits, _) = service();
        let mut command = NewHabit::simple("Книги");
        command.target = 1.0;
        command.goal_total = Some(10.0);
        command.goal_deadline = Some(date(2026, 3, 1));
        let habit = service.create_habit(command).unwrap();
        // The habit has been tracked for exactly four days (Jan 30 .. Feb 2),
        // so the recent pace is 4 units / 4 days = 1 per day.
        habits.habits.lock().unwrap()[0].created_at =
            Utc.with_ymd_and_hms(2026, 1, 30, 9, 0, 0).unwrap();
        for offset in 0..4 {
            service
                .log_habit(
                    habit.id,
                    date(2026, 2, 2) - Days::new(offset),
                    Some(1.0),
                    "",
                )
                .unwrap();
        }
        let overview = service
            .overview(false, date(2026, 2, 2), DayOfWeek::Monday)
            .unwrap();
        let item = &overview[0];
        assert_eq!(item.goal_deadline, Some(date(2026, 3, 1)));
        assert!(item.goal_daily_rate > 0.0);
        let forecast = item.goal_forecast_date.expect("forecast date");
        assert!(forecast > date(2026, 2, 2));
        // 4 of 10 done at 1/day → 6 days left.
        assert_eq!(forecast, date(2026, 2, 8));
    }

    #[test]
    fn difficulty_suggestion_raises_after_consistent_success_and_lowers_after_misses() {
        let habits = Arc::new(FakeHabitRepository::default());
        let entries = Arc::new(FakeHabitEntryRepository::default());
        let today = date(2026, 2, 15);
        let clock = fake_clock(Utc.with_ymd_and_hms(2026, 2, 15, 10, 0, 0).unwrap(), today);
        let service = HabitService::new(habits.clone(), entries.clone(), clock);
        let mut command = NewHabit::simple("Чтение");
        command.target = 20.0;
        let habit = service.create_habit(command).unwrap();
        habits.habits.lock().unwrap()[0].created_at =
            Utc.with_ymd_and_hms(2026, 1, 1, 9, 0, 0).unwrap();
        // 14 successful days → raise.
        for offset in 0..14 {
            let day = today - Days::new(offset);
            entries.entries.lock().unwrap().push(
                HabitEntry::log(&habits.habits.lock().unwrap()[0], day, 20.0, "", Utc::now())
                    .unwrap(),
            );
        }
        let suggestion = service
            .difficulty_suggestion(habit.id, today)
            .unwrap()
            .expect("raise suggestion");
        assert!(suggestion.is_raise());
        assert!(suggestion.suggested_target > 20.0);
        assert_eq!(suggestion.due_days, 14);

        // A second habit missed almost every day → lower.
        let mut tough = NewHabit::simple("Бег");
        tough.target = 10.0;
        let tough_habit = service.create_habit(tough).unwrap();
        habits.habits.lock().unwrap().iter_mut().for_each(|h| {
            if h.id == tough_habit.id {
                h.created_at = Utc.with_ymd_and_hms(2026, 1, 1, 9, 0, 0).unwrap();
            }
        });
        let tough_full = habits
            .habits
            .lock()
            .unwrap()
            .iter()
            .find(|h| h.id == tough_habit.id)
            .cloned()
            .unwrap();
        entries.entries.lock().unwrap().push(
            HabitEntry::log(&tough_full, today - Days::new(1), 10.0, "", Utc::now()).unwrap(),
        );
        let lower = service
            .difficulty_suggestion(tough_habit.id, today)
            .unwrap()
            .expect("lower suggestion");
        assert!(!lower.is_raise());
        assert!(lower.suggested_target < 10.0);
        assert!(lower.suggested_target >= 1.0);
    }

    #[test]
    fn negative_habit_counts_clean_days_and_resets_on_lapse() {
        let habits = Arc::new(FakeHabitRepository::default());
        let entries = Arc::new(FakeHabitEntryRepository::default());
        let clock = fake_clock(
            Utc.with_ymd_and_hms(2026, 2, 2, 10, 0, 0).unwrap(),
            date(2026, 2, 2),
        );
        let service = HabitService::new(habits.clone(), entries.clone(), clock);
        let mut command = NewHabit::simple("Без сахара");
        command.negative = true;
        let habit = service.create_habit(command).unwrap();
        // The habit exists since Feb 1 so Feb 1 and Feb 2 are both due days.
        habits.habits.lock().unwrap()[0].created_at =
            Utc.with_ymd_and_hms(2026, 2, 1, 9, 0, 0).unwrap();
        let day1 = date(2026, 2, 1);
        let day2 = date(2026, 2, 2);
        let day3 = date(2026, 2, 3);
        // Clean day 1: checkbox logs a clean day with amount 0.
        let entry = service.toggle_habit(habit.id, day1).unwrap().unwrap();
        assert!(entry.completed);
        assert!(entry.amount.abs() < 1e-9);
        // No mark on day 2 still counts as a clean past day.
        let board = service.today(day3, DayOfWeek::Monday).unwrap();
        assert_eq!(board[0].current_streak, 2, "day1 + unmarked clean day2");
        // A lapse today resets the current streak immediately.
        service.log_habit(habit.id, day3, Some(1.0), "").unwrap();
        let board = service.today(day3, DayOfWeek::Monday).unwrap();
        assert_eq!(board[0].current_streak, 0);
        assert!(!board[0].is_completed());
        let overview = service.overview(false, day3, DayOfWeek::Monday).unwrap();
        assert_eq!(overview[0].total_completed, 2);
        assert!(!entries.entries.lock().unwrap().is_empty());
        let _ = day2;
    }

    #[test]
    fn next_action_suggests_next_unfinished_habit_in_routine() {
        let (service, _, _) = service();
        let mut first = NewHabit::simple("Зарядка");
        first.routine = "morning".into();
        let mut second = NewHabit::simple("Душ");
        second.routine = "morning".into();
        let mut evening = NewHabit::simple("Чтение");
        evening.routine = "evening".into();
        let first = service.create_habit(first).unwrap();
        let second = service.create_habit(second).unwrap();
        let _evening = service.create_habit(evening).unwrap();
        // Manual order: first, second, evening.
        let next = service
            .next_action_after(first.id, date(2026, 2, 2), DayOfWeek::Monday)
            .unwrap()
            .expect("next habit");
        assert_eq!(next.id, second.id);
        // After the last habit of the routine there is no suggestion.
        let none = service
            .next_action_after(second.id, date(2026, 2, 2), DayOfWeek::Monday)
            .unwrap();
        assert!(none.is_none());
    }

    #[test]
    fn reorder_habit_moves_inside_group_and_persists_order() {
        let (service, _, _) = service();
        let a = service.create_habit(NewHabit::simple("Первая")).unwrap();
        let b = service.create_habit(NewHabit::simple("Вторая")).unwrap();
        let c = service.create_habit(NewHabit::simple("Третья")).unwrap();
        let names = |service: &HabitService| -> Vec<String> {
            service
                .list_habits(false)
                .unwrap()
                .into_iter()
                .map(|habit| habit.name.to_string())
                .collect()
        };
        assert_eq!(names(&service), vec!["Первая", "Вторая", "Третья"]);
        assert!(service.reorder_habit(c.id, -1).unwrap());
        assert_eq!(names(&service), vec!["Первая", "Третья", "Вторая"]);
        assert!(!service.reorder_habit(a.id, -1).unwrap());
        assert!(!service.reorder_habit(b.id, 1).unwrap());
    }

    #[test]
    fn next_habit_link_is_validated_and_saved() {
        let (service, habits, _) = service();
        let first = service.create_habit(NewHabit::simple("Зарядка")).unwrap();
        let mut second = NewHabit::simple("Душ");
        second.next_habit_id = Some(first.id);
        let second = service.create_habit(second).unwrap();
        assert_eq!(second.next_habit_id, Some(first.id));
        assert_eq!(
            habits
                .habits
                .lock()
                .unwrap()
                .iter()
                .find(|h| h.id == second.id)
                .unwrap()
                .next_habit_id,
            Some(first.id)
        );

        // Self-reference and unknown targets are rejected without writing.
        let mut self_link = NewHabit::simple("Йога");
        self_link.next_habit_id = Some(first.id);
        let created = service.create_habit(self_link.clone()).unwrap();
        let mut update = self_link;
        update.next_habit_id = Some(created.id);
        let error = service.update_habit(created.id, update).unwrap_err();
        assert!(error.user_message().contains("сама для себя"));

        let mut dangling = NewHabit::simple("Медитация");
        dangling.next_habit_id = Some(HabitId::new());
        let error = service.create_habit(dangling).unwrap_err();
        assert!(error.user_message().contains("не найдена"));
        assert_eq!(habits.habits.lock().unwrap().len(), 3);

        // Clearing the link works and an edit keeps a valid link.
        let mut cleared = NewHabit::simple("Душ");
        cleared.next_habit_id = None;
        let updated = service.update_habit(second.id, cleared).unwrap();
        assert_eq!(updated.next_habit_id, None);
    }

    #[test]
    fn unknown_habit_reports_not_found() {
        let (service, _, _) = service();
        let error = service
            .log_habit(HabitId::new(), date(2026, 2, 2), None, "")
            .unwrap_err();
        assert!(matches!(error, AppError::NotFound(_)));
    }

    #[test]
    fn new_schedules_context_and_reminders_are_stored() {
        let (service, _, _) = service();
        let mut command = NewHabit::simple("Экран");
        command.schedule = HabitSchedule::times_per_month(8).unwrap();
        command.direction = HabitDirection::AtMost;
        command.start_date = Some(date(2026, 2, 2));
        command.end_date = Some(date(2026, 3, 31));
        command.motivation = "Меньше ленты".into();
        command.cue = "После ужина".into();
        command.if_then = "Если скучно, то прогулка".into();
        command.reminders = vec![HabitReminder {
            time: NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
            days: 0x1F,
            enabled: true,
            label: "Утро".into(),
        }];
        let habit = service.create_habit(command).unwrap();
        assert_eq!(habit.direction, HabitDirection::AtMost);
        assert_eq!(habit.motivation, "Меньше ленты");
        assert_eq!(habit.cue, "После ужина");
        assert_eq!(habit.if_then, "Если скучно, то прогулка");
        assert_eq!(habit.reminders.len(), 1);
        assert_eq!(habit.start_date, Some(date(2026, 2, 2)));
        assert_eq!(habit.end_date, Some(date(2026, 3, 31)));
        // Invalid period is rejected atomically.
        let mut bad = NewHabit::simple("Плохая");
        bad.start_date = Some(date(2026, 2, 2));
        bad.end_date = Some(date(2026, 1, 1));
        assert!(service.create_habit(bad).is_err());
    }

    #[test]
    fn duplicate_copies_settings_without_history() {
        let (service, _, entries) = service();
        let mut command = NewHabit::simple("Вода");
        command.target = 8.0;
        command.motivation = "Здоровье".into();
        let original = service.create_habit(command).unwrap();
        service
            .log_habit(original.id, date(2026, 2, 2), None, "")
            .unwrap();
        let copy = service.duplicate_habit(original.id).unwrap();
        assert_ne!(copy.id, original.id);
        assert!(copy.name.as_str().contains("копия"));
        assert_eq!(copy.target.value(), 8.0);
        assert_eq!(copy.motivation, "Здоровье");
        assert_eq!(service.entries_for_habit(copy.id).unwrap().len(), 0);
        assert_eq!(entries.entries.lock().unwrap().len(), 1);
    }

    #[test]
    fn next_habit_cycle_of_any_length_is_rejected() {
        let (service, _, _) = service();
        let a = service.create_habit(NewHabit::simple("A")).unwrap();
        let mut b_command = NewHabit::simple("B");
        b_command.next_habit_id = Some(a.id);
        let b = service.create_habit(b_command).unwrap();
        let c = service.create_habit(NewHabit::simple("C")).unwrap();
        let mut update_b = NewHabit::simple("B");
        update_b.next_habit_id = Some(c.id);
        service.update_habit(b.id, update_b).unwrap();
        // A -> B -> C -> A would close a three-habit cycle.
        let mut update_a = NewHabit::simple("A");
        update_a.next_habit_id = Some(b.id);
        service.update_habit(a.id, update_a).unwrap();
        let mut update_c = NewHabit::simple("C");
        update_c.next_habit_id = Some(a.id);
        let error = service.update_habit(c.id, update_c).unwrap_err();
        assert!(error.user_message().contains("цикл"));
    }

    #[test]
    fn global_pause_applies_to_all_active_habits() {
        let (service, _, _) = service();
        let a = service.create_habit(NewHabit::simple("A")).unwrap();
        let b = service.create_habit(NewHabit::simple("B")).unwrap();
        let until = date(2026, 2, 10);
        assert_eq!(service.apply_global_pause(Some(until)).unwrap(), 2);
        assert_eq!(service.get_habit(a.id).unwrap().paused_until, Some(until));
        assert_eq!(service.get_habit(b.id).unwrap().paused_until, Some(until));
        assert_eq!(service.apply_global_pause(None).unwrap(), 2);
        assert_eq!(service.get_habit(a.id).unwrap().paused_until, None);
    }

    #[test]
    fn detailed_logging_tracks_events_difficulty_and_freezes() {
        let (service, _, _) = service();
        let mut command = NewHabit::simple("Вода");
        command.target = 3.0;
        let habit = service.create_habit(command).unwrap();
        let day = date(2026, 2, 2);
        for _ in 0..3 {
            service.increment_habit(habit.id, day).unwrap();
        }
        let entry = service.entry_for(habit.id, day).unwrap().unwrap();
        assert_eq!(entry.events.len(), 3);
        assert_eq!(
            entry.events.iter().map(|event| event.delta).sum::<f64>(),
            3.0
        );
        let rated = service
            .set_entry_difficulty(habit.id, day, Some(HabitDifficulty::Hard))
            .unwrap();
        assert_eq!(rated.difficulty, Some(HabitDifficulty::Hard));
        let overview = service
            .overview(true, day, DayOfWeek::Monday)
            .unwrap()
            .remove(0);
        assert_eq!(overview.average_difficulty, Some(3.0));
        assert!(overview.stability_percent > 0.0);

        let frozen = service.freeze_habit(habit.id, day).unwrap();
        assert!(frozen.skipped);
        assert_eq!(frozen.skip_reason, "freeze");
        let overview = service
            .overview(true, day, DayOfWeek::Monday)
            .unwrap()
            .remove(0);
        assert_eq!(overview.freezes_used_this_month, 1);
    }

    #[test]
    fn evening_ritual_next_up_and_minimum_day_helpers() {
        let (service, _, _) = service();
        let mut morning = NewHabit::simple("Зарядка");
        morning.routine = "morning".into();
        morning.reminder = Some(NaiveTime::from_hms_opt(7, 0, 0).unwrap());
        let morning = service.create_habit(morning).unwrap();
        let mut evening = NewHabit::simple("Дневник");
        evening.routine = "evening".into();
        evening.min_amount = Some(1.0);
        evening.target = 3.0;
        evening.reminder = Some(NaiveTime::from_hms_opt(21, 30, 0).unwrap());
        let evening = service.create_habit(evening).unwrap();
        let day = date(2026, 2, 2);

        let ritual = service.evening_ritual(day, DayOfWeek::Monday).unwrap();
        assert_eq!(ritual.len(), 1);
        assert_eq!(ritual[0].habit.id, evening.id);

        // At 08:00 the evening reminder is next; at 21:40 both passed, so the
        // first unfinished habit in order is suggested.
        let next = service
            .next_up(
                day,
                NaiveTime::from_hms_opt(8, 0, 0).unwrap(),
                DayOfWeek::Monday,
            )
            .unwrap()
            .unwrap();
        assert_eq!(next.id, evening.id);
        service.log_habit(morning.id, day, None, "").unwrap();
        let next = service
            .next_up(
                day,
                NaiveTime::from_hms_opt(21, 40, 0).unwrap(),
                DayOfWeek::Monday,
            )
            .unwrap()
            .unwrap();
        assert_eq!(next.id, evening.id);

        // One-button "hard day": only habits with a minimum version are marked.
        assert_eq!(service.log_minimum_all(day, DayOfWeek::Monday).unwrap(), 1);
        let entry = service.entry_for(evening.id, day).unwrap().unwrap();
        assert_eq!(entry.amount, 1.0);
        assert!(!entry.completed);
        assert_eq!(service.log_minimum_all(day, DayOfWeek::Monday).unwrap(), 0);
    }

    #[test]
    fn detailed_log_keeps_difficulty_and_timezone_offset() {
        let (service, _, _) = service();
        let habit = service.create_habit(NewHabit::simple("Бег")).unwrap();
        let day = date(2026, 2, 2);
        let entry = service
            .log_habit_detailed(
                habit.id,
                day,
                None,
                "",
                Some(HabitDifficulty::Easy),
                Some(180),
            )
            .unwrap();
        assert_eq!(entry.difficulty, Some(HabitDifficulty::Easy));
        assert_eq!(entry.timezone_offset_minutes, Some(180));
    }
}
