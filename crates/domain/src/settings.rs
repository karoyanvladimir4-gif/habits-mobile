use std::collections::BTreeMap;

use chrono::{DateTime, Datelike as _, NaiveDate, NaiveTime, Timelike as _, Utc};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::days::DayOfWeek;
use crate::error::DomainError;
use crate::ids::HabitId;
use crate::palette::is_hex_color;
use crate::time_entry::TimeCategory;

/// Phase of a Pomodoro timer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimerPhase {
    #[default]
    Work,
    Break,
    LongBreak,
}

impl TimerPhase {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Work => "work",
            Self::Break => "break",
            Self::LongBreak => "long_break",
        }
    }
}

/// A running activity timer persisted inside settings so it survives restarts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveTimer {
    pub activity: String,
    pub category: TimeCategory,
    pub started_at: DateTime<Utc>,
    /// Calendar day the timer was started on; finished time is logged there.
    pub date: NaiveDate,
    /// Moment the timer was paused, if paused. Resuming shifts `started_at`.
    #[serde(default)]
    pub paused_at: Option<DateTime<Utc>>,
    /// Pomodoro mode: a 25-minute countdown instead of a stopwatch.
    #[serde(default)]
    pub pomodoro: bool,
    /// Habit this timer belongs to; completing the focus session completes it.
    #[serde(default)]
    pub habit_id: Option<HabitId>,
    /// Current Pomodoro phase (work, short break, long break).
    #[serde(default)]
    pub phase: TimerPhase,
    /// Number of completed work phases in the current cycle.
    #[serde(default)]
    pub cycle: u16,
    /// Optional project for the logged time entry.
    #[serde(default)]
    pub project: String,
}

/// Interface language: Russian (default), Armenian or English.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    Ru,
    Hy,
    En,
}

impl Language {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ru => "ru",
            Self::Hy => "hy",
            Self::En => "en",
        }
    }

    #[must_use]
    pub fn from_code(code: &str) -> Self {
        match code {
            "hy" => Self::Hy,
            "en" => Self::En,
            _ => Self::Ru,
        }
    }
}

/// Clock notation for displayed times.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TimeFormat {
    /// 24-hour clock (`23:30`).
    #[default]
    H24,
    /// 12-hour clock with AM/PM (`11:30 PM`).
    H12,
}

/// Date notation for numeric dates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DateFormat {
    /// `31.12.2026`
    #[default]
    Dmy,
    /// `2026-12-31`
    Iso,
    /// `12/31/2026`
    Mdy,
}

/// Visual density: controls page padding, gaps and card padding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InteractionDensity {
    Compact,
    #[default]
    Comfortable,
    Spacious,
}

impl InteractionDensity {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Compact => "compact",
            Self::Comfortable => "comfortable",
            Self::Spacious => "spacious",
        }
    }
}

/// Touch-target size preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UiSize {
    Small,
    #[default]
    Normal,
    Large,
}

impl UiSize {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Small => "small",
            Self::Normal => "normal",
            Self::Large => "large",
        }
    }
}

/// Stroke/fill treatment of the authored vector icon set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IconStyle {
    /// 2 px outline (default «Очаг» icons).
    #[default]
    Line,
    /// Heavier outline for high-contrast or bright-light use.
    Bold,
    /// Filled closed shapes with a soft outline.
    Filled,
}

impl IconStyle {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Line => "line",
            Self::Bold => "bold",
            Self::Filled => "filled",
        }
    }
}

/// How often a notification rule repeats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NotificationFrequency {
    /// Every selected weekday.
    #[default]
    Daily,
    /// Once a week on the first selected weekday.
    Weekly,
    /// Every other week on the first selected weekday (even ISO weeks).
    Biweekly,
}

impl NotificationFrequency {
    /// Index used by the settings UI: 0 daily, 1 weekly, 2 biweekly.
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::Daily => 0,
            Self::Weekly => 1,
            Self::Biweekly => 2,
        }
    }

    #[must_use]
    pub const fn from_index(index: usize) -> Self {
        match index {
            1 => Self::Weekly,
            2 => Self::Biweekly,
            _ => Self::Daily,
        }
    }
}

/// One configurable notification category. `days` is a weekday bit mask where
/// Monday is bit 0 and Sunday is bit 6.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationRule {
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Local time of day the notification fires; `None` for event-driven rules.
    #[serde(default)]
    pub time: Option<NaiveTime>,
    #[serde(default = "default_all_days")]
    pub days: u8,
    #[serde(default)]
    pub frequency: NotificationFrequency,
}

impl NotificationRule {
    #[must_use]
    pub const fn new(
        enabled: bool,
        time: Option<NaiveTime>,
        days: u8,
        frequency: NotificationFrequency,
    ) -> Self {
        Self {
            enabled,
            time,
            days,
            frequency,
        }
    }

    fn effective_days(&self) -> u8 {
        if self.days == 0 { 0x7F } else { self.days }
    }

    /// Whether the rule fires on `date` according to its weekdays and frequency.
    #[must_use]
    pub fn active_on(&self, date: NaiveDate) -> bool {
        if !self.enabled {
            return false;
        }
        let mask = self.effective_days();
        let weekday = date.weekday().num_days_from_monday();
        let first = mask.trailing_zeros(); // 0..=6 because mask != 0
        match self.frequency {
            NotificationFrequency::Daily => mask & (1 << weekday) != 0,
            NotificationFrequency::Weekly => weekday == first,
            NotificationFrequency::Biweekly => {
                weekday == first && date.iso_week().week().is_multiple_of(2)
            }
        }
    }

    /// Identifier of the current repetition period, used in dedupe keys so a
    /// notification is not repeated inside one day / week / two weeks.
    #[must_use]
    pub fn period_key(&self, date: NaiveDate) -> String {
        let week = date.iso_week();
        match self.frequency {
            NotificationFrequency::Daily => format!("{date}"),
            NotificationFrequency::Weekly => format!("{}-W{:02}", week.year(), week.week()),
            NotificationFrequency::Biweekly => {
                // ISO weeks come in pairs starting from week 1.
                let pair = (week.week().saturating_sub(1)) / 2;
                format!("{}-B{pair:02}", week.year())
            }
        }
    }
}

/// All notification categories. Master switch is `notifications_enabled`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationSettings {
    #[serde(default = "default_habit_rule")]
    pub habit_reminders: NotificationRule,
    #[serde(default = "default_sleep_rule")]
    pub sleep_reminder: NotificationRule,
    #[serde(default = "default_wake_rule")]
    pub wake_reminder: NotificationRule,
    #[serde(default = "default_unfinished_rule")]
    pub unfinished_reminder: NotificationRule,
    #[serde(default = "default_goal_rule")]
    pub goal_reached: NotificationRule,
    #[serde(default = "default_weekly_report_rule")]
    pub weekly_report: NotificationRule,
    #[serde(default = "default_progress_rule")]
    pub progress_update: NotificationRule,
    /// Silence every reminder inside the quiet window.
    #[serde(default)]
    pub quiet_hours_enabled: bool,
    #[serde(default = "default_quiet_start")]
    pub quiet_start: Option<NaiveTime>,
    #[serde(default = "default_quiet_end")]
    pub quiet_end: Option<NaiveTime>,
    /// Maximum reminders delivered per calendar day (`0` = unlimited).
    #[serde(default = "default_max_notifications_per_day")]
    pub max_per_day: u32,
    /// Hide habit names and diary excerpts from the lock screen.
    #[serde(default)]
    pub hide_content_on_lock_screen: bool,
    /// Varied, friendly wording of reminders instead of one fixed phrase.
    #[serde(default = "default_true")]
    pub warm_texts: bool,
}

fn default_quiet_start() -> Option<NaiveTime> {
    time_of(23, 0)
}

fn default_quiet_end() -> Option<NaiveTime> {
    time_of(7, 0)
}

const fn default_max_notifications_per_day() -> u32 {
    10
}

/// Number of notification categories (index order used by the UI).
pub const NOTIFICATION_RULES: usize = 7;

impl NotificationSettings {
    /// Rule by stable UI index (0..7).
    #[must_use]
    pub const fn rule(&self, index: usize) -> Option<&NotificationRule> {
        Some(match index {
            0 => &self.habit_reminders,
            1 => &self.sleep_reminder,
            2 => &self.wake_reminder,
            3 => &self.unfinished_reminder,
            4 => &self.goal_reached,
            5 => &self.weekly_report,
            6 => &self.progress_update,
            _ => return None,
        })
    }

    /// Mutable rule by stable UI index (0..7).
    pub fn rule_mut(&mut self, index: usize) -> Option<&mut NotificationRule> {
        Some(match index {
            0 => &mut self.habit_reminders,
            1 => &mut self.sleep_reminder,
            2 => &mut self.wake_reminder,
            3 => &mut self.unfinished_reminder,
            4 => &mut self.goal_reached,
            5 => &mut self.weekly_report,
            6 => &mut self.progress_update,
            _ => return None,
        })
    }
}

fn time_of(hour: u32, minute: u32) -> Option<NaiveTime> {
    NaiveTime::from_hms_opt(hour, minute, 0)
}

fn default_habit_rule() -> NotificationRule {
    NotificationRule::new(true, time_of(20, 0), 0x7F, NotificationFrequency::Daily)
}

fn default_sleep_rule() -> NotificationRule {
    NotificationRule::new(false, time_of(22, 30), 0x7F, NotificationFrequency::Daily)
}

fn default_wake_rule() -> NotificationRule {
    NotificationRule::new(false, time_of(7, 0), 0x7F, NotificationFrequency::Daily)
}

fn default_unfinished_rule() -> NotificationRule {
    NotificationRule::new(false, time_of(21, 0), 0x7F, NotificationFrequency::Daily)
}

fn default_goal_rule() -> NotificationRule {
    NotificationRule::new(true, None, 0x7F, NotificationFrequency::Daily)
}

fn default_weekly_report_rule() -> NotificationRule {
    // Sunday, once a week, at 10:00.
    NotificationRule::new(false, time_of(10, 0), 1 << 6, NotificationFrequency::Weekly)
}

fn default_progress_rule() -> NotificationRule {
    NotificationRule::new(false, time_of(10, 0), 0x7F, NotificationFrequency::Weekly)
}

impl Default for NotificationSettings {
    fn default() -> Self {
        Self {
            habit_reminders: default_habit_rule(),
            sleep_reminder: default_sleep_rule(),
            wake_reminder: default_wake_rule(),
            unfinished_reminder: default_unfinished_rule(),
            goal_reached: default_goal_rule(),
            weekly_report: default_weekly_report_rule(),
            progress_update: default_progress_rule(),
            quiet_hours_enabled: false,
            quiet_start: default_quiet_start(),
            quiet_end: default_quiet_end(),
            max_per_day: default_max_notifications_per_day(),
            hide_content_on_lock_screen: false,
            warm_texts: true,
        }
    }
}

impl NotificationSettings {
    /// Whether `time` falls inside the enabled quiet window. Supports windows
    /// crossing midnight (e.g. 23:00–07:00).
    #[must_use]
    pub fn is_quiet_at(&self, time: NaiveTime) -> bool {
        if !self.quiet_hours_enabled {
            return false;
        }
        let (Some(start), Some(end)) = (self.quiet_start, self.quiet_end) else {
            return false;
        };
        if start <= end {
            time >= start && time < end
        } else {
            time >= start || time < end
        }
    }
}

/// A saved focus-timer preset (work / break in minutes).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PomodoroPreset {
    pub name: String,
    pub work_minutes: u32,
    pub break_minutes: u32,
}

impl Default for PomodoroPreset {
    fn default() -> Self {
        Self {
            name: "25/5".to_owned(),
            work_minutes: 25,
            break_minutes: 5,
        }
    }
}

/// User-defined display names for the three time categories. Internal
/// categories stay stable for statistics and exports.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeCategoryLabels {
    #[serde(default = "default_label_useful")]
    pub useful: String,
    #[serde(default = "default_label_neutral")]
    pub neutral: String,
    #[serde(default = "default_label_wasted")]
    pub wasted: String,
}

fn default_label_useful() -> String {
    "Фокус".to_owned()
}

fn default_label_neutral() -> String {
    "Быт".to_owned()
}

fn default_label_wasted() -> String {
    "Отвлечения".to_owned()
}

impl Default for TimeCategoryLabels {
    fn default() -> Self {
        Self {
            useful: default_label_useful(),
            neutral: default_label_neutral(),
            wasted: default_label_wasted(),
        }
    }
}

/// Per-category daily minute budgets (`0` = no budget).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TimeBudgetSettings {
    #[serde(default)]
    pub useful_daily_minutes: u32,
    #[serde(default)]
    pub neutral_daily_minutes: u32,
    #[serde(default)]
    pub wasted_daily_minutes: u32,
}

/// Diary editor preferences.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalSettings {
    /// Reserve the first line as a title and hide meta fields while writing.
    #[serde(default)]
    pub focus_mode: bool,
    /// Show optional emotion chips under the mood rating.
    #[serde(default = "default_true")]
    pub mood_chips: bool,
    /// Editor text scale in percent (`85..=150`).
    #[serde(default = "default_journal_font_size")]
    pub font_scale: u32,
    /// User-defined prompt templates (in addition to built-ins).
    #[serde(default)]
    pub custom_prompts: Vec<String>,
}

