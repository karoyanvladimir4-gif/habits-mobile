use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Datelike as _, NaiveDate, NaiveTime, Utc};
use serde::{Deserialize, Serialize};

use crate::days::DayOfWeek;
use crate::error::DomainError;
use crate::ids::HabitId;
use crate::range::DateRange;
use crate::streak::{self, StreakSummary};
use crate::values::{HabitName, TargetAmount, is_hex_color, optional_text, validated_text};

pub const DEFAULT_HABIT_COLOR: &str = "#C0491F";

/// Repetition rule of a habit.
///
/// Invariants are checked by [`HabitSchedule::validate`], which is called by
/// [`Habit::new`] and [`Habit::set_schedule`]. The enum is serialised as tagged
/// JSON so that new variants can be added without ambiguity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HabitSchedule {
    /// Every calendar day.
    Daily,
    /// Only on the selected weekdays (at least one).
    Weekdays { days: BTreeSet<DayOfWeek> },
    /// A flexible quota: `times` completions per calendar week.
    TimesPerWeek { times: u8 },
    /// Every `interval` days, counted from `anchor`.
    EveryNDays { interval: u16, anchor: NaiveDate },
    /// On the selected days of the calendar month (`1..=31`); months without
    /// that day simply skip it (e.g. the 31st in February).
    MonthDays { days: BTreeSet<u8> },
    /// A flexible monthly quota: `times` completions per calendar month.
    TimesPerMonth { times: u8 },
    /// The Nth weekday of every month, e.g. the first Monday (`ordinal = 1`)
    /// or the last Friday (`ordinal = -1`). A 5th weekday simply skips months
    /// that do not have it.
    NthWeekdayOfMonth { ordinal: i8, weekday: DayOfWeek },
}

impl HabitSchedule {
    pub fn weekdays(days: impl IntoIterator<Item = DayOfWeek>) -> Result<Self, DomainError> {
        let schedule = Self::Weekdays {
            days: days.into_iter().collect(),
        };
        schedule.validate()?;
        Ok(schedule)
    }

    pub fn times_per_week(times: u8) -> Result<Self, DomainError> {
        let schedule = Self::TimesPerWeek { times };
        schedule.validate()?;
        Ok(schedule)
    }

    pub fn every_n_days(interval: u16, anchor: NaiveDate) -> Result<Self, DomainError> {
        let schedule = Self::EveryNDays { interval, anchor };
        schedule.validate()?;
        Ok(schedule)
    }

    pub fn month_days(days: impl IntoIterator<Item = u8>) -> Result<Self, DomainError> {
        let schedule = Self::MonthDays {
            days: days.into_iter().collect(),
        };
        schedule.validate()?;
        Ok(schedule)
    }

    pub fn times_per_month(times: u8) -> Result<Self, DomainError> {
        let schedule = Self::TimesPerMonth { times };
        schedule.validate()?;
        Ok(schedule)
    }

    pub fn nth_weekday_of_month(ordinal: i8, weekday: DayOfWeek) -> Result<Self, DomainError> {
        let schedule = Self::NthWeekdayOfMonth { ordinal, weekday };
        schedule.validate()?;
        Ok(schedule)
    }

    pub fn validate(&self) -> Result<(), DomainError> {
        match self {
            Self::Weekdays { days } if days.is_empty() => Err(DomainError::InvalidSchedule(
                "выберите хотя бы один день недели".into(),
            )),
            Self::TimesPerWeek { times } if !(1..=7).contains(times) => {
                Err(DomainError::InvalidSchedule(
                    "количество раз в неделю должно быть от 1 до 7".into(),
                ))
            }
            Self::EveryNDays { interval, .. } if !(1..=365).contains(interval) => Err(
                DomainError::InvalidSchedule("интервал должен быть от 1 до 365 дней".into()),
            ),
            Self::MonthDays { days }
                if days.is_empty() || days.iter().any(|day| !(1..=31).contains(day)) =>
            {
                Err(DomainError::InvalidSchedule(
                    "выберите числа месяца от 1 до 31".into(),
                ))
            }
            Self::TimesPerMonth { times } if !(1..=31).contains(times) => {
                Err(DomainError::InvalidSchedule(
                    "количество раз в месяц должно быть от 1 до 31".into(),
                ))
            }
            Self::NthWeekdayOfMonth { ordinal, .. }
                if *ordinal != -1 && !(1..=5).contains(ordinal) =>
            {
                Err(DomainError::InvalidSchedule(
                    "день месяца должен быть первым–пятым или последним".into(),
                ))
            }
            _ => Ok(()),
        }
    }

    /// Flexible quotas are fulfilled over a week/month, not on fixed weekdays.
    #[must_use]
    pub const fn is_flexible(&self) -> bool {
        matches!(self, Self::TimesPerWeek { .. } | Self::TimesPerMonth { .. })
    }

    /// Whether the habit is expected on this date.
    ///
    /// A [`HabitSchedule::TimesPerWeek`] quota is flexible, so every day is
    /// "due" for the purpose of logging; streak calculation treats it per week.
    #[must_use]
    pub fn is_due_on(&self, date: NaiveDate) -> bool {
        match self {
            Self::Daily | Self::TimesPerWeek { .. } | Self::TimesPerMonth { .. } => true,
            Self::Weekdays { days } => days.contains(&DayOfWeek::from_chrono(date.weekday())),
            Self::EveryNDays { interval, anchor } => {
                date >= *anchor && (date - *anchor).num_days() % i64::from(*interval) == 0
            }
            Self::MonthDays { days } => {
                u8::try_from(date.day()).is_ok_and(|day| days.contains(&day))
            }
            Self::NthWeekdayOfMonth { ordinal, weekday } => {
                DayOfWeek::from_chrono(date.weekday()) == *weekday
                    && if *ordinal == -1 {
                        // Last occurrence: adding a week leaves the month.
                        date.checked_add_days(chrono::Days::new(7))
                            .is_none_or(|next| next.month() != date.month())
                    } else {
                        i8::try_from((date.day() - 1) / 7 + 1).ok() == Some(*ordinal)
                    }
            }
        }
    }

    /// Number of expected completions in an inclusive range.
    ///
    /// Quotas are counted per calendar week (Monday-based) / per calendar
    /// month: a full week contributes `times`, a partial week contributes at
    /// most one completion per available day. No average-month approximation
    /// is used, so February with a 31/month quota expects 28, not 28.52.
    #[must_use]
    pub fn expected_completions(&self, range: DateRange) -> f64 {
        match self {
            Self::TimesPerWeek { times } => {
                let mut buckets: BTreeMap<NaiveDate, u32> = BTreeMap::new();
                for date in range.iter_dates() {
                    let days_from_monday = date.weekday().num_days_from_monday();
                    let week_start = date - chrono::Days::new(u64::from(days_from_monday));
                    *buckets.entry(week_start).or_insert(0) += 1;
                }
                buckets
                    .values()
                    .map(|days| {
                        let expected = f64::from(*times) * f64::from(*days) / 7.0;
                        expected.min(f64::from(*days)).min(f64::from(*times))
                    })
                    .sum()
            }
            Self::TimesPerMonth { times } => {
                let mut buckets: BTreeMap<(i32, u32), u32> = BTreeMap::new();
                for date in range.iter_dates() {
                    *buckets.entry((date.year(), date.month())).or_insert(0) += 1;
                }
                buckets
                    .iter()
                    .map(|((year, month), days)| {
                        let month_days = days_in_month(*year, *month);
                        let expected = f64::from(*times) * f64::from(*days) / f64::from(month_days);
                        expected.min(f64::from(*days)).min(f64::from(*times))
                    })
                    .sum()
            }
            _ => range
                .iter_dates()
                .filter(|date| self.is_due_on(*date))
                .count() as f64,
        }
    }

    /// Short machine-readable discriminator, handy for UI forms.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Daily => "daily",
            Self::Weekdays { .. } => "weekdays",
            Self::TimesPerWeek { .. } => "times_per_week",
            Self::EveryNDays { .. } => "every_n_days",
            Self::MonthDays { .. } => "month_days",
            Self::TimesPerMonth { .. } => "times_per_month",
            Self::NthWeekdayOfMonth { .. } => "nth_weekday",
        }
    }
}

fn days_in_month(year: i32, month: u32) -> u32 {
    let first = NaiveDate::from_ymd_opt(year, month, 1);
    let next = if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1)
    };
    first
        .zip(next)
        .and_then(|(first, next)| (next - first).num_days().try_into().ok())
        .unwrap_or(30)
}

/// One exercise / set inside a habit (e.g. "Отжимания 3×12").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HabitSubtask {
    pub name: String,
    #[serde(default = "default_subtask_sets")]
    pub sets: u16,
    #[serde(default = "default_subtask_reps")]
    pub reps: u16,
}

const fn default_subtask_sets() -> u16 {
    1
}

const fn default_subtask_reps() -> u16 {
    1
}

impl HabitSubtask {
    #[must_use]
    pub fn summary(&self) -> String {
        if self.sets > 1 || self.reps > 1 {
            format!("{} {}×{}", self.name, self.sets, self.reps)
        } else {
            self.name.clone()
        }
    }
}

/// How far a logged amount is from the habit's target on a given day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HabitLevel {
    /// Nothing logged.
    None,
    /// Some progress, but below the minimum version (if one is set).
    Partial,
    /// At least the minimal version for a hard day — keeps the streak.
    Minimum,
    /// The normal daily target.
    Normal,
    /// Above the target (the "over the goal" level).
    Stretch,
}

impl HabitLevel {
    #[must_use]
    pub const fn counts_as_completed(self) -> bool {
        matches!(self, Self::Normal | Self::Stretch)
    }
}

/// Valid routine slots for sequencing morning/evening routines.
pub const ROUTINES: [&str; 3] = ["morning", "day", "evening"];

/// Which side of the target counts as a completed day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HabitDirection {
    /// At least the target (steps, pages, glasses of water).
    #[default]
    AtLeast,
    /// Not more than the target (screen time, sweets, coffee).
    AtMost,
}

impl HabitDirection {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AtLeast => "at_least",
            Self::AtMost => "at_most",
        }
    }

    #[must_use]
    pub fn parse(value: &str) -> Self {
        match value {
            "at_most" => Self::AtMost,
            _ => Self::AtLeast,
        }
    }

    #[must_use]
    pub const fn label_ru(self) -> &'static str {
        match self {
            Self::AtLeast => "не меньше",
            Self::AtMost => "не больше",
        }
    }
}

/// An additional reminder for a habit: own time, optional weekday mask,
/// optional label. Stored as JSON on the habit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HabitReminder {
    pub time: NaiveTime,
    /// Weekday bit mask, Monday = bit 0. `0` and `0x7F` both mean every day.
    #[serde(default = "default_reminder_days")]
    pub days: u8,
    #[serde(default = "default_reminder_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub label: String,
}

const fn default_reminder_days() -> u8 {
    0x7F
}

const fn default_reminder_enabled() -> bool {
    true
}

impl HabitReminder {
    #[must_use]
    pub fn active_on(&self, date: NaiveDate) -> bool {
        if !self.enabled || self.time.format("%H:%M").to_string().is_empty() {
            return false;
        }
        let mask = if self.days == 0 { 0x7F } else { self.days };
        let weekday = date.weekday().num_days_from_monday();
        mask & (1 << weekday) != 0
    }
}