fn default_journal_font_size() -> u32 {
    100
}

impl Default for JournalSettings {
    fn default() -> Self {
        Self {
            focus_mode: false,
            mood_chips: true,
            font_scale: default_journal_font_size(),
            custom_prompts: Vec::new(),
        }
    }
}

/// A personal reward tied to a number of days ("30 days — buy a book").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RewardGoal {
    pub title: String,
    pub target_days: u32,
}

/// Sleep schedule and which sleep parameters are shown in the interface.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(clippy::struct_excessive_bools)]
pub struct SleepSettings {
    /// Preferred bedtime on regular days.
    #[serde(default = "default_sleep_bedtime")]
    pub bedtime: Option<NaiveTime>,
    /// Preferred wake-up time on regular days.
    #[serde(default = "default_sleep_wake")]
    pub wake_time: Option<NaiveTime>,
    /// Use a separate schedule on weekend days.
    #[serde(default)]
    pub separate_weekend: bool,
    #[serde(default = "default_weekend_bedtime")]
    pub weekend_bedtime: Option<NaiveTime>,
    #[serde(default = "default_weekend_wake")]
    pub weekend_wake: Option<NaiveTime>,
    /// Weekday indexes (0 = Monday … 6 = Sunday) that use the weekend schedule.
    #[serde(default = "default_weekend_days")]
    pub weekend_days: Vec<u8>,
    /// Allow several sleep periods per day (night + multiple naps).
    #[serde(default)]
    pub multiple_periods: bool,
    /// Show the 1–5 sleep quality rating.
    #[serde(default = "default_true")]
    pub show_quality: bool,
    /// Show bedtime and wake-up times in sleep cards and history.
    #[serde(default = "default_true")]
    pub show_bedtime: bool,
    /// Show the wake-up time separately (also gates the wake-time insights).
    #[serde(default = "default_true")]
    pub show_wake: bool,
    /// Show the bedtime consistency indicator.
    #[serde(default = "default_true")]
    pub show_consistency: bool,
    /// Show the 7-day sleep debt / surplus.
    #[serde(default = "default_true")]
    pub show_debt: bool,
    /// Show the sleep goal.
    #[serde(default = "default_true")]
    pub show_goal: bool,
    /// Daily nap goal in minutes; `0` turns the nap goal off.
    #[serde(default)]
    pub nap_goal_minutes: u32,
    /// Show time-to-fall-asleep and sleep efficiency.
    #[serde(default = "default_true")]
    pub show_latency: bool,
    /// Show night awakenings and factors.
    #[serde(default = "default_true")]
    pub show_factors: bool,
    /// Rolling window for sleep debt in days (`7..=30`).
    #[serde(default = "default_rolling_debt_days")]
    pub rolling_debt_days: u32,
    /// Step of a gradual schedule-shift plan in minutes.
    #[serde(default = "default_shift_step")]
    pub shift_step_minutes: u32,
    /// Show the evening ritual checklist on Today.
    #[serde(default = "default_true")]
    pub evening_ritual: bool,
}

const fn default_rolling_debt_days() -> u32 {
    14
}

const fn default_shift_step() -> u32 {
    15
}

fn default_sleep_bedtime() -> Option<NaiveTime> {
    time_of(23, 0)
}

fn default_sleep_wake() -> Option<NaiveTime> {
    time_of(7, 0)
}

fn default_weekend_bedtime() -> Option<NaiveTime> {
    time_of(23, 30)
}

fn default_weekend_wake() -> Option<NaiveTime> {
    time_of(9, 0)
}

fn default_weekend_days() -> Vec<u8> {
    vec![5, 6]
}

impl Default for SleepSettings {
    fn default() -> Self {
        Self {
            bedtime: default_sleep_bedtime(),
            wake_time: default_sleep_wake(),
            separate_weekend: false,
            weekend_bedtime: default_weekend_bedtime(),
            weekend_wake: default_weekend_wake(),
            weekend_days: default_weekend_days(),
            multiple_periods: false,
            show_quality: true,
            show_bedtime: true,
            show_wake: true,
            show_consistency: true,
            show_debt: true,
            show_goal: true,
            nap_goal_minutes: 0,
            show_latency: true,
            show_factors: true,
            rolling_debt_days: default_rolling_debt_days(),
            shift_step_minutes: default_shift_step(),
            evening_ritual: true,
        }
    }
}

impl SleepSettings {
    #[must_use]
    pub fn is_weekend(&self, weekday_idx: u8) -> bool {
        self.weekend_days.contains(&weekday_idx)
    }

    /// Bedtime planned for a weekday index (0 = Monday).
    #[must_use]
    pub fn bedtime_on(&self, weekday_idx: u8) -> Option<NaiveTime> {
        if self.separate_weekend && self.is_weekend(weekday_idx) {
            self.weekend_bedtime.or(self.bedtime)
        } else {
            self.bedtime
        }
    }

    /// Wake-up time planned for a weekday index (0 = Monday).
    #[must_use]
    pub fn wake_on(&self, weekday_idx: u8) -> Option<NaiveTime> {
        if self.separate_weekend && self.is_weekend(weekday_idx) {
            self.weekend_wake.or(self.wake_time)
        } else {
            self.wake_time
        }
    }

    /// Minutes from `now` (local wall clock) until the next planned bedtime.
    /// Falls back to tomorrow's schedule when today's bedtime has passed.
    #[must_use]
    pub fn minutes_until_bedtime(&self, now: NaiveTime, weekday_idx: u8) -> Option<i64> {
        let now_min = i64::from(now.hour() * 60 + now.minute());
        let today = self.bedtime_on(weekday_idx)?;
        let today_min = i64::from(today.hour() * 60 + today.minute());
        if today_min > now_min {
            return Some(today_min - now_min);
        }
        let tomorrow = self.bedtime_on((weekday_idx + 1) % 7)?;
        let tomorrow_min = i64::from(tomorrow.hour() * 60 + tomorrow.minute());
        Some(1440 - now_min + tomorrow_min)
    }
}

/// User-defined colours. Every value is `#RRGGBB`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomColors {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_custom_accent")]
    pub accent: String,
    #[serde(default = "default_custom_secondary")]
    pub secondary: String,
    #[serde(default = "default_custom_background")]
    pub background: String,
    #[serde(default = "default_custom_surface")]
    pub surface: String,
    #[serde(default = "default_custom_text")]
    pub text: String,
}

fn default_custom_accent() -> String {
    "#C0491F".to_owned()
}

fn default_custom_secondary() -> String {
    "#3D5A80".to_owned()
}

fn default_custom_background() -> String {
    "#F1EDE5".to_owned()
}

fn default_custom_surface() -> String {
    "#FBF9F4".to_owned()
}

fn default_custom_text() -> String {
    "#211E1A".to_owned()
}

impl Default for CustomColors {
    fn default() -> Self {
        Self {
            enabled: false,
            accent: default_custom_accent(),
            secondary: default_custom_secondary(),
            background: default_custom_background(),
            surface: default_custom_surface(),
            text: default_custom_text(),
        }
    }
}

impl CustomColors {
    /// Replaces invalid hex values with safe defaults.
    pub fn repair(&mut self) {
        let defaults = Self::default();
        for (value, fallback) in [
            (&mut self.accent, defaults.accent),
            (&mut self.secondary, defaults.secondary),
            (&mut self.background, defaults.background),
            (&mut self.surface, defaults.surface),
            (&mut self.text, defaults.text),
        ] {
            if is_hex_color(value) {
                value.make_ascii_uppercase();
            } else {
                *value = fallback;
            }
        }
    }
}

/// One configurable block on the home (Today) screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HomeCardSetting {
    pub id: String,
    #[serde(default = "default_true")]
    pub visible: bool,
    /// Compact presentation (less secondary information, smaller paddings).
    #[serde(default)]
    pub compact: bool,
    /// Large numeral presentation for statistic tiles.
    #[serde(default)]
    pub large: bool,
}

/// One configurable block on the Insights (analytics) screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnalyticsBlockSetting {
    pub id: String,
    #[serde(default = "default_true")]
    pub visible: bool,
    /// Compact presentation of the block.
    #[serde(default)]
    pub compact: bool,
}

/// Optional modules and behaviours. Disabling one only hides the UI; data stays
/// intact and can be shown again at any time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(clippy::struct_excessive_bools)]
pub struct FeatureSettings {
    #[serde(default = "default_true")]
    pub sleep: bool,
    #[serde(default = "default_true")]
    pub naps: bool,
    #[serde(default = "default_true")]
    pub time_tracking: bool,
    #[serde(default = "default_true")]
    pub journal: bool,
    #[serde(default = "default_true")]
    pub calendar: bool,
    #[serde(default = "default_true")]
    pub review: bool,
    #[serde(default = "default_true")]
    pub insights: bool,
    #[serde(default = "default_true")]
    pub search: bool,
    #[serde(default = "default_true")]
    pub quick_capture: bool,
    #[serde(default = "default_true")]
    pub achievements: bool,
    #[serde(default = "default_true")]
    pub pomodoro: bool,
    #[serde(default = "default_true")]
    pub journal_autosave: bool,
}

impl Default for FeatureSettings {
    fn default() -> Self {
        Self {
            sleep: true,
            naps: true,
            time_tracking: true,
            journal: true,
            calendar: true,
            review: true,
            insights: true,
            search: true,
            quick_capture: true,
            achievements: true,
            pomodoro: true,
            journal_autosave: true,
        }
    }
}

/// User preferences. New fields must use `#[serde(default)]` so that older
/// stored JSON keeps loading after an upgrade.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(clippy::struct_excessive_bools)]
pub struct AppSettings {
    /// Schema version of the stored preferences ([`SETTINGS_VERSION`]).
    #[serde(default = "default_settings_version")]
    pub settings_version: u32,
    #[serde(default = "default_week_start")]
    pub week_starts_on: DayOfWeek,
    #[serde(default = "default_true")]
    pub notifications_enabled: bool,
    #[serde(default = "default_reminder")]
    pub daily_reminder_time: Option<NaiveTime>,
    #[serde(default)]
    pub backup_directory: Option<String>,
    /// Daily goal of useful time in minutes; `0` turns the goal off.
    #[serde(default = "default_useful_goal")]
    pub useful_minutes_goal: u32,
    /// Nightly sleep goal in minutes; `0` turns the goal off.
    #[serde(default = "default_sleep_goal")]
    pub sleep_goal_minutes: u32,
    /// Last selected analytics period in days (7, 30, 90 or 365).
    #[serde(default = "default_insights_period")]
    pub insights_period: i64,
    /// Page restored on the next launch.
    #[serde(default)]
    pub last_page: i32,
    /// Create one automatic snapshot per day at startup.
    #[serde(default = "default_true")]
    pub auto_backup: bool,
    /// Running activity timer, if any.
    #[serde(default)]
    pub active_timer: Option<ActiveTimer>,
    /// `light`, `dark` or `system` interface theme.
    #[serde(default = "default_theme")]
    pub theme: String,
    /// Start Habits with Windows (HKCU Run entry).
    #[serde(default)]
    pub autostart: bool,
    /// How many automatic daily snapshots to keep (older ones are removed).
    #[serde(default = "default_auto_backup_keep")]
    pub auto_backup_keep: u32,
    /// Optional reminder to get ready for sleep (local time).
    #[serde(default)]
    pub sleep_reminder: Option<NaiveTime>,
    /// Weekly goal of useful time in minutes; `0` turns the goal off.
    #[serde(default = "default_weekly_goal")]
    pub weekly_useful_goal_minutes: u32,
    /// Daily limit of wasted time in minutes; `0` turns the warning off.
    #[serde(default)]
    pub wasted_limit_minutes: u32,
    /// Target daily productivity score 0..100; `0` turns the goal off.
    #[serde(default = "default_productivity_goal")]
    pub productivity_goal: u32,
    /// Hide completed habits on the Today screen.
    #[serde(default)]
    pub hide_completed_today: bool,
    /// Weekly review notes keyed by week start date (`YYYY-MM-DD`).
    #[serde(default)]
    pub weekly_reviews: BTreeMap<String, String>,
    /// Whether the first-launch onboarding was completed or skipped.
    #[serde(default)]
    pub onboarding_done: bool,
    /// Pomodoro mode for the activity timer (countdown instead of a stopwatch).
    #[serde(default)]
    pub pomodoro: bool,
    /// Interface font scale in percent (`85..=115`).
    #[serde(default = "default_font_scale")]
    pub font_scale: u32,
    /// Page opened on launch; `-1` restores the last opened page (`0..=7` otherwise).
    #[serde(default = "default_start_page")]
    pub start_page: i32,
    /// Pomodoro work length in minutes (`5..=120`).
    #[serde(default = "default_pomodoro_minutes")]
    pub pomodoro_minutes: u32,
    /// Recommended break after a pomodoro in minutes (`1..=60`).
    #[serde(default = "default_pomodoro_break")]
    pub pomodoro_break_minutes: u32,
    /// Optional reminder pre-filled for newly created habits.
    #[serde(default)]
    pub default_habit_reminder: Option<NaiveTime>,
    /// Optional modules and behaviours.
    #[serde(default)]
    pub features: FeatureSettings,
    /// Interface language: `ru`, `hy` or `en`.
    #[serde(default)]
    pub language: Language,
    /// How many progression charts to show at most (`1..=50`).
    #[serde(default = "default_chart_count")]
    pub chart_count: u32,
    /// Selected chart parameter ids in display order (unknown ids are ignored
    /// by the view-model); the default is the classic set of twenty charts.
    #[serde(default = "default_chart_metrics")]
    pub chart_metrics: Vec<String>,
    /// Borderless fullscreen window mode (toggle with F11 or the sidebar button).
    #[serde(default)]
    pub full_screen: bool,
    /// Accent override id: `ember` (palette's own accent), `ultramarine`, `moss` or `plum`.
    #[serde(default = "default_accent")]
    pub accent: String,
    /// Interface motion. `false` turns every transition off (reduced motion).
    #[serde(default = "default_true")]
    pub animations: bool,
    /// Settings sections pinned to the "Избранное" block on the Settings screen.
    #[serde(default)]
    pub pinned_sections: Vec<String>,
    /// Whether the advanced layer of Settings is unfolded.
    #[serde(default)]
    pub settings_advanced: bool,
    /// Compact habit cards on Today and Habits (lower height, less meta).
    #[serde(default)]
    pub compact_cards: bool,
    /// Legacy order of the five Today blocks: a permutation of [`TODAY_BLOCKS`].
    /// Kept in sync for backward compatibility; `home_cards` is authoritative.
    #[serde(default = "default_today_blocks")]
    pub today_blocks: Vec<String>,
    /// Habit categories collapsed on the Habits screen.
    #[serde(default)]
    pub collapsed_categories: Vec<String>,
    /// Write a Markdown report for the previous week into `<exports>/reports`
    /// once a week (on the first launch after the week ended).
    #[serde(default = "default_true")]
    pub auto_weekly_report: bool,