/// A tracked habit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Habit {
    pub id: HabitId,
    pub name: HabitName,
    pub description: String,
    pub category: String,
    pub schedule: HabitSchedule,
    pub target: TargetAmount,
    pub unit: String,
    pub color: String,
    /// Icon id from the authored icon set (`0` = plain colour dot).
    #[serde(default)]
    pub icon: u32,
    pub reminder: Option<NaiveTime>,
    /// Pinned habits are shown first in lists; purely a user preference.
    #[serde(default)]
    pub pinned: bool,
    /// First day of the pause (inclusive). Together with `paused_until` this
    /// keeps pauses from rewriting earlier history.
    #[serde(default)]
    pub paused_from: Option<NaiveDate>,
    /// The habit is paused through this date (inclusive) — vacation / break.
    #[serde(default)]
    pub paused_until: Option<NaiveDate>,
    /// Optional long-term goal: total amount to collect (e.g. 100 workouts).
    #[serde(default)]
    pub goal_total: Option<f64>,
    /// Optional challenge: number of completed days to reach.
    #[serde(default)]
    pub challenge_days: Option<u16>,
    /// Minimal version for a hard day (below the normal target).
    #[serde(default)]
    pub min_amount: Option<f64>,
    /// "Over the goal" level (above the normal target).
    #[serde(default)]
    pub stretch_amount: Option<f64>,
    /// Deadline for a cumulative `goal_total`.
    #[serde(default)]
    pub goal_deadline: Option<NaiveDate>,
    /// Manual order inside lists (drag / up-down reordering).
    #[serde(default)]
    pub sort_order: i64,
    /// A habit to give up: an entry with `completed = true` means a clean day,
    /// while a non-completed entry records a lapse.
    #[serde(default)]
    pub negative: bool,
    /// Routine slot: `""`, `morning`, `day` or `evening`.
    #[serde(default)]
    pub routine: String,
    /// Exercises / sets that make up the habit.
    #[serde(default)]
    pub subtasks: Vec<HabitSubtask>,
    /// Linked next habit suggested after completing this one.
    #[serde(default)]
    pub next_habit_id: Option<HabitId>,
    /// Different targets for specific weekdays (falls back to `target`).
    #[serde(default)]
    pub weekday_targets: BTreeMap<DayOfWeek, f64>,
    /// First date the habit is planned for (inclusive); `None` = creation day.
    #[serde(default)]
    pub start_date: Option<NaiveDate>,
    /// Last date the habit is planned for (inclusive); `None` = open-ended.
    #[serde(default)]
    pub end_date: Option<NaiveDate>,
    /// Whether reaching the target is at least / at most the number.
    #[serde(default)]
    pub direction: HabitDirection,
    /// Personal meaning: "why am I doing this". Shown on misses/reminders.
    #[serde(default)]
    pub motivation: String,
    /// Habit stacking cue: "after breakfast", "after brushing teeth".
    #[serde(default)]
    pub cue: String,
    /// Implementation intention: "if X gets in the way, then I will Y".
    #[serde(default)]
    pub if_then: String,
    /// Extra reminders besides the legacy single `reminder` time.
    #[serde(default)]
    pub reminders: Vec<HabitReminder>,
    pub created_at: DateTime<Utc>,
    /// Last modification instant (used for merge/sync).
    #[serde(default)]
    pub updated_at: DateTime<Utc>,
    pub archived_at: Option<DateTime<Utc>>,
}

impl Habit {
    pub fn new(
        name: HabitName,
        schedule: HabitSchedule,
        target: TargetAmount,
        created_at: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        schedule.validate()?;
        Ok(Self {
            id: HabitId::new(),
            name,
            description: String::new(),
            category: String::new(),
            schedule,
            target,
            unit: "раз".to_owned(),
            color: DEFAULT_HABIT_COLOR.to_owned(),
            icon: 0,
            reminder: None,
            pinned: false,
            paused_from: None,
            paused_until: None,
            goal_total: None,
            challenge_days: None,
            min_amount: None,
            stretch_amount: None,
            goal_deadline: None,
            sort_order: 0,
            negative: false,
            routine: String::new(),
            subtasks: Vec::new(),
            next_habit_id: None,
            weekday_targets: BTreeMap::new(),
            start_date: None,
            end_date: None,
            direction: HabitDirection::AtLeast,
            motivation: String::new(),
            cue: String::new(),
            if_then: String::new(),
            reminders: Vec::new(),
            created_at,
            updated_at: created_at,
            archived_at: None,
        })
    }

    /// Marks the habit as modified now.
    pub const fn touch(&mut self, at: DateTime<Utc>) {
        self.updated_at = at;
    }

    /// Pause until a date (inclusive). `None` lifts the pause.
    ///
    /// When the start date was not supplied explicitly, it defaults to the
    /// habit's current update/create date instead of rewinding all history.
    pub fn set_paused_until(&mut self, until: Option<NaiveDate>) {
        if let Some(until) = until {
            let fallback = self.updated_at.date_naive().min(until);
            let from = self.paused_from.unwrap_or(fallback).min(until);
            self.paused_from = Some(from);
            self.paused_until = Some(until);
        } else {
            self.paused_from = None;
            self.paused_until = None;
        }
    }

    /// Sets an explicit pause interval `[from, until]`. Any `None` lifts it.
    pub fn set_pause_range(&mut self, from: Option<NaiveDate>, until: Option<NaiveDate>) {
        if let (Some(from), Some(until)) = (from, until) {
            self.paused_from = Some(from.min(until));
            self.paused_until = Some(until);
        } else {
            self.paused_from = None;
            self.paused_until = None;
        }
    }

    #[must_use]
    pub fn is_paused_on(&self, date: NaiveDate) -> bool {
        let Some(until) = self.paused_until else {
            return false;
        };
        let from = self.paused_from.unwrap_or(until);
        from <= date && date <= until
    }