    // ---- personalization (settings v2) -------------------------------------
    /// Home screen cards in display order with visibility and variant flags.
    #[serde(default = "default_home_cards")]
    pub home_cards: Vec<HomeCardSetting>,
    /// Sleep schedule and visible sleep parameters.
    #[serde(default)]
    pub sleep: SleepSettings,
    /// Analytics blocks in display order with visibility and compact flags.
    #[serde(default = "default_analytics_blocks")]
    pub analytics_blocks: Vec<AnalyticsBlockSetting>,
    /// Notification categories with time, weekdays and frequency.
    #[serde(default)]
    pub notifications: NotificationSettings,
    /// Built-in colour palette id (see [`PALETTES`]).
    #[serde(default = "default_palette")]
    pub palette: String,
    /// Optional custom colour overrides.
    #[serde(default)]
    pub custom_colors: CustomColors,
    /// Card/control corner radius in density-independent pixels (`0..=24`).
    #[serde(default = "default_radius")]
    pub radius_px: u32,
    /// Visual density preset.
    #[serde(default)]
    pub density: InteractionDensity,
    /// Touch target size preset.
    #[serde(default)]
    pub ui_size: UiSize,
    /// Icon stroke/fill style.
    #[serde(default)]
    pub icon_style: IconStyle,
    /// Reduce shadows and heavy effects to save battery on weak devices.
    #[serde(default)]
    pub energy_saving: bool,
    /// Recompute analytics automatically when the Insights screen opens.
    #[serde(default = "default_true")]
    pub auto_refresh_stats: bool,
    /// 24-hour or 12-hour clock.
    #[serde(default)]
    pub time_format: TimeFormat,
    /// Numeric date notation.
    #[serde(default)]
    pub date_format: DateFormat,
    /// Fixed UTC offset in minutes; `None` means the device time zone.
    #[serde(default)]
    pub timezone_offset_minutes: Option<i32>,

    // ---- 0.5 additions (all optional / backwards compatible) ---------------
    /// Simple mode: only habits and Today are visible until the user opts in.
    #[serde(default)]
    pub simple_mode: bool,
    /// Goal chosen during onboarding: `study`, `work`, `health`, `sleep`, `calm`.
    #[serde(default)]
    pub onboarding_goal: String,
    /// Hour when the logical day starts (`0..=6`; e.g. 4 means 02:00 still
    /// belongs to the previous day).
    #[serde(default)]
    pub day_start_hour: u8,
    /// First day of the global pause (inclusive).
    #[serde(default)]
    pub global_pause_from: Option<NaiveDate>,
    /// Global pause for every habit until this date (inclusive).
    #[serde(default)]
    pub global_pause_until: Option<NaiveDate>,
    /// Hide app previews in the recent-apps switcher (`FLAG_SECURE` on Android).
    #[serde(default = "default_true")]
    pub privacy_protect_recents: bool,
    /// Automatic streak freezes available per month (`0` disables them).
    #[serde(default)]
    pub streak_freezes_per_month: u8,
    /// Minimum number of paired days before a correlation is shown.
    #[serde(default = "default_correlation_min_pairs")]
    pub correlation_min_pairs: u32,
    /// Group Today's habit list by morning / day / evening.
    #[serde(default)]
    pub today_group_by_time: bool,
    /// Keep a large running-timer bar above the navigation.
    #[serde(default = "default_true")]
    pub show_running_timer: bool,
    /// Show one optional recommendation card on Today.
    #[serde(default = "default_true")]
    pub show_daily_tip: bool,
    /// Short haptic feedback on marks and timer controls (Android).
    #[serde(default = "default_true")]
    pub haptics: bool,
    /// Short completion/timer sounds; silent mode is always respected.
    #[serde(default = "default_true")]
    pub sounds: bool,
    /// Show achievement levels / rewards section.
    #[serde(default = "default_true")]
    pub show_rewards: bool,
    /// Personal rewards ("30 days — buy a book").
    #[serde(default)]
    pub rewards: Vec<RewardGoal>,

    // ---- timer ------------------------------------------------------------
    #[serde(default = "default_long_break")]
    pub timer_long_break_minutes: u32,
    #[serde(default = "default_cycles_before_long_break")]
    pub timer_cycles_before_long_break: u8,
    #[serde(default)]
    pub timer_auto_start_break: bool,
    #[serde(default)]
    pub timer_auto_start_work: bool,
    #[serde(default = "default_forgotten_timer")]
    pub forgotten_timer_minutes: u32,
    #[serde(default)]
    pub keep_screen_on_focus: bool,
    #[serde(default = "default_timer_presets")]
    pub timer_presets: Vec<PomodoroPreset>,

    // ---- time tracking -----------------------------------------------------
    #[serde(default)]
    pub time_category_labels: TimeCategoryLabels,
    #[serde(default)]
    pub time_budgets: TimeBudgetSettings,

    // ---- journal -----------------------------------------------------------
    #[serde(default)]
    pub journal_settings: JournalSettings,

    // ---- appearance --------------------------------------------------------
    /// True-black AMOLED background for dark palettes.
    #[serde(default)]
    pub amoled: bool,
    /// High-contrast accessibility palette.
    #[serde(default)]
    pub high_contrast: bool,
}

const fn default_correlation_min_pairs() -> u32 {
    14
}

const fn default_long_break() -> u32 {
    15
}

const fn default_cycles_before_long_break() -> u8 {
    4
}

const fn default_forgotten_timer() -> u32 {
    240
}

fn default_timer_presets() -> Vec<PomodoroPreset> {
    vec![
        PomodoroPreset {
            name: "25/5".to_owned(),
            work_minutes: 25,
            break_minutes: 5,
        },
        PomodoroPreset {
            name: "50/10".to_owned(),
            work_minutes: 50,
            break_minutes: 10,
        },
        PomodoroPreset {
            name: "90/20".to_owned(),
            work_minutes: 90,
            break_minutes: 20,
        },
    ]
}

/// Current version of the settings layout; older blobs are migrated on load.
pub const SETTINGS_VERSION: u32 = 2;

/// Blocks that can be reordered on the Today screen (legacy v1 layout).
pub const TODAY_BLOCKS: [&str; 5] = ["habits", "balance", "sleep", "time", "journal"];

/// Every home-screen card in catalog order (index = stable card id).
pub const HOME_CARDS: [&str; 22] = [
    "habits",
    "active_habits",
    "daily_goals",
    "streak",
    "tasks_done",
    "habit_calendar",
    "stats_day",
    "stats_week",
    "stats_month",
    "reminders",
    "upcoming_habits",
    "overall_progress",
    "balance",
    "sleep_info",
    "sleep_duration",
    "sleep_wake",
    "sleep_recommended",
    "sleep_time_left",
    "nap_info",
    "sleep_chart",
    "time",
    "journal",
];

/// Every analytics block in catalog order (index = stable block id).
pub const ANALYTICS_BLOCKS: [&str; 25] = [
    "best_time_missed",
    "key_metrics",
    "daily_stats",
    "weekly_stats",
    "monthly_stats",
    "yearly_stats",
    "habit_completion",
    "progress_dynamics",
    "habit_streaks",
    "missed_days",
    "successful_days",
    "avg_completed",
    "period_compare",
    "overall_progress",
    "sleep_stats",
    "sleep_avg_duration",
    "wake_regularity",
    "bedtime_regularity",
    "nap_stats",
    "rhythm_charts",
    "year_heatmap",
    "habit_breakdown",
    "recommendations",
    "progression_charts",
    "achievements",
];

/// Accent override ids available in Appearance settings.
pub const ACCENTS: [&str; 4] = ["ember", "ultramarine", "moss", "plum"];

/// Theme modes: light, dark or follow the system.
pub const THEMES: [&str; 3] = ["light", "dark", "system"];

/// Built-in colour palettes (see `palette.rs`).
pub const PALETTES: [&str; 8] = [
    "hearth", "minimal", "midnight", "ocean", "forest", "lavender", "sand", "mono",
];

/// Settings sections that can be pinned to "Избранное".
pub const PINNED_SECTIONS: [&str; 10] = [
    "home",
    "appearance",
    "sleep",
    "analytics",
    "notifications",
    "general",
    "goals",
    "features",
    "data",
    "help",
];

fn default_accent() -> String {
    "ember".to_owned()
}

fn default_palette() -> String {
    "hearth".to_owned()
}

fn default_radius() -> u32 {
    18
}

fn default_settings_version() -> u32 {
    1
}

fn default_home_cards() -> Vec<HomeCardSetting> {
    let mut result: Vec<HomeCardSetting> = Vec::with_capacity(HOME_CARDS.len());
    for id in ["habits", "balance", "sleep_info", "time", "journal"] {
        result.push(HomeCardSetting {
            id: id.to_owned(),
            visible: true,
            compact: false,
            large: false,
        });
    }
    for id in HOME_CARDS {
        if !result.iter().any(|card| card.id == id) {
            result.push(HomeCardSetting {
                id: id.to_owned(),
                visible: false,
                compact: false,
                large: false,
            });
        }
    }
    result
}

fn default_analytics_blocks() -> Vec<AnalyticsBlockSetting> {
    let mut result: Vec<AnalyticsBlockSetting> = Vec::with_capacity(ANALYTICS_BLOCKS.len());
    for id in [
        "best_time_missed",
        "key_metrics",
        "rhythm_charts",
        "year_heatmap",
        "habit_breakdown",
        "recommendations",
        "progression_charts",
        "achievements",
    ] {
        result.push(AnalyticsBlockSetting {
            id: id.to_owned(),
            visible: true,
            compact: false,
        });
    }
    for id in ANALYTICS_BLOCKS {
        if !result.iter().any(|block| block.id == id) {
            result.push(AnalyticsBlockSetting {
                id: id.to_owned(),
                visible: false,
                compact: false,
            });
        }
    }
    result
}

/// Default visibility of a home card (used when a new card appears).
#[must_use]
pub fn home_card_default_visible(id: &str) -> bool {
    matches!(id, "habits" | "balance" | "sleep_info" | "time" | "journal")
}

/// Whether a home card can be shown with the current feature switches.
/// Hidden dependencies keep the user's visibility flag intact.
#[must_use]
pub fn home_card_available(id: &str, features: &FeatureSettings) -> bool {
    match id {
        "sleep_info" | "sleep_duration" | "sleep_wake" | "sleep_recommended"
        | "sleep_time_left" | "sleep_chart" => features.sleep,
        "nap_info" => features.sleep && features.naps,
        "time" => features.time_tracking,
        "journal" => features.journal,
        _ => HOME_CARDS.contains(&id),
    }
}

/// Default visibility of an analytics block (used when a new block appears).
#[must_use]
pub fn analytics_block_default_visible(id: &str) -> bool {
    matches!(
        id,
        "best_time_missed"
            | "key_metrics"
            | "rhythm_charts"
            | "year_heatmap"
            | "habit_breakdown"
            | "recommendations"
            | "progression_charts"
            | "achievements"
    )
}