    /// Schedule that was in force on `date`, using stored versions when
    /// available and falling back to the current schedule for legacy data.
    #[must_use]
    pub fn schedule_on<'a>(
        &'a self,
        date: NaiveDate,
        versions: &'a [HabitScheduleVersion],
    ) -> &'a HabitSchedule {
        versions
            .iter()
            .rev()
            .find(|version| {
                version.valid_from <= date && version.valid_to.is_none_or(|end| date <= end)
            })
            .map_or(&self.schedule, |version| &version.schedule)
    }

    /// Active + inside planning dates + not paused for the habit, ignoring
    /// the schedule day rule. Flexible quotas use this to know eligible days.
    #[must_use]
    pub fn is_planned_on(&self, date: NaiveDate) -> bool {
        self.is_active_on(date) && self.end_date.is_none_or(|end| date <= end)
    }

    /// Full lifecycle-aware due check: creation/archive, start/end, both the
    /// habit pause and an optional global pause, and the historical schedule.
    #[must_use]
    pub fn is_due_on_with(
        &self,
        date: NaiveDate,
        versions: &[HabitScheduleVersion],
        global_pause: Option<(NaiveDate, NaiveDate)>,
    ) -> bool {
        if !self.is_planned_on(date) || self.is_paused_on(date) {
            return false;
        }
        if global_pause.is_some_and(|(from, until)| from <= date && date <= until) {
            return false;
        }
        self.schedule_on(date, versions).is_due_on(date)
    }

    /// Sets the optional long-term goal and challenge with validation.
    pub fn set_plan(
        &mut self,
        paused_until: Option<NaiveDate>,
        goal_total: Option<f64>,
        challenge_days: Option<u16>,
    ) -> Result<(), DomainError> {
        if let Some(goal) = goal_total
            && (!goal.is_finite() || goal <= 0.0 || goal > 1_000_000_000.0)
        {
            return Err(DomainError::InvalidAmount);
        }
        if let Some(days) = challenge_days
            && !(1..=3650).contains(&days)
        {
            return Err(DomainError::InvalidSetting(
                "испытание должно длиться от 1 до 3650 дней".into(),
            ));
        }
        if self.paused_until != paused_until {
            if let Some(until) = paused_until {
                let from = self
                    .paused_from
                    .unwrap_or_else(|| self.created_at.date_naive().min(until))
                    .min(until);
                self.paused_from = Some(from);
                self.paused_until = Some(until);
            } else {
                self.paused_from = None;
                self.paused_until = None;
            }
        }
        self.goal_total = goal_total;
        self.challenge_days = challenge_days;
        Ok(())
    }

    /// Applies the extended habit rules (levels, deadline, routine, subtasks,
    /// per-weekday targets). Validation is atomic: on error nothing changes.
    #[allow(clippy::too_many_arguments)]
    pub fn apply_extended(
        &mut self,
        min_amount: Option<f64>,
        stretch_amount: Option<f64>,
        goal_deadline: Option<NaiveDate>,
        negative: bool,
        routine: &str,
        subtasks: Vec<HabitSubtask>,
        weekday_targets: BTreeMap<DayOfWeek, f64>,
    ) -> Result<(), DomainError> {
        let target = self.target.value();
        if let Some(min) = min_amount
            && (!min.is_finite() || min <= 0.0 || min > target)
        {
            return Err(DomainError::InvalidSetting(
                "минимальная версия должна быть больше 0 и не выше цели".into(),
            ));
        }
        if let Some(stretch) = stretch_amount
            && (!stretch.is_finite() || stretch < target || stretch > 1_000_000_000.0)
        {
            return Err(DomainError::InvalidSetting(
                "уровень «сверх цели» должен быть не ниже цели".into(),
            ));
        }
        let routine = routine.trim();
        if !routine.is_empty() && !ROUTINES.contains(&routine) {
            return Err(DomainError::InvalidSetting(
                "распорядок должен быть утро, день или вечер".into(),
            ));
        }
        if subtasks.len() > 20 {
            return Err(DomainError::InvalidSetting(
                "в привычке может быть не больше 20 подзадач".into(),
            ));
        }
        let mut clean_subtasks = Vec::with_capacity(subtasks.len());
        for subtask in subtasks {
            let name = validated_text(subtask.name.trim(), "subtask", 80)?;
            if subtask.sets == 0
                || subtask.sets > 10_000
                || subtask.reps == 0
                || subtask.reps > 10_000
            {
                return Err(DomainError::InvalidSetting(
                    "подходы и повторения должны быть от 1 до 10000".into(),
                ));
            }
            clean_subtasks.push(HabitSubtask {
                name,
                sets: subtask.sets,
                reps: subtask.reps,
            });
        }
        for value in weekday_targets.values() {
            if !value.is_finite() || *value <= 0.0 || *value > 1_000_000_000.0 {
                return Err(DomainError::InvalidAmount);
            }
        }
        self.min_amount = min_amount;
        self.stretch_amount = stretch_amount;
        self.goal_deadline = goal_deadline;
        self.negative = negative;
        routine.clone_into(&mut self.routine);
        self.subtasks = clean_subtasks;
        self.weekday_targets = weekday_targets;
        Ok(())
    }

    /// Applies planning dates, goal direction, motivation/cue/if-then notes
    /// and extra reminders atomically.
    #[allow(clippy::too_many_arguments)]
    pub fn apply_context(
        &mut self,
        start_date: Option<NaiveDate>,
        end_date: Option<NaiveDate>,
        direction: HabitDirection,
        motivation: &str,
        cue: &str,
        if_then: &str,
        reminders: Vec<HabitReminder>,
    ) -> Result<(), DomainError> {
        if let (Some(start), Some(end)) = (start_date, end_date)
            && end < start
        {
            return Err(DomainError::InvalidSetting(
                "дата окончания не может быть раньше даты начала".into(),
            ));
        }
        let motivation = optional_text(motivation, "motivation", 1_000)?;
        let cue = optional_text(cue, "cue", 200)?;
        let if_then = optional_text(if_then, "if_then", 500)?;
        if reminders.len() > 10 {
            return Err(DomainError::InvalidSetting(
                "у привычки может быть не больше 10 напоминаний".into(),
            ));
        }
        let mut clean = Vec::with_capacity(reminders.len());
        for item in reminders {
            let mask = if item.days == 0 { 0x7F } else { item.days };
            if mask & !0x7F != 0 {
                return Err(DomainError::InvalidSetting(
                    "дни напоминания должны быть в диапазоне Пн–Вс".into(),
                ));
            }
            clean.push(HabitReminder {
                time: item.time,
                days: mask,
                enabled: item.enabled,
                label: optional_text(&item.label, "reminder label", 60)?,
            });
        }
        clean.sort_by_key(|item| item.time);
        self.start_date = start_date;
        self.end_date = end_date;
        self.direction = direction;
        self.motivation = motivation;
        self.cue = cue;
        self.if_then = if_then;
        self.reminders = clean;
        Ok(())
    }

    /// All active reminder times of the day: the legacy single time plus the
    /// additional reminders. Duplicates by time are kept only once.
    #[must_use]
    pub fn reminder_times_on(&self, date: NaiveDate) -> Vec<NaiveTime> {
        let mut times: Vec<NaiveTime> = Vec::new();
        if let Some(time) = self.reminder {
            times.push(time);
        }
        for reminder in &self.reminders {
            if reminder.active_on(date) && !times.contains(&reminder.time) {
                times.push(reminder.time);
            }
        }
        times.sort();
        times
    }

    /// Target for a concrete calendar day: a per-weekday override when set,
    /// otherwise the habit's base target. Negative (quitting) habits have no
    /// numeric quota: one clean day counts as done.
    #[must_use]
    pub fn target_for(&self, date: NaiveDate) -> f64 {
        if self.negative {
            return 1.0;
        }
        self.weekday_targets
            .get(&DayOfWeek::from_chrono(date.weekday()))
            .copied()
            .unwrap_or_else(|| self.target.value())
    }

    /// Completion level for an amount logged on `date`.
    #[must_use]
    pub fn level_for(&self, date: NaiveDate, amount: f64) -> HabitLevel {
        if amount <= 0.0 && self.direction == HabitDirection::AtLeast {
            return HabitLevel::None;
        }
        let target = self.target_for(date);
        if self.direction == HabitDirection::AtMost {
            if let Some(stretch) = self.stretch_amount
                && amount <= stretch
            {
                return HabitLevel::Stretch;
            }
            return if amount <= target {
                HabitLevel::Normal
            } else if let Some(min) = self.min_amount
                && amount <= min
            {
                HabitLevel::Minimum
            } else {
                HabitLevel::Partial
            };
        }
        if let Some(stretch) = self.stretch_amount
            && amount >= stretch
        {
            return HabitLevel::Stretch;
        }
        if amount >= target {
            return HabitLevel::Normal;
        }
        if let Some(min) = self.min_amount
            && amount >= min
        {
            return HabitLevel::Minimum;
        }
        HabitLevel::Partial
    }

    /// Applies a new target, schedule and presentation metadata in one step.
    #[allow(clippy::too_many_arguments)]
    pub fn apply_details(
        &mut self,
        name: HabitName,
        schedule: HabitSchedule,
        target: TargetAmount,
        description: &str,
        category: &str,
        unit: &str,
        color: &str,
        reminder: Option<NaiveTime>,
    ) -> Result<(), DomainError> {
        schedule.validate()?;
        let description = optional_text(description, "description", 1_000)?;
        let category = optional_text(category, "category", 60)?;
        let unit = validated_text(unit, "unit", 20)?;
        if !is_hex_color(color) {
            return Err(DomainError::InvalidColor);
        }
        self.name = name;
        self.schedule = schedule;
        self.target = target;
        self.description = description;
        self.category = category;
        self.unit = unit;
        color.clone_into(&mut self.color);
        self.reminder = reminder;
        Ok(())
    }

    pub const fn set_pinned(&mut self, pinned: bool) {
        self.pinned = pinned;
    }

    /// Applies optional presentation metadata.
    pub fn with_details(
        mut self,
        description: &str,
        category: &str,
        unit: &str,
        color: &str,
        reminder: Option<NaiveTime>,
    ) -> Result<Self, DomainError> {
        self.description = optional_text(description, "description", 1_000)?;
        self.category = optional_text(category, "category", 60)?;
        self.unit = validated_text(unit, "unit", 20)?;
        if !is_hex_color(color) {
            return Err(DomainError::InvalidColor);
        }
        color.clone_into(&mut self.color);
        self.reminder = reminder;
        Ok(self)
    }

    pub fn rename(&mut self, name: HabitName) {
        self.name = name;
    }

    pub fn set_schedule(&mut self, schedule: HabitSchedule) -> Result<(), DomainError> {
        schedule.validate()?;
        self.schedule = schedule;
        Ok(())
    }

    #[must_use]
    pub const fn is_active(&self) -> bool {
        self.archived_at.is_none()
    }

    /// Archives the habit. Returns `false` when it was already archived.
    pub fn archive(&mut self, at: DateTime<Utc>) -> bool {
        if self.archived_at.is_some() {
            return false;
        }
        self.archived_at = Some(at);
        true
    }

    pub fn unarchive(&mut self) {
        self.archived_at = None;
    }

    /// Whether the habit existed and was not archived on `date`.
    ///
    /// Used for historical projections (calendar, reports) so archiving a
    /// habit today does not erase its past.
    #[must_use]
    pub fn is_active_on(&self, date: NaiveDate) -> bool {
        let created = self.created_at.date_naive();
        let planned_start = self.start_date.map_or(created, |start| start.max(created));
        let archived = self.archived_at.map(|at| at.date_naive());
        planned_start <= date && archived.is_none_or(|archived| date < archived)
    }

    /// Paused days are never expected, so they neither break streaks nor
    /// count as missed in the calendar, reminders and summaries.
    #[must_use]
    pub fn is_due_on(&self, date: NaiveDate) -> bool {
        let planned = self.start_date.is_none_or(|start| date >= start)
            && self.end_date.is_none_or(|end| date <= end);
        planned && !self.is_paused_on(date) && self.schedule.is_due_on(date)
    }

    /// Current and best streak for sets of completed and skipped dates.
    /// A skipped day (with a reason) keeps the streak alive without counting.
    #[must_use]
    pub fn streak(
        &self,
        completed_dates: &BTreeSet<NaiveDate>,
        skipped_dates: &BTreeSet<NaiveDate>,
        today: NaiveDate,
        week_start: DayOfWeek,
    ) -> StreakSummary {
        streak::calculate(self, completed_dates, skipped_dates, today, week_start)
    }

    /// Streak with an explicit due-day function (lifecycle, versions, global pause).
    #[must_use]
    pub fn streak_with_due(
        &self,
        completed_dates: &BTreeSet<NaiveDate>,
        relapsed_dates: &BTreeSet<NaiveDate>,
        skipped_dates: &BTreeSet<NaiveDate>,
        today: NaiveDate,
        week_start: DayOfWeek,
        due_on: &dyn Fn(NaiveDate) -> bool,
    ) -> StreakSummary {
        streak::calculate_with_due(
            self,
            completed_dates,
            relapsed_dates,
            skipped_dates,
            today,
            week_start,
            due_on,
        )
    }

    /// Streak that also knows lapse dates for habits to give up.
    #[must_use]
    pub fn streak_with_lapses(
        &self,
        completed_dates: &BTreeSet<NaiveDate>,
        relapsed_dates: &BTreeSet<NaiveDate>,
        skipped_dates: &BTreeSet<NaiveDate>,
        today: NaiveDate,
        week_start: DayOfWeek,
    ) -> StreakSummary {
        streak::calculate_with_lapses(
            self,
            completed_dates,
            relapsed_dates,
            skipped_dates,
            today,
            week_start,
        )
    }
}