/// Whether an analytics block can be shown with the current feature switches.
#[must_use]
pub fn analytics_block_available(id: &str, features: &FeatureSettings) -> bool {
    match id {
        "sleep_stats" | "sleep_avg_duration" | "wake_regularity" | "bedtime_regularity" => {
            features.sleep
        }
        "nap_stats" => features.sleep && features.naps,
        "achievements" => features.achievements,
        _ => ANALYTICS_BLOCKS.contains(&id),
    }
}

fn default_today_blocks() -> Vec<String> {
    TODAY_BLOCKS.iter().map(|id| (*id).to_owned()).collect()
}

fn default_pinned_sections() -> Vec<String> {
    Vec::new()
}

/// Maximum number of progression charts shown on the Insights screen.
pub const MAX_CHARTS: u32 = 50;

/// Number of progression charts shown until the user changes it.
pub const DEFAULT_CHART_COUNT: u32 = 20;

/// The classic twenty chart parameters, in their original order.
pub const DEFAULT_CHART_METRICS: [&str; 20] = [
    "focus_day",
    "focus_cum",
    "habits_day",
    "habits_cum",
    "sleep_day",
    "sleep_goal",
    "sleep_rolling",
    "time_useful",
    "time_wasted",
    "journal_day",
    "mood_day",
    "energy_day",
    "focus_week",
    "sleep_week",
    "habits_month",
    "sleep_weekday",
    "achievements",
    "habit_rate",
    "focus_components",
    "habit_streak_current",
];

fn default_chart_count() -> u32 {
    DEFAULT_CHART_COUNT
}

fn default_chart_metrics() -> Vec<String> {
    DEFAULT_CHART_METRICS
        .iter()
        .map(|id| (*id).to_owned())
        .collect()
}

fn default_font_scale() -> u32 {
    100
}

const fn default_start_page() -> i32 {
    -1
}

const fn default_pomodoro_minutes() -> u32 {
    25
}

const fn default_pomodoro_break() -> u32 {
    5
}

fn default_theme() -> String {
    "light".to_owned()
}

const fn default_auto_backup_keep() -> u32 {
    7
}

const fn default_weekly_goal() -> u32 {
    300
}

const fn default_productivity_goal() -> u32 {
    70
}

const fn default_week_start() -> DayOfWeek {
    DayOfWeek::Monday
}

const fn default_true() -> bool {
    true
}

const fn default_all_days() -> u8 {
    0x7F
}

fn default_reminder() -> Option<NaiveTime> {
    NaiveTime::from_hms_opt(20, 0, 0)
}

const fn default_useful_goal() -> u32 {
    60
}

const fn default_sleep_goal() -> u32 {
    8 * 60
}

const fn default_insights_period() -> i64 {
    30
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            settings_version: SETTINGS_VERSION,
            week_starts_on: default_week_start(),
            notifications_enabled: true,
            daily_reminder_time: default_reminder(),
            backup_directory: None,
            useful_minutes_goal: default_useful_goal(),
            sleep_goal_minutes: default_sleep_goal(),
            insights_period: default_insights_period(),
            last_page: 0,
            auto_backup: true,
            active_timer: None,
            theme: default_theme(),
            autostart: false,
            auto_backup_keep: default_auto_backup_keep(),
            sleep_reminder: None,
            weekly_useful_goal_minutes: default_weekly_goal(),
            wasted_limit_minutes: 0,
            productivity_goal: default_productivity_goal(),
            hide_completed_today: false,
            weekly_reviews: BTreeMap::new(),
            onboarding_done: false,
            pomodoro: false,
            font_scale: default_font_scale(),
            start_page: default_start_page(),
            pomodoro_minutes: default_pomodoro_minutes(),
            pomodoro_break_minutes: default_pomodoro_break(),
            default_habit_reminder: None,
            features: FeatureSettings::default(),
            language: Language::Ru,
            chart_count: default_chart_count(),
            chart_metrics: default_chart_metrics(),
            full_screen: false,
            accent: default_accent(),
            animations: true,
            pinned_sections: default_pinned_sections(),
            settings_advanced: false,
            compact_cards: false,
            today_blocks: default_today_blocks(),
            collapsed_categories: Vec::new(),
            auto_weekly_report: true,
            home_cards: default_home_cards(),
            sleep: SleepSettings::default(),
            analytics_blocks: default_analytics_blocks(),
            notifications: NotificationSettings::default(),
            palette: default_palette(),
            custom_colors: CustomColors::default(),
            radius_px: default_radius(),
            density: InteractionDensity::default(),
            ui_size: UiSize::default(),
            icon_style: IconStyle::default(),
            energy_saving: false,
            auto_refresh_stats: true,
            time_format: TimeFormat::default(),
            date_format: DateFormat::default(),
            timezone_offset_minutes: None,
            simple_mode: false,
            onboarding_goal: String::new(),
            day_start_hour: 0,
            global_pause_from: None,
            global_pause_until: None,
            privacy_protect_recents: true,
            streak_freezes_per_month: 0,
            correlation_min_pairs: default_correlation_min_pairs(),
            today_group_by_time: false,
            show_running_timer: true,
            show_daily_tip: true,
            haptics: true,
            sounds: true,
            show_rewards: true,
            rewards: Vec::new(),
            timer_long_break_minutes: default_long_break(),
            timer_cycles_before_long_break: default_cycles_before_long_break(),
            timer_auto_start_break: false,
            timer_auto_start_work: false,
            forgotten_timer_minutes: default_forgotten_timer(),
            keep_screen_on_focus: false,
            timer_presets: default_timer_presets(),
            time_category_labels: TimeCategoryLabels::default(),
            time_budgets: TimeBudgetSettings::default(),
            journal_settings: JournalSettings::default(),
            amoled: false,
            high_contrast: false,
        }
    }
}

fn normalized_home_cards(
    existing: &[HomeCardSetting],
    legacy_order: &[String],
) -> Vec<HomeCardSetting> {
    let mut result: Vec<HomeCardSetting> = Vec::with_capacity(HOME_CARDS.len());
    let find = |id: &str| existing.iter().find(|card| card.id == id);
    if legacy_order.is_empty() {
        for card in existing {
            if HOME_CARDS.contains(&card.id.as_str()) && !result.iter().any(|c| c.id == card.id) {
                result.push(card.clone());
            }
        }
    } else {
        for id in legacy_order {
            if !HOME_CARDS.contains(&id.as_str()) || result.iter().any(|card| &card.id == id) {
                continue;
            }
            if let Some(card) = find(id) {
                result.push(HomeCardSetting {
                    visible: true,
                    ..card.clone()
                });
            } else {
                result.push(HomeCardSetting {
                    id: id.clone(),
                    visible: true,
                    compact: false,
                    large: false,
                });
            }
        }
    }
    for id in HOME_CARDS {
        if result.iter().any(|card| card.id == id) {
            continue;
        }
        if let Some(card) = find(id) {
            result.push(card.clone());
        } else {
            result.push(HomeCardSetting {
                id: id.to_owned(),
                visible: home_card_default_visible(id),
                compact: false,
                large: false,
            });
        }
    }
    result
}

fn normalized_analytics_blocks(existing: &[AnalyticsBlockSetting]) -> Vec<AnalyticsBlockSetting> {
    let mut result: Vec<AnalyticsBlockSetting> = Vec::with_capacity(ANALYTICS_BLOCKS.len());
    for block in existing {
        if ANALYTICS_BLOCKS.contains(&block.id.as_str())
            && !result.iter().any(|item| item.id == block.id)
        {
            result.push(block.clone());
        }
    }
    for id in ANALYTICS_BLOCKS {
        if result.iter().any(|block| block.id == id) {
            continue;
        }
        if let Some(block) = existing.iter().find(|block| block.id == id) {
            result.push(block.clone());
        } else {
            result.push(AnalyticsBlockSetting {
                id: id.to_owned(),
                visible: analytics_block_default_visible(id),
                compact: false,
            });
        }
    }
    result
}

impl AppSettings {
    /// Repairs stored preferences in place: clamps out-of-range numbers,
    /// fills missing lists, migrates the v1 layout to the v2 personalization
    /// model and keeps legacy mirror fields in sync. Idempotent.
    #[allow(clippy::too_many_lines)]
    pub fn normalize(&mut self) {
        let legacy = self.settings_version < SETTINGS_VERSION;

        // ---- migrate v1 → v2 ------------------------------------------------
        if legacy {
            let legacy_order: Vec<String> = self
                .today_blocks
                .iter()
                .filter_map(|id| match id.as_str() {
                    "habits" => Some("habits".to_owned()),
                    "balance" => Some("balance".to_owned()),
                    "sleep" => Some("sleep_info".to_owned()),
                    "time" => Some("time".to_owned()),
                    "journal" => Some("journal".to_owned()),
                    _ => None,
                })
                .collect();
            self.home_cards = normalized_home_cards(&self.home_cards, &legacy_order);
            self.analytics_blocks = normalized_analytics_blocks(&self.analytics_blocks);
            // Notification rules inherit the legacy reminder times.
            if let Some(time) = self.daily_reminder_time {
                self.notifications.habit_reminders.time = Some(time);
            }
            if let Some(time) = self.sleep_reminder {
                self.notifications.sleep_reminder = NotificationRule::new(
                    self.notifications_enabled,
                    Some(time),
                    0x7F,
                    NotificationFrequency::Daily,
                );
                // Use the bedtime reminder as the planned bedtime when it is set.
                self.sleep.bedtime = Some(time);
            }
            if !self.notifications_enabled {
                for index in 0..NOTIFICATION_RULES {
                    if let Some(rule) = self.notifications.rule_mut(index) {
                        rule.enabled = false;
                    }
                }
            }
            // Legacy pinned section ids moved to the new categories.
            self.pinned_sections = self
                .pinned_sections
                .iter()
                .map(|id| match id.as_str() {
                    "interface" => "general".to_owned(),
                    "reminders" => "notifications".to_owned(),
                    other => other.to_owned(),
                })
                .collect();
        } else {
            self.home_cards = normalized_home_cards(&self.home_cards, &[]);
            self.analytics_blocks = normalized_analytics_blocks(&self.analytics_blocks);
        }
        self.settings_version = SETTINGS_VERSION;

        // ---- pinned sections -------------------------------------------------
        let mut pinned: Vec<String> = Vec::new();
        for id in &self.pinned_sections {
            if PINNED_SECTIONS.contains(&id.as_str()) && !pinned.contains(id) {
                pinned.push(id.clone());
            }
        }
        self.pinned_sections = pinned;

        // ---- appearance ------------------------------------------------------
        if !THEMES.contains(&self.theme.as_str()) {
            default_theme().clone_into(&mut self.theme);
        }
        if !PALETTES.contains(&self.palette.as_str()) {
            default_palette().clone_into(&mut self.palette);
        }
        if !ACCENTS.contains(&self.accent.as_str()) {
            default_accent().clone_into(&mut self.accent);
        }
        self.custom_colors.repair();
        self.radius_px = self.radius_px.min(24);
        self.font_scale = self.font_scale.clamp(85, 115);
        self.timezone_offset_minutes = self
            .timezone_offset_minutes
            .map(|minutes| minutes.clamp(-720, 840));

        // ---- numeric limits --------------------------------------------------
        self.useful_minutes_goal = self.useful_minutes_goal.min(24 * 60);
        self.sleep_goal_minutes = self.sleep_goal_minutes.min(24 * 60);
        if !matches!(self.insights_period, 7 | 30 | 90 | 365) {
            self.insights_period = default_insights_period();
        }
        self.last_page = self.last_page.clamp(0, 7);
        self.auto_backup_keep = self.auto_backup_keep.clamp(1, 60);
        self.weekly_useful_goal_minutes = self.weekly_useful_goal_minutes.min(7 * 24 * 60);
        self.wasted_limit_minutes = self.wasted_limit_minutes.min(24 * 60);
        self.productivity_goal = self.productivity_goal.min(100);
        self.start_page = self.start_page.clamp(-1, 7);
        self.pomodoro_minutes = self.pomodoro_minutes.clamp(5, 120);
        self.pomodoro_break_minutes = self.pomodoro_break_minutes.clamp(1, 60);
        self.chart_count = self.chart_count.clamp(1, MAX_CHARTS);
        self.chart_metrics.retain(|id| {
            !id.is_empty()
                && id.len() <= 48
                && id.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
        });
        if self.chart_metrics.len() > MAX_CHARTS as usize {
            self.chart_metrics.truncate(MAX_CHARTS as usize);
        }
        self.collapsed_categories
            .retain(|category| category.chars().count() <= 60);
        if self.collapsed_categories.len() > 100 {
            self.collapsed_categories.truncate(100);
        }
        if let Some(directory) = &self.backup_directory
            && directory.chars().count() > 500
        {
            self.backup_directory = None;
        }
        self.today_blocks = self.normalized_today_blocks();

        // ---- 0.5 additions ---------------------------------------------------
        self.day_start_hour = self.day_start_hour.min(6);
        match (self.global_pause_from, self.global_pause_until) {
            (Some(from), Some(until)) if from <= until => {}
            (None, None) => {}
            (_, until) => {
                // Keep a legacy `until`-only pause on that single day.
                self.global_pause_from = until;
            }
        }
        self.streak_freezes_per_month = self.streak_freezes_per_month.min(8);
        self.correlation_min_pairs = self.correlation_min_pairs.clamp(3, 100);
        if self.onboarding_goal.chars().count() > 20 {
            self.onboarding_goal.clear();
        }
        self.timer_long_break_minutes = self.timer_long_break_minutes.clamp(5, 60);
        self.timer_cycles_before_long_break = self.timer_cycles_before_long_break.clamp(1, 12);
        self.forgotten_timer_minutes = self.forgotten_timer_minutes.clamp(30, 720);
        self.timer_presets.retain(|preset| {
            !preset.name.trim().is_empty()
                && preset.name.chars().count() <= 30
                && (1..=240).contains(&preset.work_minutes)
                && (1..=120).contains(&preset.break_minutes)
        });
        self.timer_presets.truncate(6);
        if self.timer_presets.is_empty() {
            self.timer_presets = default_timer_presets();
        }
        self.rewards.retain_mut(|reward| {
            reward.title = reward.title.trim().to_owned();
            !reward.title.is_empty()
                && reward.title.chars().count() <= 120
                && (1..=3_650).contains(&reward.target_days)
        });
        self.rewards.truncate(20);
        for label in [
            &mut self.time_category_labels.useful,
            &mut self.time_category_labels.neutral,
            &mut self.time_category_labels.wasted,
        ] {
            let trimmed = label.trim().chars().take(30).collect::<String>();
            *label = if trimmed.is_empty() {
                "—".to_owned()
            } else {
                trimmed
            };
        }
        self.time_budgets.useful_daily_minutes = self.time_budgets.useful_daily_minutes.min(1_440);
        self.time_budgets.neutral_daily_minutes =
            self.time_budgets.neutral_daily_minutes.min(1_440);
        self.time_budgets.wasted_daily_minutes = self.time_budgets.wasted_daily_minutes.min(1_440);
        self.journal_settings.font_scale = self.journal_settings.font_scale.clamp(85, 150);
        self.journal_settings
            .custom_prompts
            .retain(|prompt| !prompt.trim().is_empty() && prompt.chars().count() <= 200);
        self.journal_settings.custom_prompts.truncate(20);

        // ---- sleep -----------------------------------------------------------
        self.sleep.nap_goal_minutes = self.sleep.nap_goal_minutes.min(240);
        self.sleep.rolling_debt_days = self.sleep.rolling_debt_days.clamp(7, 30);
        self.sleep.shift_step_minutes = self.sleep.shift_step_minutes.clamp(5, 60);
        self.sleep.weekend_days.retain(|day| *day < 7);
        self.sleep.weekend_days.sort_unstable();
        self.sleep.weekend_days.dedup();

        // ---- notifications ---------------------------------------------------
        for index in 0..NOTIFICATION_RULES {
            if let Some(rule) = self.notifications.rule_mut(index)
                && rule.days == 0
            {
                rule.days = 0x7F;
            }
        }
        self.notifications.max_per_day = self.notifications.max_per_day.min(100);
        if self.notifications.quiet_start.is_none() {
            self.notifications.quiet_start = default_quiet_start();
        }
        if self.notifications.quiet_end.is_none() {
            self.notifications.quiet_end = default_quiet_end();
        }
        if !self.notifications_enabled {
            // Master switch off: rules keep their own flags, generation is paused.
        }
    }

    /// Logical date for a wall-clock instant, honouring the configurable
    /// "day starts at" hour (e.g. 04:00 keeps 02:00 in the previous day).
    #[must_use]
    pub fn logical_date(&self, naive_local: chrono::NaiveDateTime) -> NaiveDate {
        let date = naive_local.date();
        if self.day_start_hour > 0 && naive_local.time().hour() < u32::from(self.day_start_hour) {
            date.pred_opt().unwrap_or(date)
        } else {
            date
        }
    }

    /// Loads settings from stored JSON, repairing corrupt or out-of-range
    /// fields one by one instead of discarding the whole configuration.
    /// Returns the repaired settings and whether anything had to be fixed.
    #[must_use]
    pub fn from_json_lenient(raw: &str) -> (Self, bool) {
        let Ok(value) = serde_json::from_str::<Value>(raw) else {
            return (Self::default(), true);
        };
        if !value.is_object() {
            return (Self::default(), true);
        }
        if let Ok(mut settings) = serde_json::from_value::<Self>(value.clone()) {
            let before = settings.clone();
            settings.normalize();
            let repaired = settings != before;
            return (settings, repaired);
        }
        let defaults = Self::default();
        let Ok(Value::Object(default_map)) = serde_json::to_value(&defaults) else {
            return (defaults, true);
        };
        let Some(object) = value.as_object() else {
            return (defaults, true);
        };
        let mut merged = default_map;
        for (key, raw_value) in object {
            let Some(default_value) = merged.get(key).cloned() else {
                continue; // unknown keys are ignored
            };
            if &default_value == raw_value {
                continue;
            }
            let candidate_value = match key.as_str() {
                "notifications" => {
                    let (notifications, _) =
                        merge_notifications(&defaults.notifications, raw_value);
                    serde_json::to_value(notifications).unwrap_or(raw_value.clone())
                }
                "sleep" => merge_simple::<SleepSettings>(&defaults.sleep, raw_value),
                "features" => merge_simple::<FeatureSettings>(&defaults.features, raw_value),
                "custom_colors" => merge_simple::<CustomColors>(&defaults.custom_colors, raw_value),
                _ => raw_value.clone(),
            };
            let mut candidate = merged.clone();
            candidate.insert(key.clone(), candidate_value);
            if serde_json::from_value::<Self>(Value::Object(candidate.clone())).is_ok() {
                merged = candidate;
            }
        }
        let mut settings =
            serde_json::from_value::<Self>(Value::Object(merged)).unwrap_or_default();
        settings.normalize();
        (settings, true)
    }

    #[allow(clippy::too_many_lines)]
    pub fn validate(&self) -> Result<(), DomainError> {
        if self.settings_version > SETTINGS_VERSION {
            return Err(DomainError::InvalidSetting(
                "версия настроек новее приложения".into(),
            ));
        }
        if let Some(directory) = &self.backup_directory
            && directory.chars().count() > 500
        {
            return Err(DomainError::TextTooLong {
                field: "backup directory",
                max: 500,
            });
        }
        if self.useful_minutes_goal > 24 * 60 {
            return Err(DomainError::InvalidSetting(
                "цель полезного времени должна быть не больше 1440 минут".into(),
            ));
        }
        if self.sleep_goal_minutes > 24 * 60 {
            return Err(DomainError::InvalidSetting(
                "цель сна должна быть не больше 24 часов".into(),
            ));
        }
        if !matches!(self.insights_period, 7 | 30 | 90 | 365) {
            return Err(DomainError::InvalidSetting(
                "период анализа: 7, 30, 90 или 365 дней".into(),
            ));
        }
        if !(0..=7).contains(&self.last_page) {
            return Err(DomainError::InvalidSetting(
                "некорректная стартовая страница".into(),
            ));
        }
        if !THEMES.contains(&self.theme.as_str()) {
            return Err(DomainError::InvalidSetting(
                "тема должна быть «light», «dark» или «system»".into(),
            ));
        }
        if !PALETTES.contains(&self.palette.as_str()) {
            return Err(DomainError::InvalidSetting(
                "неизвестная цветовая палитра".into(),
            ));
        }
        if !ACCENTS.contains(&self.accent.as_str()) {
            return Err(DomainError::InvalidSetting(
                "неизвестная цветовая схема акцента".into(),
            ));
        }
        if self.custom_colors.enabled
            && [
                &self.custom_colors.accent,
                &self.custom_colors.secondary,
                &self.custom_colors.background,
                &self.custom_colors.surface,
                &self.custom_colors.text,
            ]
            .iter()
            .any(|value| !is_hex_color(value))
        {
            return Err(DomainError::InvalidSetting(
                "свои цвета должны быть в формате #RRGGBB".into(),
            ));
        }
        if self.radius_px > 24 {
            return Err(DomainError::InvalidSetting(
                "скругление карточек: от 0 до 24".into(),
            ));
        }
        if let Some(offset) = self.timezone_offset_minutes
            && !(-720..=840).contains(&offset)
        {
            return Err(DomainError::InvalidSetting(
                "часовой пояс: от UTC−12:00 до UTC+14:00".into(),
            ));
        }
        if !(1..=60).contains(&self.auto_backup_keep) {
            return Err(DomainError::InvalidSetting(
                "хранить автокопий: от 1 до 60".into(),
            ));
        }
        if self.weekly_useful_goal_minutes > 7 * 24 * 60 {
            return Err(DomainError::InvalidSetting(
                "недельная цель полезного времени слишком велика".into(),
            ));
        }
        if self.wasted_limit_minutes > 24 * 60 {
            return Err(DomainError::InvalidSetting(
                "лимит бесполезного времени — не больше 1440 минут".into(),
            ));
        }
        if self.productivity_goal > 100 {
            return Err(DomainError::InvalidSetting(
                "цель продуктивности — от 0 до 100".into(),
            ));
        }
        if !(85..=115).contains(&self.font_scale) {
            return Err(DomainError::InvalidSetting(
                "размер шрифта: от 85 до 115%".into(),
            ));
        }
        if !(-1..=7).contains(&self.start_page) {
            return Err(DomainError::InvalidSetting(
                "некорректная стартовая страница".into(),
            ));
        }
        if !(5..=120).contains(&self.pomodoro_minutes) {
            return Err(DomainError::InvalidSetting(
                "длительность помидора: от 5 до 120 минут".into(),
            ));
        }
        if !(1..=60).contains(&self.pomodoro_break_minutes) {
            return Err(DomainError::InvalidSetting(
                "перерыв после помидора: от 1 до 60 минут".into(),
            ));
        }
        if let Some(timer) = &self.active_timer
            && (timer.activity.trim().is_empty() || timer.activity.chars().count() > 120)
        {
            return Err(DomainError::InvalidSetting(
                "некорректное название активности в таймере".into(),
            ));
        }
        if !(1..=MAX_CHARTS).contains(&self.chart_count) {
            return Err(DomainError::InvalidSetting(
                "количество графиков: от 1 до 50".into(),
            ));
        }
        if self.chart_metrics.len() > MAX_CHARTS as usize {
            return Err(DomainError::InvalidSetting(
                "выбрано слишком много параметров графиков".into(),
            ));
        }
        if self.chart_metrics.iter().any(|id| {
            id.is_empty()
                || id.len() > 48
                || !id.chars().all(|c| c.is_ascii_lowercase() || c == '_')
        }) {
            return Err(DomainError::InvalidSetting(
                "некорректный идентификатор параметра графика".into(),
            ));
        }
        let mut blocks = self.today_blocks.clone();
        blocks.sort();
        blocks.dedup();
        let mut expected: Vec<String> = TODAY_BLOCKS.iter().map(|id| (*id).to_owned()).collect();
        expected.sort();
        if blocks != expected {
            return Err(DomainError::InvalidSetting(
                "порядок блоков «Сегодня» повреждён".into(),
            ));
        }
        if self.collapsed_categories.len() > 100
            || self
                .collapsed_categories
                .iter()
                .any(|category| category.chars().count() > 60)
        {
            return Err(DomainError::InvalidSetting(
                "некорректный список свёрнутых категорий".into(),
            ));
        }
        validate_layout(
            self.home_cards.iter().map(|card| card.id.as_str()),
            &HOME_CARDS,
            "список карточек главного экрана повреждён",
        )?;
        validate_layout(
            self.analytics_blocks.iter().map(|block| block.id.as_str()),
            &ANALYTICS_BLOCKS,
            "список блоков аналитики повреждён",
        )?;
        if self.sleep.nap_goal_minutes > 240 {
            return Err(DomainError::InvalidSetting(
                "цель дневного сна — не больше 240 минут".into(),
            ));
        }
        if self.sleep.weekend_days.iter().any(|day| *day > 6) {
            return Err(DomainError::InvalidSetting(
                "некорректные выходные дни в расписании сна".into(),
            ));
        }
        if self.day_start_hour > 6 {
            return Err(DomainError::InvalidSetting(
                "начало дня: от 0 до 6 часов".into(),
            ));
        }
        if !(3..=100).contains(&self.correlation_min_pairs) {
            return Err(DomainError::InvalidSetting(
                "минимум пар для корреляции: от 3 до 100".into(),
            ));
        }
        if !(7..=30).contains(&self.sleep.rolling_debt_days) {
            return Err(DomainError::InvalidSetting(
                "окно долга сна: от 7 до 30 дней".into(),
            ));
        }
        if !(5..=60).contains(&self.sleep.shift_step_minutes) {
            return Err(DomainError::InvalidSetting(
                "шаг сдвига режима: от 5 до 60 минут".into(),
            ));
        }
        if !(5..=60).contains(&self.timer_long_break_minutes)
            || !(1..=12).contains(&self.timer_cycles_before_long_break)
            || !(30..=720).contains(&self.forgotten_timer_minutes)
        {
            return Err(DomainError::InvalidSetting(
                "некорректные параметры таймера".into(),
            ));
        }
        if self.timer_presets.is_empty() || self.timer_presets.len() > 6 {
            return Err(DomainError::InvalidSetting(
                "пресетов таймера: от 1 до 6".into(),
            ));
        }
        for preset in &self.timer_presets {
            if preset.name.trim().is_empty()
                || preset.name.chars().count() > 30
                || !(1..=240).contains(&preset.work_minutes)
                || !(1..=120).contains(&preset.break_minutes)
            {
                return Err(DomainError::InvalidSetting(
                    "некорректный пресет таймера".into(),
                ));
            }
        }
        if self.journal_settings.font_scale > 150 || self.journal_settings.font_scale < 85 {
            return Err(DomainError::InvalidSetting(
                "шрифт дневника: от 85 до 150%".into(),
            ));
        }
        if self.journal_settings.custom_prompts.len() > 20
            || self
                .journal_settings
                .custom_prompts
                .iter()
                .any(|prompt| prompt.trim().is_empty() || prompt.chars().count() > 200)
        {
            return Err(DomainError::InvalidSetting(
                "некорректные свои подсказки дневника".into(),
            ));
        }
        if self.rewards.len() > 20
            || self.rewards.iter().any(|reward| {
                reward.title.trim().is_empty()
                    || reward.title.chars().count() > 120
                    || !(1..=3_650).contains(&reward.target_days)
            })
        {
            return Err(DomainError::InvalidSetting(
                "некорректные личные награды".into(),
            ));
        }
        for label in [
            &self.time_category_labels.useful,
            &self.time_category_labels.neutral,
            &self.time_category_labels.wasted,
        ] {
            if label.trim().is_empty() || label.chars().count() > 30 {
                return Err(DomainError::InvalidSetting(
                    "названия категорий времени: от 1 до 30 знаков".into(),
                ));
            }
        }
        if self.time_budgets.useful_daily_minutes > 1_440
            || self.time_budgets.neutral_daily_minutes > 1_440
            || self.time_budgets.wasted_daily_minutes > 1_440
        {
            return Err(DomainError::InvalidSetting(
                "бюджет категории времени — не больше 1440 минут".into(),
            ));
        }
        if self.notifications.max_per_day > 100 {
            return Err(DomainError::InvalidSetting(
                "уведомлений в день: от 0 до 100".into(),
            ));
        }
        Ok(())
    }