/// One version of a habit's schedule: valid from `valid_from` until
/// `valid_to` (inclusive), or open-ended when `valid_to` is `None`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HabitScheduleVersion {
    pub schedule: HabitSchedule,
    pub valid_from: NaiveDate,
    pub valid_to: Option<NaiveDate>,
}

/// One entry in the change log of a habit: which field changed, from what to
/// what, and when. Used to show the history of goals and schedules.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HabitChange {
    pub habit_id: HabitId,
    pub changed_at: DateTime<Utc>,
    pub field: String,
    pub old_value: String,
    pub new_value: String,
}

impl HabitChange {
    #[must_use]
    pub fn new(
        habit_id: HabitId,
        changed_at: DateTime<Utc>,
        field: &str,
        old_value: &str,
        new_value: &str,
    ) -> Self {
        Self {
            habit_id,
            changed_at,
            field: field.to_owned(),
            old_value: old_value.to_owned(),
            new_value: new_value.to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::{NaiveDate, TimeZone};

    use super::*;
    use crate::habit_entry::HabitEntry;

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).expect("valid date")
    }

    fn weekday_schedule(days: &[DayOfWeek]) -> HabitSchedule {
        HabitSchedule::weekdays(days.iter().copied()).unwrap()
    }

    #[test]
    fn weekdays_schedule_matches_calendar() {
        let schedule = weekday_schedule(&[DayOfWeek::Monday, DayOfWeek::Friday]);
        assert!(schedule.is_due_on(date(2026, 2, 2))); // Monday
        assert!(!schedule.is_due_on(date(2026, 2, 3))); // Tuesday
        assert!(schedule.is_due_on(date(2026, 2, 6))); // Friday
    }