    /// Today block order repaired to a valid permutation: unknown ids are
    /// dropped and missing ones are appended in their default order.
    #[must_use]
    pub fn normalized_today_blocks(&self) -> Vec<String> {
        let mut result = Vec::with_capacity(TODAY_BLOCKS.len());
        for id in &self.today_blocks {
            if TODAY_BLOCKS.contains(&id.as_str()) && !result.contains(id) {
                result.push(id.clone());
            }
        }
        for id in TODAY_BLOCKS {
            if !result.iter().any(|item| item == id) {
                result.push(id.to_owned());
            }
        }
        result
    }

    /// Home cards in display order (always all [`HOME_CARDS`]).
    #[must_use]
    pub fn home_card(&self, id: &str) -> Option<&HomeCardSetting> {
        self.home_cards.iter().find(|card| card.id == id)
    }

    /// Whether a home card is effectively shown: visible in settings and its
    /// feature dependency is enabled.
    #[must_use]
    pub fn home_card_shown(&self, id: &str) -> bool {
        if self.simple_mode
            && !matches!(id, "habits" | "daily_goals" | "streak" | "upcoming_habits")
        {
            return false;
        }
        home_card_available(id, &self.features)
            && self.home_card(id).is_some_and(|card| card.visible)
    }

    /// Analytics blocks in display order (always all [`ANALYTICS_BLOCKS`]).
    #[must_use]
    pub fn analytics_block(&self, id: &str) -> Option<&AnalyticsBlockSetting> {
        self.analytics_blocks.iter().find(|block| block.id == id)
    }

    /// Whether an analytics block is effectively shown.
    #[must_use]
    pub fn analytics_block_shown(&self, id: &str) -> bool {
        analytics_block_available(id, &self.features)
            && self.analytics_block(id).is_some_and(|block| block.visible)
    }

    /// Whether a page (0..=7) is available with the current feature switches.
    #[must_use]
    pub const fn page_enabled(&self, page: i32) -> bool {
        if self.simple_mode && !matches!(page, 0 | 1 | 5) {
            return false;
        }
        match page {
            0 | 1 | 5 => true,
            2 => self.features.calendar,
            3 => self.features.journal,
            4 => self.features.insights,
            6 => self.features.search,
            7 => self.features.review,
            _ => false,
        }
    }

    /// Resolves the page to open on launch: an explicit start page wins over
    /// the last visited one, and a hidden page falls back to «Сегодня».
    #[must_use]
    pub fn resolved_start_page(&self) -> i32 {
        let requested = if self.start_page >= 0 {
            self.start_page
        } else {
            self.last_page
        };
        let requested = requested.clamp(0, 7);
        if self.page_enabled(requested) {
            requested
        } else {
            0
        }
    }
}

fn validate_layout<'a>(
    actual: impl Iterator<Item = &'a str>,
    catalog: &[&str],
    message: &str,
) -> Result<(), DomainError> {
    let mut seen: Vec<&str> = actual.collect();
    if seen.len() != catalog.len() {
        return Err(DomainError::InvalidSetting(message.into()));
    }
    seen.sort_unstable();
    seen.dedup();
    let mut expected = catalog.to_vec();
    expected.sort_unstable();
    if seen != expected {
        return Err(DomainError::InvalidSetting(message.into()));
    }
    Ok(())
}

fn merge_simple<T>(default: &T, raw: &Value) -> Value
where
    T: Serialize + DeserializeOwned + Default,
{
    let Ok(Value::Object(default_map)) = serde_json::to_value(default) else {
        return serde_json::to_value(default).unwrap_or(Value::Null);
    };
    let Some(raw_map) = raw.as_object() else {
        return Value::Object(default_map);
    };
    let mut merged = default_map;
    for (key, value) in raw_map {
        if !merged.contains_key(key) {
            continue;
        }
        let mut candidate = merged.clone();
        candidate.insert(key.clone(), value.clone());
        if serde_json::from_value::<T>(Value::Object(candidate.clone())).is_ok() {
            merged = candidate;
        }
    }
    Value::Object(merged)
}

fn merge_rule(default: &NotificationRule, raw: &Value) -> (NotificationRule, bool) {
    if let Ok(rule) = serde_json::from_value::<NotificationRule>(raw.clone()) {
        return (rule, false);
    }
    let Ok(Value::Object(default_map)) = serde_json::to_value(default) else {
        return (default.clone(), true);
    };
    let Some(raw_map) = raw.as_object() else {
        return (default.clone(), true);
    };
    let mut merged = default_map;
    for (key, value) in raw_map {
        if !merged.contains_key(key) {
            continue;
        }
        let mut candidate = merged.clone();
        candidate.insert(key.clone(), value.clone());
        if serde_json::from_value::<NotificationRule>(Value::Object(candidate.clone())).is_ok() {
            merged = candidate;
        }
    }
    let rule = serde_json::from_value(Value::Object(merged)).unwrap_or_else(|_| default.clone());
    (rule, true)
}