    #[test]
    fn every_n_days_respects_anchor() {
        let schedule = HabitSchedule::every_n_days(3, date(2026, 2, 1)).unwrap();
        assert!(schedule.is_due_on(date(2026, 2, 1)));
        assert!(!schedule.is_due_on(date(2026, 2, 2)));
        assert!(schedule.is_due_on(date(2026, 2, 4)));
        assert!(!schedule.is_due_on(date(2026, 1, 31)));
    }

    #[test]
    fn invalid_schedules_are_rejected() {
        assert!(HabitSchedule::weekdays([]).is_err());
        assert!(HabitSchedule::times_per_week(0).is_err());
        assert!(HabitSchedule::times_per_week(8).is_err());
        assert!(HabitSchedule::every_n_days(0, date(2026, 1, 1)).is_err());
        assert!(HabitSchedule::month_days([]).is_err());
        assert!(HabitSchedule::month_days([0]).is_err());
        assert!(HabitSchedule::month_days([32]).is_err());
    }

    #[test]
    fn month_days_schedule_matches_day_of_month() {
        let schedule = HabitSchedule::month_days([1, 15, 31]).unwrap();
        assert!(schedule.is_due_on(date(2026, 2, 1)));
        assert!(!schedule.is_due_on(date(2026, 2, 2)));
        assert!(schedule.is_due_on(date(2026, 2, 15)));
        // February has no 31st: the day is simply skipped.
        assert!(!schedule.is_due_on(date(2026, 2, 28)));
        assert!(schedule.is_due_on(date(2026, 3, 31)));
        let range = DateRange::new(date(2026, 2, 1), date(2026, 3, 31)).unwrap();
        // Feb 1 & 15 plus Mar 1, 15 & 31.
        assert!((schedule.expected_completions(range) - 5.0).abs() < 1e-9);
        let json = serde_json::to_string(&schedule).unwrap();
        let back: HabitSchedule = serde_json::from_str(&json).unwrap();
        assert_eq!(schedule, back);
    }

    #[test]
    fn levels_use_minimum_target_stretch_and_weekday_overrides() {
        let mut habit = Habit::new(
            HabitName::new("Вода").unwrap(),
            HabitSchedule::Daily,
            TargetAmount::new(8.0).unwrap(),
            Utc::now(),
        )
        .unwrap();
        let monday = date(2026, 2, 2);
        assert_eq!(habit.level_for(monday, 0.0), HabitLevel::None);
        assert_eq!(habit.level_for(monday, 2.0), HabitLevel::Partial);
        habit
            .apply_extended(
                Some(4.0),
                Some(10.0),
                None,
                false,
                "morning",
                Vec::new(),
                BTreeMap::new(),
            )
            .unwrap();
        assert_eq!(habit.level_for(monday, 2.0), HabitLevel::Partial);
        assert_eq!(habit.level_for(monday, 4.0), HabitLevel::Minimum);
        assert_eq!(habit.level_for(monday, 8.0), HabitLevel::Normal);
        assert_eq!(habit.level_for(monday, 10.0), HabitLevel::Stretch);
        assert!(HabitLevel::Normal.counts_as_completed());
        assert!(!HabitLevel::Minimum.counts_as_completed());

        let mut weekend = BTreeMap::new();
        weekend.insert(DayOfWeek::Saturday, 4.0);
        habit
            .apply_extended(Some(2.0), None, None, false, "", Vec::new(), weekend)
            .unwrap();
        assert!((habit.target_for(date(2026, 2, 7)) - 4.0).abs() < 1e-9);
        assert!((habit.target_for(monday) - 8.0).abs() < 1e-9);
        assert_eq!(habit.level_for(date(2026, 2, 7), 4.0), HabitLevel::Normal);
        assert_eq!(habit.level_for(monday, 4.0), HabitLevel::Minimum);
    }

    #[test]
    fn extended_rules_are_validated_atomically() {
        let mut habit = Habit::new(
            HabitName::new("Вода").unwrap(),
            HabitSchedule::Daily,
            TargetAmount::new(8.0).unwrap(),
            Utc::now(),
        )
        .unwrap();
        // Minimum above the target is rejected.
        assert!(
            habit
                .apply_extended(
                    Some(10.0),
                    None,
                    None,
                    false,
                    "",
                    Vec::new(),
                    BTreeMap::new()
                )
                .is_err()
        );
        // Stretch below the target is rejected.
        assert!(
            habit
                .apply_extended(
                    Some(4.0),
                    Some(6.0),
                    None,
                    false,
                    "",
                    Vec::new(),
                    BTreeMap::new()
                )
                .is_err()
        );
        // Unknown routine is rejected and nothing was modified.
        assert!(
            habit
                .apply_extended(
                    Some(4.0),
                    None,
                    None,
                    false,
                    "night",
                    Vec::new(),
                    BTreeMap::new()
                )
                .is_err()
        );
        assert_eq!(habit.min_amount, None);
        assert_eq!(habit.routine, "");
        // Valid values and subtasks are stored.
        habit
            .apply_extended(
                Some(4.0),
                Some(10.0),
                Some(date(2026, 12, 31)),
                false,
                "morning",
                vec![HabitSubtask {
                    name: "Приседания".into(),
                    sets: 3,
                    reps: 12,
                }],
                BTreeMap::new(),
            )
            .unwrap();
        assert_eq!(habit.min_amount, Some(4.0));
        assert_eq!(habit.routine, "morning");
        assert_eq!(habit.subtasks[0].summary(), "Приседания 3×12");
        assert_eq!(habit.goal_deadline, Some(date(2026, 12, 31)));
    }