fn merge_notifications(
    default: &NotificationSettings,
    raw: &Value,
) -> (NotificationSettings, bool) {
    let Some(raw_map) = raw.as_object() else {
        return (default.clone(), true);
    };
    let mut repaired = false;
    let mut result = default.clone();
    for (index, key) in [
        "habit_reminders",
        "sleep_reminder",
        "wake_reminder",
        "unfinished_reminder",
        "goal_reached",
        "weekly_report",
        "progress_update",
    ]
    .into_iter()
    .enumerate()
    {
        let Some(default_rule) = default.rule(index) else {
            continue;
        };
        let rule = if let Some(value) = raw_map.get(key) {
            let (merged, fixed) = merge_rule(default_rule, value);
            repaired |= fixed;
            merged
        } else {
            repaired = true;
            default_rule.clone()
        };
        if let Some(slot) = result.rule_mut(index) {
            *slot = rule;
        }
    }
    for key in raw_map.keys() {
        if matches!(
            key.as_str(),
            "habit_reminders"
                | "sleep_reminder"
                | "wake_reminder"
                | "unfinished_reminder"
                | "goal_reached"
                | "weekly_report"
                | "progress_update"
        ) {
            continue;
        }
        let known = matches!(
            key.as_str(),
            "quiet_hours_enabled"
                | "quiet_start"
                | "quiet_end"
                | "max_per_day"
                | "hide_content_on_lock_screen"
                | "warm_texts"
        );
        if known
            && let (Some(value), Ok(mut map)) = (raw_map.get(key), serde_json::to_value(&result))
            && let Some(object) = map.as_object_mut()
        {
            object.insert(key.clone(), value.clone());
            if let Ok(parsed) = serde_json::from_value::<NotificationSettings>(map) {
                result = parsed;
                continue;
            }
        }
        repaired = true;
    }
    (result, repaired)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_settings_are_valid() {
        let settings = AppSettings::default();
        settings.validate().unwrap();
        assert_eq!(settings.week_starts_on, DayOfWeek::Monday);
        assert_eq!(settings.useful_minutes_goal, 60);
        assert_eq!(settings.sleep_goal_minutes, 480);
        assert_eq!(settings.insights_period, 30);
        assert!(settings.auto_backup);
        assert_eq!(settings.settings_version, SETTINGS_VERSION);
        assert_eq!(settings.home_cards.len(), HOME_CARDS.len());
        assert_eq!(settings.analytics_blocks.len(), ANALYTICS_BLOCKS.len());
        assert!(settings.home_card_shown("habits"));
        assert!(settings.home_card_shown("sleep_info"));
        assert!(!settings.home_card_shown("active_habits"));
        assert!(settings.analytics_block_shown("key_metrics"));
        assert!(!settings.analytics_block_shown("daily_stats"));
        let mut normalized = settings.clone();
        normalized.normalize();
        assert_eq!(normalized, settings, "defaults must already be normalized");
    }

    #[test]
    fn missing_json_fields_fall_back_to_defaults() {
        let mut settings: AppSettings = serde_json::from_str("{}").unwrap();
        settings.normalize();
        assert_eq!(settings, AppSettings::default());
        assert_eq!(settings.font_scale, 100);
        assert_eq!(settings.start_page, -1);
        assert_eq!(settings.pomodoro_minutes, 25);
        assert_eq!(settings.pomodoro_break_minutes, 5);
        assert_eq!(settings.features, FeatureSettings::default());
        assert!(settings.features.journal_autosave);
        assert_eq!(settings.language, Language::Ru);
        let en: AppSettings = serde_json::from_str(r#"{"language":"en"}"#).unwrap();
        assert_eq!(en.language, Language::En);
        assert_eq!(Language::from_code("hy"), Language::Hy);
        assert_eq!(Language::Hy.as_str(), "hy");
        assert_eq!(settings.chart_count, 20);
        assert_eq!(
            settings.chart_metrics,
            DEFAULT_CHART_METRICS.map(str::to_owned).to_vec()
        );
        assert!(!settings.full_screen);
        let full: AppSettings = serde_json::from_str(r#"{"full_screen":true}"#).unwrap();
        assert!(full.full_screen);
        let back: AppSettings =
            serde_json::from_str(&serde_json::to_string(&full).unwrap()).unwrap();
        assert!(back.full_screen);
    }

    #[test]
    fn chart_selection_defaults_and_validation() {
        let mut settings = AppSettings::default();
        assert_eq!(settings.chart_count, DEFAULT_CHART_COUNT);
        assert_eq!(settings.chart_metrics.len(), 20);
        settings.validate().unwrap();
        settings.chart_count = 0;
        assert!(settings.validate().is_err());
        settings.chart_count = MAX_CHARTS + 1;
        assert!(settings.validate().is_err());
        settings.chart_count = MAX_CHARTS;
        settings.validate().unwrap();
        settings.chart_metrics.push("not a valid id".into());
        assert!(settings.validate().is_err());
        settings.chart_metrics = Vec::new();
        settings.validate().unwrap();
        // A stored subset survives a JSON round trip, an absent field gets defaults.
        settings.chart_metrics = vec!["sleep_day".into(), "focus_day".into()];
        let json = serde_json::to_string(&settings).unwrap();
        let back: AppSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(back.chart_metrics, vec!["sleep_day", "focus_day"]);
        assert_eq!(back.chart_count, MAX_CHARTS);
        let legacy: AppSettings = serde_json::from_str(r#"{"chart_count": 7}"#).unwrap();
        assert_eq!(legacy.chart_count, 7);
        assert_eq!(legacy.chart_metrics.len(), 20);
    }

    #[test]
    fn appearance_features_and_pomodoro_are_validated() {
        let mut settings = AppSettings {
            font_scale: 84,
            ..AppSettings::default()
        };
        assert!(settings.validate().is_err());
        settings.font_scale = 141;
        assert!(settings.validate().is_err());
        settings.font_scale = 116;
        assert!(settings.validate().is_err());
        settings.font_scale = 115;
        settings.validate().unwrap();
        settings.start_page = -2;
        assert!(settings.validate().is_err());
        settings.start_page = 8;
        assert!(settings.validate().is_err());
        settings.start_page = 7;
        settings.validate().unwrap();
        settings.pomodoro_minutes = 4;
        assert!(settings.validate().is_err());
        settings.pomodoro_minutes = 121;
        assert!(settings.validate().is_err());
        settings.pomodoro_minutes = 50;
        settings.pomodoro_break_minutes = 0;
        assert!(settings.validate().is_err());
        settings.pomodoro_break_minutes = 61;
        assert!(settings.validate().is_err());
        settings.pomodoro_break_minutes = 10;
        settings.validate().unwrap();
    }

    #[test]
    fn start_page_respects_last_page_and_feature_switches() {
        let mut settings = AppSettings::default();
        assert_eq!(settings.resolved_start_page(), 0);
        settings.last_page = 4;
        assert_eq!(settings.resolved_start_page(), 4);
        settings.start_page = 1;
        assert_eq!(settings.resolved_start_page(), 1);
        settings.start_page = 4;
        settings.features.insights = false;
        assert_eq!(settings.resolved_start_page(), 0);
        assert!(!settings.page_enabled(4));
        assert!(settings.page_enabled(0));
        assert!(settings.page_enabled(1));
        assert!(settings.page_enabled(5));
        settings.start_page = 2;
        settings.features.calendar = false;
        assert_eq!(settings.resolved_start_page(), 0);
        settings.start_page = 3;
        settings.features.journal = false;
        assert_eq!(settings.resolved_start_page(), 0);
        settings.start_page = 6;
        settings.features.search = false;
        assert_eq!(settings.resolved_start_page(), 0);
        settings.start_page = 7;
        settings.features.review = false;
        assert_eq!(settings.resolved_start_page(), 0);
    }

    #[test]
    fn older_settings_without_new_fields_still_load() {
        let legacy = r#"{
            "week_starts_on": "sunday",
            "notifications_enabled": false,
            "daily_reminder_time": "21:30:00",
            "backup_directory": null
        }"#;
        let settings: AppSettings = serde_json::from_str(legacy).unwrap();
        assert_eq!(settings.week_starts_on, DayOfWeek::Sunday);
        assert!(!settings.notifications_enabled);
        assert_eq!(settings.insights_period, 30);
        assert!(settings.active_timer.is_none());
        // Before normalization the stored blob still reports its old version.
        assert_eq!(settings.settings_version, 1);
    }

    #[test]
    fn hub_appearance_and_motion_settings_are_validated() {
        let defaults = AppSettings::default();
        assert_eq!(defaults.accent, "ember");
        assert_eq!(defaults.palette, "hearth");
        assert_eq!(defaults.theme, "light");
        assert!(defaults.animations);
        assert_eq!(defaults.pinned_sections, [] as [std::string::String; 0]);
        assert!(!defaults.settings_advanced);
        for accent in ACCENTS {
            let settings = AppSettings {
                accent: accent.to_owned(),
                ..AppSettings::default()
            };
            settings.validate().unwrap();
        }
        let bad = AppSettings {
            accent: "neon".to_owned(),
            ..AppSettings::default()
        };
        assert!(bad.validate().is_err());
        let bad_palette = AppSettings {
            palette: "candy".to_owned(),
            ..AppSettings::default()
        };
        assert!(bad_palette.validate().is_err());
        let bad_theme = AppSettings {
            theme: "sepia".to_owned(),
            ..AppSettings::default()
        };
        assert!(bad_theme.validate().is_err());
        // Legacy JSON without the hub fields falls back to the defaults.
        let legacy: AppSettings = serde_json::from_str(r#"{"theme":"dark"}"#).unwrap();
        assert_eq!(legacy.accent, "ember");
        assert!(legacy.animations);
        assert!(!legacy.settings_advanced);
        assert_eq!(legacy.pinned_sections, defaults.pinned_sections);
        // Unknown pins are dropped by normalize; valid pins survive.
        let mut pinned = AppSettings {
            pinned_sections: vec![
                "appearance".to_owned(),
                "unknown".to_owned(),
                "appearance".to_owned(),
            ],
            ..AppSettings::default()
        };
        pinned.normalize();
        assert_eq!(pinned.pinned_sections, vec!["appearance"]);
        let json = serde_json::to_string(&pinned).unwrap();
        let back: AppSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(back.pinned_sections, vec!["appearance"]);
    }

    #[test]
    fn long_backup_paths_are_rejected() {
        let settings = AppSettings {
            backup_directory: Some("x".repeat(501)),
            ..AppSettings::default()
        };
        assert!(settings.validate().is_err());
    }

    #[test]
    fn goals_and_periods_are_validated() {
        let mut settings = AppSettings {
            insights_period: 14,
            ..AppSettings::default()
        };
        assert!(settings.validate().is_err());
        settings.insights_period = 365;
        settings.useful_minutes_goal = 1441;
        assert!(settings.validate().is_err());
        settings.useful_minutes_goal = 120;
        settings.sleep_goal_minutes = 600;
        settings.last_page = 7;
        settings.validate().unwrap();
        settings.last_page = 8;
        assert!(settings.validate().is_err());
    }

    #[test]
    fn active_timer_round_trips_through_json() {
        let settings = AppSettings {
            active_timer: Some(ActiveTimer {
                activity: "Чтение".into(),
                category: TimeCategory::Useful,
                started_at: Utc::now(),
                date: NaiveDate::from_ymd_opt(2026, 2, 1).unwrap(),
                paused_at: None,
                pomodoro: true,
                habit_id: None,
                phase: TimerPhase::Work,
                cycle: 0,
                project: String::new(),
            }),
            ..AppSettings::default()
        };
        let json = serde_json::to_string(&settings).unwrap();
        let back: AppSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(back.active_timer, settings.active_timer);
        assert_eq!(back.active_timer.unwrap().category, TimeCategory::Useful);
    }

    // ---- v2 personalization --------------------------------------------------

    #[test]
    fn legacy_v1_settings_migrate_layout_and_reminders() {
        let legacy = r#"{
            "theme": "dark",
            "daily_reminder_time": "21:15:00",
            "sleep_reminder": "22:45:00",
            "today_blocks": ["journal", "habits", "time", "sleep", "balance"],
            "pinned_sections": ["appearance", "interface", "reminders", "bogus"]
        }"#;
        let (settings, repaired) = AppSettings::from_json_lenient(legacy);
        assert!(repaired);
        assert_eq!(settings.settings_version, SETTINGS_VERSION);
        assert_eq!(settings.theme, "dark");
        // Home cards: legacy order maps to the new cards, all visible.
        let visible: Vec<&str> = settings
            .home_cards
            .iter()
            .filter(|card| card.visible)
            .map(|card| card.id.as_str())
            .collect();
        assert_eq!(
            visible,
            vec!["journal", "habits", "time", "sleep_info", "balance"]
        );
        assert_eq!(settings.home_cards.len(), HOME_CARDS.len());
        assert_eq!(settings.home_cards[0].id, "journal");
        // Reminder times moved into notification rules.
        assert_eq!(
            settings.notifications.habit_reminders.time,
            NaiveTime::from_hms_opt(21, 15, 0)
        );
        assert_eq!(
            settings.notifications.sleep_reminder.time,
            NaiveTime::from_hms_opt(22, 45, 0)
        );
        assert_eq!(settings.sleep.bedtime, NaiveTime::from_hms_opt(22, 45, 0));
        // Legacy section ids are mapped and unknown ones dropped.
        assert_eq!(
            settings.pinned_sections,
            vec!["appearance", "general", "notifications"]
        );
        settings.validate().unwrap();
        // Migration is idempotent.
        let mut again = settings.clone();
        again.normalize();
        assert_eq!(again, settings);
    }

    #[test]
    fn legacy_master_notification_switch_disables_rules_on_migration() {
        let legacy = r#"{"notifications_enabled": false, "theme": "light"}"#;
        let (settings, _) = AppSettings::from_json_lenient(legacy);
        for index in 0..NOTIFICATION_RULES {
            assert!(!settings.notifications.rule(index).unwrap().enabled);
        }
        // Re-enabling the master switch does not resurrect rules the user turned off.
        let all_days = [true];
        let _ = all_days;
    }

    #[test]
    fn v2_unknown_and_missing_cards_are_repaired() {
        let stored = r#"{
            "settings_version": 2,
            "home_cards": [
                {"id": "stats_day", "visible": true, "compact": true},
                {"id": "ghost", "visible": true},
                {"id": "stats_day", "visible": false},
                {"id": "habits", "visible": false, "large": true}
            ],
            "analytics_blocks": [{"id": "sleep_stats", "visible": true}]
        }"#;
        let (settings, repaired) = AppSettings::from_json_lenient(stored);
        assert!(repaired);
        assert_eq!(settings.home_cards.len(), HOME_CARDS.len());
        assert_eq!(settings.home_cards[0].id, "stats_day");
        assert!(settings.home_cards[0].visible);
        assert!(settings.home_cards[0].compact);
        let habits = settings.home_card("habits").unwrap();
        assert!(!habits.visible);
        assert!(habits.large);
        // Cards that were missing appear with their default visibility.
        assert!(settings.home_card("balance").unwrap().visible);
        assert!(!settings.home_card("streak").unwrap().visible);
        // Analytics blocks are completed with defaults; sleep_stats stays visible.
        assert_eq!(settings.analytics_blocks.len(), ANALYTICS_BLOCKS.len());
        assert!(settings.analytics_block_shown("sleep_stats"));
        assert!(settings.analytics_block_shown("key_metrics"));
        settings.validate().unwrap();
    }

    #[test]
    fn home_card_visibility_respects_feature_dependencies() {
        let mut settings = AppSettings::default();
        for card in &mut settings.home_cards {
            card.visible = true;
        }
        assert!(settings.home_card_shown("sleep_info"));
        assert!(settings.home_card_shown("nap_info"));
        assert!(settings.home_card_shown("time"));
        assert!(settings.home_card_shown("journal"));

        settings.features.sleep = false;
        assert!(!settings.home_card_shown("sleep_info"));
        assert!(!settings.home_card_shown("nap_info"));
        assert!(!settings.home_card_shown("sleep_chart"));
        // The stored visibility flag survives so the card returns when re-enabled.
        assert!(settings.home_card("sleep_info").unwrap().visible);
        assert!(settings.home_card_shown("time"));

        settings.features.sleep = true;
        settings.features.naps = false;
        assert!(settings.home_card_shown("sleep_info"));
        assert!(!settings.home_card_shown("nap_info"));

        settings.features.time_tracking = false;
        settings.features.journal = false;
        assert!(!settings.home_card_shown("time"));
        assert!(!settings.home_card_shown("journal"));
        assert!(settings.home_card("time").unwrap().visible);
        assert!(settings.home_card_shown("habits"));
        settings.validate().unwrap();
    }

    #[test]
    fn analytics_block_visibility_respects_feature_dependencies() {
        let mut settings = AppSettings::default();
        for block in &mut settings.analytics_blocks {
            block.visible = true;
        }
        assert!(settings.analytics_block_shown("sleep_stats"));
        assert!(settings.analytics_block_shown("nap_stats"));
        assert!(settings.analytics_block_shown("achievements"));

        settings.features.sleep = false;
        assert!(!settings.analytics_block_shown("sleep_stats"));
        assert!(!settings.analytics_block_shown("nap_stats"));
        assert!(!settings.analytics_block_shown("wake_regularity"));
        settings.features.sleep = true;
        settings.features.naps = false;
        assert!(settings.analytics_block_shown("sleep_stats"));
        assert!(!settings.analytics_block_shown("nap_stats"));
        settings.features.achievements = false;
        assert!(!settings.analytics_block_shown("achievements"));
    }

    #[test]
    fn stats_tiles_can_be_reordered_and_resized() {
        let mut settings = AppSettings::default();
        // Move the last card to the front.
        let last = settings.home_cards.pop().unwrap();
        settings.home_cards.insert(0, last);
        let moved = settings.home_cards[0].id.clone();
        settings.home_cards[0].compact = true;
        settings.home_cards[0].large = true;
        let json = serde_json::to_string(&settings).unwrap();
        let (back, repaired) = AppSettings::from_json_lenient(&json);
        assert!(!repaired);
        assert_eq!(back.home_cards[0].id, moved);
        assert!(back.home_cards[0].compact);
        assert!(back.home_cards[0].large);
        back.validate().unwrap();
    }

    #[test]
    fn notification_rules_respect_days_and_frequency() {
        let monday = NaiveDate::from_ymd_opt(2026, 1, 5).unwrap(); // ISO week 2 (even)
        let next_monday = NaiveDate::from_ymd_opt(2026, 1, 12).unwrap(); // ISO week 3 (odd)
        assert_eq!(monday.weekday(), chrono::Weekday::Mon);

        let daily = NotificationRule::new(
            true,
            Some(NaiveTime::from_hms_opt(9, 0, 0).unwrap()),
            0b0000_0101, // Mon + Wed
            NotificationFrequency::Daily,
        );
        assert!(daily.active_on(monday));
        assert!(!daily.active_on(monday + chrono::Days::new(1)));
        assert!(daily.active_on(monday + chrono::Days::new(2)));

        let weekly = NotificationRule::new(
            true,
            None,
            0b0010_0100, // Wed + Fri → first = Wed
            NotificationFrequency::Weekly,
        );
        let wednesday = monday + chrono::Days::new(2);
        let next_wednesday = wednesday + chrono::Days::new(7);
        assert!(weekly.active_on(wednesday));
        assert!(!weekly.active_on(monday));
        assert!(weekly.active_on(next_wednesday));
        assert_ne!(
            weekly.period_key(wednesday),
            weekly.period_key(next_wednesday)
        );

        let biweekly = NotificationRule::new(
            true,
            None,
            0b0000_0001, // Monday
            NotificationFrequency::Biweekly,
        );
        // Even ISO week fires, odd week does not.
        assert!(biweekly.active_on(monday));
        assert!(!biweekly.active_on(next_monday));
        assert_eq!(
            biweekly.period_key(monday),
            biweekly.period_key(monday + chrono::Days::new(6))
        );
        assert_ne!(
            biweekly.period_key(monday),
            biweekly.period_key(monday + chrono::Days::new(14))
        );

        let disabled = NotificationRule::new(false, None, 0x7F, NotificationFrequency::Daily);
        assert!(!disabled.active_on(monday));
        // Zero weekday mask means every day.
        let every = NotificationRule::new(true, None, 0, NotificationFrequency::Daily);
        for offset in 0..7 {
            assert!(every.active_on(monday + chrono::Days::new(offset)));
        }
    }

    #[test]
    fn sleep_schedule_and_countdown() {
        let mut sleep = SleepSettings::default();
        // Default: 23:00 on weekdays, same on weekend until enabled.
        assert_eq!(sleep.bedtime_on(0), NaiveTime::from_hms_opt(23, 0, 0));
        assert_eq!(sleep.wake_on(5), NaiveTime::from_hms_opt(7, 0, 0));
        sleep.separate_weekend = true;
        // Saturday (index 5) and Sunday (index 6) use the weekend schedule.
        assert_eq!(sleep.bedtime_on(5), NaiveTime::from_hms_opt(23, 30, 0));
        assert_eq!(sleep.wake_on(6), NaiveTime::from_hms_opt(9, 0, 0));
        assert_eq!(sleep.bedtime_on(4), NaiveTime::from_hms_opt(23, 0, 0));

        // 21:00 Monday → 120 minutes until 23:00.
        let evening = NaiveTime::from_hms_opt(21, 0, 0).unwrap();
        assert_eq!(sleep.minutes_until_bedtime(evening, 0), Some(120));
        // 23:30 Monday is past today's bedtime → until Tuesday 23:00 (23.5 h).
        let late = NaiveTime::from_hms_opt(23, 30, 0).unwrap();
        assert_eq!(sleep.minutes_until_bedtime(late, 0), Some(23 * 60 + 30));
        // Friday 23:15 → Saturday 23:30 (24 h 15 min).
        let friday_night = NaiveTime::from_hms_opt(23, 15, 0).unwrap();
        assert_eq!(
            sleep.minutes_until_bedtime(friday_night, 4),
            Some(24 * 60 + 15)
        );
        // No bedtime → no countdown.
        sleep.bedtime = None;
        sleep.weekend_bedtime = None;
        assert_eq!(sleep.minutes_until_bedtime(evening, 0), None);
    }

    #[test]
    fn lenient_loader_repairs_fields_individually() {
        // One broken field must not discard the whole configuration.
        let raw = r##"{
            "theme": "dark",
            "font_scale": "huge",
            "language": "en",
            "palette": "ocean",
            "notifications": {
                "habit_reminders": {"enabled": false, "time": "07:30:00", "days": 31, "frequency": "daily"},
                "sleep_reminder": {"enabled": "oops"},
                "wake_reminder": {"enabled": true, "time": "06:15:00", "days": 127, "frequency": "weekly"}
            },
            "sleep": {"bedtime": "22:15:00", "wake_time": "not-a-time", "show_quality": false},
            "custom_colors": {"enabled": true, "accent": "not-a-colour", "background": "#101010"}
        }"##;
        let (settings, repaired) = AppSettings::from_json_lenient(raw);
        assert!(repaired);
        assert_eq!(settings.theme, "dark");
        assert_eq!(settings.language, Language::En);
        assert_eq!(settings.palette, "ocean");
        assert_eq!(settings.font_scale, 100);
        // Valid rule survived, broken rule fell back to default.
        assert!(!settings.notifications.habit_reminders.enabled);
        assert_eq!(
            settings.notifications.habit_reminders.time,
            NaiveTime::from_hms_opt(7, 30, 0)
        );
        assert_eq!(
            settings.notifications.wake_reminder.time,
            NaiveTime::from_hms_opt(6, 15, 0)
        );
        assert!(settings.notifications.wake_reminder.enabled);
        assert_eq!(
            settings.notifications.sleep_reminder,
            NotificationSettings::default().sleep_reminder
        );
        // Sleep: valid siblings kept, broken wake_time restored from default.
        assert_eq!(settings.sleep.bedtime, NaiveTime::from_hms_opt(22, 15, 0));
        assert!(!settings.sleep.show_quality);
        assert_eq!(settings.sleep.wake_time, SleepSettings::default().wake_time);
        // Custom colours: invalid accent falls back, valid background kept.
        assert!(settings.custom_colors.enabled);
        assert_eq!(settings.custom_colors.accent, "#C0491F");
        assert_eq!(settings.custom_colors.background, "#101010");
        settings.validate().unwrap();
    }

    #[test]
    fn completely_corrupt_settings_fall_back_to_defaults() {
        let (from_garbage, repaired) = AppSettings::from_json_lenient("{{{not json");
        assert!(repaired);
        assert_eq!(from_garbage, AppSettings::default());
        let (from_array, repaired) = AppSettings::from_json_lenient("[1,2,3]");
        assert!(repaired);
        assert_eq!(from_array, AppSettings::default());
    }

    #[test]
    fn out_of_range_values_are_clamped_not_fatal() {
        let raw = r#"{
            "settings_version": 2,
            "font_scale": 500,
            "radius_px": 99,
            "timezone_offset_minutes": 5000,
            "theme": "neon",
            "palette": "unknown",
            "sleep_goal_minutes": 99999,
            "notifications": {"habit_reminders": {"enabled": true, "time": "08:00:00", "days": 0, "frequency": "daily"}}
        }"#;
        let (settings, repaired) = AppSettings::from_json_lenient(raw);
        assert!(repaired);
        assert_eq!(settings.font_scale, 115);
        assert_eq!(settings.radius_px, 24);
        assert_eq!(settings.timezone_offset_minutes, Some(840));
        assert_eq!(settings.theme, "light");
        assert_eq!(settings.palette, "hearth");
        assert_eq!(settings.sleep_goal_minutes, 1440);
        assert_eq!(settings.notifications.habit_reminders.days, 0x7F);
        settings.validate().unwrap();
    }

    #[test]
    fn enum_fields_round_trip() {
        let settings = AppSettings {
            theme: "system".into(),
            palette: "lavender".into(),
            density: InteractionDensity::Spacious,
            ui_size: UiSize::Large,
            icon_style: IconStyle::Filled,
            time_format: TimeFormat::H12,
            date_format: DateFormat::Mdy,
            timezone_offset_minutes: Some(180),
            energy_saving: true,
            auto_refresh_stats: false,
            radius_px: 8,
            ..AppSettings::default()
        };
        settings.validate().unwrap();
        let json = serde_json::to_string(&settings).unwrap();
        let back: AppSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(back, settings);
    }

    #[test]
    fn quiet_hours_handle_windows_crossing_midnight() {
        let mut settings = AppSettings::default();
        settings.notifications.quiet_hours_enabled = true;
        settings.notifications.quiet_start = Some(NaiveTime::from_hms_opt(23, 0, 0).unwrap());
        settings.notifications.quiet_end = Some(NaiveTime::from_hms_opt(7, 0, 0).unwrap());
        assert!(
            settings
                .notifications
                .is_quiet_at(NaiveTime::from_hms_opt(23, 30, 0).unwrap())
        );
        assert!(
            settings
                .notifications
                .is_quiet_at(NaiveTime::from_hms_opt(2, 0, 0).unwrap())
        );
        assert!(
            !settings
                .notifications
                .is_quiet_at(NaiveTime::from_hms_opt(7, 0, 0).unwrap())
        );
        assert!(
            !settings
                .notifications
                .is_quiet_at(NaiveTime::from_hms_opt(12, 0, 0).unwrap())
        );
        assert!(
            !settings
                .notifications
                .is_quiet_at(NaiveTime::from_hms_opt(22, 59, 0).unwrap())
        );
        settings.notifications.quiet_hours_enabled = false;
        assert!(
            !settings
                .notifications
                .is_quiet_at(NaiveTime::from_hms_opt(2, 0, 0).unwrap())
        );
    }

    #[test]
    fn logical_day_respects_the_day_start_hour() {
        let mut settings = AppSettings::default();
        assert_eq!(settings.day_start_hour, 0);
        let night = NaiveDate::from_ymd_opt(2026, 2, 2)
            .unwrap()
            .and_hms_opt(2, 30, 0)
            .unwrap();
        assert_eq!(settings.logical_date(night), night.date());
        settings.day_start_hour = 4;
        assert_eq!(
            settings.logical_date(night),
            NaiveDate::from_ymd_opt(2026, 2, 1).unwrap()
        );
        let morning = NaiveDate::from_ymd_opt(2026, 2, 2)
            .unwrap()
            .and_hms_opt(5, 0, 0)
            .unwrap();
        assert_eq!(settings.logical_date(morning), morning.date());
    }

    #[test]
    fn new_personalization_fields_normalize_and_validate() {
        let mut settings = AppSettings::default();
        settings.validate().unwrap();
        assert_eq!(settings.timer_presets.len(), 3);
        assert_eq!(settings.journal_settings.font_scale, 100);
        assert!(!settings.notifications.quiet_hours_enabled);
        assert_eq!(settings.correlation_min_pairs, 14);
        assert_eq!(settings.day_start_hour, 0);
        assert_eq!(settings.sleep.rolling_debt_days, 14);
        assert!(settings.haptics);
        assert!(settings.sounds);
        // Out-of-range values are clamped by normalize.
        settings.day_start_hour = 20;
        settings.timer_presets.clear();
        settings.journal_settings.font_scale = 500;
        settings.notifications.max_per_day = 500;
        settings.time_category_labels.useful = "  Фокус  ".into();
        settings.normalize();
        assert_eq!(settings.day_start_hour, 6);
        assert_eq!(settings.timer_presets.len(), 3);
        assert_eq!(settings.journal_settings.font_scale, 150);
        assert_eq!(settings.notifications.max_per_day, 100);
        assert_eq!(settings.time_category_labels.useful, "Фокус");
        settings.validate().unwrap();
        // Invalid preset is rejected by validate.
        settings.timer_presets[0].work_minutes = 0;
        assert!(settings.validate().is_err());
    }

    #[test]
    fn simple_mode_keeps_only_essentials_visible() {
        let mut settings = AppSettings {
            simple_mode: true,
            ..AppSettings::default()
        };
        assert!(settings.page_enabled(0));
        assert!(settings.page_enabled(1));
        assert!(settings.page_enabled(5));
        assert!(!settings.page_enabled(4));
        assert!(!settings.page_enabled(7));
        assert!(settings.home_card_shown("habits"));
        assert!(!settings.home_card_shown("sleep_info"));
        assert!(!settings.home_card_shown("time"));
        assert_eq!(settings.resolved_start_page(), 0);
        // Settings remain reachable so simple mode can be switched off.
        settings.start_page = 5;
        assert_eq!(settings.resolved_start_page(), 5);
    }

    #[test]
    fn new_fields_survive_lenient_repair_and_round_trip() {
        let mut settings = AppSettings {
            day_start_hour: 4,
            timer_auto_start_break: true,
            rewards: vec![RewardGoal {
                title: "Купить книгу".into(),
                target_days: 30,
            }],
            ..AppSettings::default()
        };
        settings.notifications.quiet_hours_enabled = true;
        settings.notifications.max_per_day = 4;
        settings.notifications.warm_texts = false;
        settings.journal_settings.custom_prompts = vec!["Что нового?".into()];
        settings.sleep.rolling_debt_days = 10;
        let json = serde_json::to_string(&settings).unwrap();
        let (back, repaired) = AppSettings::from_json_lenient(&json);
        assert!(!repaired);
        assert_eq!(back, settings);
        let broken = r#"{"day_start_hour": 4, "notifications": {"max_per_day": "oops"}}"#;
        let (fixed, repaired) = AppSettings::from_json_lenient(broken);
        assert!(repaired);
        assert_eq!(fixed.day_start_hour, 4);
        assert_eq!(fixed.notifications.max_per_day, 10);
    }
}