    #[test]
    fn expected_completions_counts_due_days() {
        let range = DateRange::new(date(2026, 2, 1), date(2026, 2, 14)).unwrap();
        assert!((HabitSchedule::Daily.expected_completions(range) - 14.0).abs() < 1e-9);
        assert!(
            (HabitSchedule::TimesPerWeek { times: 3 }.expected_completions(range) - 6.0).abs()
                < 1e-9
        );
        // A partial week is prorated; a full 10-day span = 10/7 * 3.
        let ten_days = DateRange::new(date(2026, 2, 2), date(2026, 2, 11)).unwrap();
        assert!(
            (HabitSchedule::TimesPerWeek { times: 3 }.expected_completions(ten_days) - 30.0 / 7.0)
                .abs()
                < 1e-9
        );
    }

    #[test]
    fn habit_details_are_validated() {
        let habit = Habit::new(
            HabitName::new("Бег").unwrap(),
            HabitSchedule::Daily,
            TargetAmount::one(),
            Utc::now(),
        )
        .unwrap();
        assert!(
            habit
                .clone()
                .with_details("", "", "км", "#112233", None)
                .is_ok()
        );
        assert!(
            habit
                .with_details("", "", "км", "not-a-color", None)
                .is_err()
        );
    }

    #[test]
    fn historical_activity_respects_creation_and_archive_dates() {
        let created = Utc.with_ymd_and_hms(2026, 2, 1, 12, 0, 0).unwrap();
        let mut habit = Habit::new(
            HabitName::new("История").unwrap(),
            HabitSchedule::Daily,
            TargetAmount::one(),
            created,
        )
        .unwrap();
        assert!(!habit.is_active_on(date(2026, 1, 31)));
        assert!(habit.is_active_on(date(2026, 2, 1)));
        habit.archive(Utc.with_ymd_and_hms(2026, 3, 1, 12, 0, 0).unwrap());
        assert!(habit.is_active_on(date(2026, 2, 28)));
        assert!(!habit.is_active_on(date(2026, 3, 1)));
        assert!(!habit.is_active());
    }

    #[test]
    fn archiving_is_idempotent() {
        let mut habit = Habit::new(
            HabitName::new("Бег").unwrap(),
            HabitSchedule::Daily,
            TargetAmount::one(),
            Utc::now(),
        )
        .unwrap();
        let now = Utc::now();
        assert!(habit.archive(now));
        assert!(!habit.archive(now));
        assert!(!habit.is_active());
        habit.unarchive();
        assert!(habit.is_active());
    }

    #[test]
    fn apply_details_updates_editable_fields_atomically() {
        let mut habit = Habit::new(
            HabitName::new("Бег").unwrap(),
            HabitSchedule::Daily,
            TargetAmount::one(),
            Utc::now(),
        )
        .unwrap();
        habit
            .apply_details(
                HabitName::new("Утренний бег").unwrap(),
                HabitSchedule::every_n_days(2, date(2026, 1, 1)).unwrap(),
                TargetAmount::new(5.0).unwrap(),
                "по парку",
                "Спорт",
                "км",
                "#34C759",
                Some(chrono::NaiveTime::from_hms_opt(7, 30, 0).unwrap()),
            )
            .unwrap();
        assert_eq!(habit.name.as_str(), "Утренний бег");
        assert_eq!(habit.unit, "км");
        assert_eq!(habit.category, "Спорт");
        assert_eq!(
            habit.reminder,
            Some(chrono::NaiveTime::from_hms_opt(7, 30, 0).unwrap())
        );

        // Invalid input must not partially modify the habit.
        let before = habit.clone();
        assert!(
            habit
                .apply_details(
                    HabitName::new("Другое").unwrap(),
                    HabitSchedule::Daily,
                    TargetAmount::one(),
                    "",
                    "",
                    "раз",
                    "oops",
                    None,
                )
                .is_err()
        );
        assert_eq!(habit, before);
    }

    #[test]
    fn pinned_defaults_to_false_and_can_be_toggled() {
        let mut habit = Habit::new(
            HabitName::new("Бег").unwrap(),
            HabitSchedule::Daily,
            TargetAmount::one(),
            Utc::now(),
        )
        .unwrap();
        assert!(!habit.pinned);
        habit.set_pinned(true);
        assert!(habit.pinned);
        let json = serde_json::to_string(&habit).unwrap();
        assert!(json.contains("\"pinned\":true"));
    }

    #[test]
    fn schedule_serialises_as_tagged_json() {
        let schedule = weekday_schedule(&[DayOfWeek::Monday]);
        let json = serde_json::to_string(&schedule).unwrap();
        assert!(json.contains("\"type\":\"weekdays\""));
        let back: HabitSchedule = serde_json::from_str(&json).unwrap();
        assert_eq!(schedule, back);
    }

    #[test]
    fn times_per_month_is_flexible_and_validated() {
        let schedule = HabitSchedule::times_per_month(4).unwrap();
        assert_eq!(schedule.kind(), "times_per_month");
        assert!(schedule.is_due_on(date(2026, 2, 3)));
        let range = DateRange::new(date(2026, 2, 1), date(2026, 2, 28)).unwrap();
        // 4 per month over a full February = 4 expected completions.
        assert!((schedule.expected_completions(range) - 4.0).abs() < 1e-6);
        let full = DateRange::new(date(2026, 1, 1), date(2026, 1, 31)).unwrap();
        assert!(
            (HabitSchedule::times_per_month(31)
                .unwrap()
                .expected_completions(full)
                - 31.0)
                .abs()
                < 1e-9
        );
        assert!(
            (HabitSchedule::times_per_month(31)
                .unwrap()
                .expected_completions(range)
                - 28.0)
                .abs()
                < 1e-9
        );
        assert!(HabitSchedule::times_per_month(0).is_err());
        assert!(HabitSchedule::times_per_month(32).is_err());
        let json = serde_json::to_string(&schedule).unwrap();
        let back: HabitSchedule = serde_json::from_str(&json).unwrap();
        assert_eq!(schedule, back);
    }

    #[test]
    fn nth_weekday_of_month_matches_first_and_last_weekday() {
        // February 2026: Mondays are 2, 9, 16, 23; Fridays are 6, 13, 20, 27.
        let first_monday = HabitSchedule::nth_weekday_of_month(1, DayOfWeek::Monday).unwrap();
        assert!(first_monday.is_due_on(date(2026, 2, 2)));
        assert!(!first_monday.is_due_on(date(2026, 2, 9)));
        assert!(first_monday.is_due_on(date(2026, 3, 2)));
        let last_friday = HabitSchedule::nth_weekday_of_month(-1, DayOfWeek::Friday).unwrap();
        assert!(last_friday.is_due_on(date(2026, 2, 27)));
        assert!(!last_friday.is_due_on(date(2026, 2, 20)));
        assert!(last_friday.is_due_on(date(2026, 1, 30)));
        // A 5th weekday is simply skipped in months that do not have one.
        let fifth_monday = HabitSchedule::nth_weekday_of_month(5, DayOfWeek::Monday).unwrap();
        assert!(!fifth_monday.is_due_on(date(2026, 2, 23)));
        assert!(fifth_monday.is_due_on(date(2026, 3, 30)));
        assert!(HabitSchedule::nth_weekday_of_month(0, DayOfWeek::Monday).is_err());
        assert!(HabitSchedule::nth_weekday_of_month(6, DayOfWeek::Monday).is_err());
    }

    #[test]
    fn planning_dates_limit_due_days_and_active_window() {
        let created = Utc.with_ymd_and_hms(2026, 2, 1, 12, 0, 0).unwrap();
        let mut habit = Habit::new(
            HabitName::new("Курс").unwrap(),
            HabitSchedule::Daily,
            TargetAmount::one(),
            created,
        )
        .unwrap();
        habit
            .apply_context(
                Some(date(2026, 2, 10)),
                Some(date(2026, 2, 20)),
                HabitDirection::AtLeast,
                "Здоровье",
                "После завтрака",
                "Если устал, то сделаю минимум",
                vec![HabitReminder {
                    time: chrono::NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
                    days: 0x7F,
                    enabled: true,
                    label: String::new(),
                }],
            )
            .unwrap();
        assert!(!habit.is_active_on(date(2026, 2, 9)));
        assert!(habit.is_active_on(date(2026, 2, 10)));
        assert!(!habit.is_due_on(date(2026, 2, 9)));
        assert!(habit.is_due_on(date(2026, 2, 10)));
        assert!(habit.is_due_on(date(2026, 2, 20)));
        assert!(!habit.is_due_on(date(2026, 2, 21)));
        assert_eq!(habit.motivation, "Здоровье");
        assert_eq!(habit.cue, "После завтрака");
        assert_eq!(habit.reminder_times_on(date(2026, 2, 10)).len(), 1);
        // End before start is rejected atomically.
        let before = habit.clone();
        assert!(
            habit
                .apply_context(
                    Some(date(2026, 2, 20)),
                    Some(date(2026, 2, 10)),
                    HabitDirection::AtLeast,
                    "",
                    "",
                    "",
                    Vec::new(),
                )
                .is_err()
        );
        assert_eq!(habit, before);
    }

    #[test]
    fn pause_range_does_not_rewrite_history_and_global_pause_is_respected() {
        let created = Utc.with_ymd_and_hms(2026, 2, 1, 12, 0, 0).unwrap();
        let mut habit = Habit::new(
            HabitName::new("Чтение").unwrap(),
            HabitSchedule::Daily,
            TargetAmount::one(),
            created,
        )
        .unwrap();
        habit.set_pause_range(Some(date(2026, 2, 10)), Some(date(2026, 2, 20)));
        assert!(!habit.is_paused_on(date(2026, 2, 9)));
        assert!(habit.is_paused_on(date(2026, 2, 10)));
        assert!(habit.is_paused_on(date(2026, 2, 20)));
        assert!(!habit.is_paused_on(date(2026, 2, 21)));
        assert!(habit.is_due_on_with(date(2026, 2, 9), &[], None));
        assert!(!habit.is_due_on_with(date(2026, 2, 15), &[], None));
        assert!(!habit.is_due_on_with(
            date(2026, 2, 9),
            &[],
            Some((date(2026, 2, 5), date(2026, 2, 9)))
        ));
        assert!(habit.is_due_on_with(date(2026, 2, 21), &[], None));
        habit.set_pause_range(None, None);
        assert!(!habit.is_paused_on(date(2026, 2, 15)));
    }

    #[test]
    fn schedule_versions_select_the_schedule_in_force_on_a_date() {
        let created = Utc.with_ymd_and_hms(2026, 1, 1, 12, 0, 0).unwrap();
        let mut habit = Habit::new(
            HabitName::new("Бег").unwrap(),
            HabitSchedule::weekdays([DayOfWeek::Monday]).unwrap(),
            TargetAmount::one(),
            created,
        )
        .unwrap();
        let versions = vec![
            HabitScheduleVersion {
                schedule: HabitSchedule::Daily,
                valid_from: date(2026, 1, 1),
                valid_to: Some(date(2026, 1, 31)),
            },
            HabitScheduleVersion {
                schedule: HabitSchedule::weekdays([DayOfWeek::Monday]).unwrap(),
                valid_from: date(2026, 2, 1),
                valid_to: None,
            },
        ];
        assert!(habit.is_due_on_with(date(2026, 1, 6), &versions, None));
        assert!(!habit.is_due_on_with(date(2026, 2, 3), &versions, None));
        assert!(habit.is_due_on_with(date(2026, 2, 2), &versions, None));
        habit.set_schedule(HabitSchedule::Daily).unwrap();
    }

    #[test]
    fn at_most_habit_is_completed_below_the_limit() {
        let mut habit = Habit::new(
            HabitName::new("Экран").unwrap(),
            HabitSchedule::Daily,
            TargetAmount::new(120.0).unwrap(),
            Utc::now(),
        )
        .unwrap();
        habit
            .apply_context(None, None, HabitDirection::AtMost, "", "", "", Vec::new())
            .unwrap();
        let day = date(2026, 2, 2);
        assert_eq!(habit.level_for(day, 60.0), HabitLevel::Normal);
        assert_eq!(habit.level_for(day, 120.0), HabitLevel::Normal);
        assert_eq!(habit.level_for(day, 180.0), HabitLevel::Partial);
        let ok = HabitEntry::log(&habit, day, 90.0, "", Utc::now()).unwrap();
        assert!(ok.completed);
        let too_much = HabitEntry::log(&habit, day, 150.0, "", Utc::now()).unwrap();
        assert!(!too_much.completed);
    }
}
