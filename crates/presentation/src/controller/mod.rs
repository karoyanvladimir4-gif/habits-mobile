//! Slint view-model.
//!
//! The controller is split by screen; each submodule owns its own refresh
//! logic and callback wiring. Shared state lives in [`UiState`] behind a
//! `RefCell` because Slint callbacks are `Fn` (not `FnMut`).

mod appearance;
mod calendar;
mod charts;
mod draft;
mod habits;
mod home;
mod insights;
mod journal;
mod onboarding;
mod prefs;
mod review;
mod search;
mod settings;
mod sleep;
mod today;

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::str::FromStr;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::time::Duration;

use chrono::{DateTime, Datelike as _, Days, FixedOffset, Local, NaiveDate};
use habits_application::{AppResult, BackupUseCase, CalendarMonth, InsightsOverview, ReportFormat};
use habits_domain::days::DayOfWeek;
use habits_domain::habit::{Habit, HabitChange};
use habits_domain::habit_entry::HabitEntry;
use habits_domain::ids::{HabitId, TimeEntryId};
use habits_domain::journal::JournalEntry;
use habits_domain::notification::Notification;
use habits_domain::range::DateRange;
use habits_domain::settings::{ActiveTimer, AppSettings, FeatureSettings};
use habits_domain::sleep::SleepRecord;
use habits_domain::time_entry::TimeEntry;
use habits_infrastructure::SqliteBackupService;
use slint::{Color, ComponentHandle as _, ModelRc, TimerMode, VecModel, Weak};

use crate::services::AppServices;
use crate::{Actions, AppState, AppWindow, DayPulse, FeatureToggle, Theme, format};

pub struct AppController {
    ui: Weak<AppWindow>,
    services: AppServices,
    state: RefCell<UiState>,
    analytics_generation: Arc<AtomicU64>,
    achievements_seen: SeenAchievements,
    tick_timer: RefCell<Option<slint::Timer>>,
    /// Last computed overview so chart settings re-render without recomputing.
    last_overview: Arc<std::sync::Mutex<Option<InsightsOverview>>>,
    /// Single background worker for analytics: newer requests replace pending
    /// ones, so rapid period switches never pile up threads or stale work.
    analytics_worker: RefCell<Option<insights::AnalyticsWorker>>,
    /// Last JSON sent to the Android alarm scheduler (avoids redundant JNI).
    native_reminders_snapshot: RefCell<String>,
}

/// What the "Отменить" button in the toast will restore.
enum UndoAction {
    Time(TimeEntry),
    Journal(JournalEntry),
    Sleep(SleepRecord),
    HabitArchived(Box<Habit>),
    /// Previous state of a habit entry after a toggle / +1 / minimum / skip.
    /// `previous = None` means the entry did not exist before the action.
    HabitEntry {
        habit_id: HabitId,
        date: NaiveDate,
        previous: Option<Box<HabitEntry>>,
    },
    /// Batch action ("Отметить всё"): every touched (habit, date) with its
    /// previous entry (`None` when the day had no entry before).
    HabitEntries(Vec<(HabitId, NaiveDate, Option<HabitEntry>)>),
}

struct UiState {
    calendar_year: i32,
    calendar_month: u32,
    calendar_mode: i32,
    selected_day: NaiveDate,
    /// Cached projection (month or week) so filter chips and day clicks never hit the DB.
    calendar_data: Option<CalendarMonth>,
    calendar_filter: Option<HabitId>,
    journal_date: NaiveDate,
    journal_tag_filter: String,
    journal_dirty: bool,
    insights_period: i64,
    insight_category_filter: String,
    review_week_start: NaiveDate,
    settings: AppSettings,
    settings_query: String,
    settings_category: String,
    pending_notifications: Vec<Notification>,
    habit_form_editing: Option<HabitId>,
    /// Other habits offered by the "next habit" picker in the habit form
    /// (index 0 of the picker means "none").
    form_next_candidates: Vec<(HabitId, String)>,
    form_next_index: usize,
    /// Last JSON written to the draft file, so the one-second tick only writes
    /// when the form actually changed.
    habit_draft_snapshot: Option<String>,
    habit_search: String,
    habit_category_filter: String,
    habits_search_generation: u64,
    journal_search: String,
    journal_search_generation: u64,
    global_search_generation: u64,
    edit_time_id: Option<TimeEntryId>,
    detail_habit: Option<HabitId>,
    /// Pending difficulty suggestion for the open habit card.
    detail_suggestion: Option<habits_application::habits::DifficultySuggestion>,
    /// Habits ticked for bulk editing on the Habits screen.
    habit_selection: BTreeSet<HabitId>,
    habit_selection_mode: bool,
    undo: Option<UndoAction>,
    ticks: u32,
    /// Device dark-mode flag reported by the UI (`Palette.dark-color-scheme`).
    system_dark: bool,
    /// Logical "today" at the last tick, used to roll the UI over at midnight
    /// (or at the configured day-start hour) without reopening the app.
    current_day: NaiveDate,
}

impl AppController {
    #[must_use]
    pub fn new(ui: Weak<AppWindow>, services: AppServices) -> Rc<Self> {
        let today = services.clock.today();
        let settings = services.settings.load().unwrap_or_default();
        let insights_period = if matches!(settings.insights_period, 7 | 30 | 90 | 365) {
            settings.insights_period
        } else {
            30
        };
        let review_week_start = week_start_date(today, settings.week_starts_on);
        Rc::new(Self {
            ui,
            services,
            state: RefCell::new(UiState {
                calendar_year: today.year(),
                calendar_month: today.month(),
                calendar_mode: 0,
                selected_day: today,
                calendar_data: None,
                calendar_filter: None,
                journal_date: today,
                journal_tag_filter: String::new(),
                journal_dirty: false,
                insights_period,
                insight_category_filter: "Все".to_owned(),
                review_week_start,
                settings,
                settings_query: String::new(),
                settings_category: "all".to_owned(),
                pending_notifications: Vec::new(),
                habit_form_editing: None,
                form_next_candidates: Vec::new(),
                form_next_index: 0,
                habit_draft_snapshot: None,
                habit_search: String::new(),
                habit_category_filter: "Все".to_owned(),
                habits_search_generation: 0,
                journal_search: String::new(),
                journal_search_generation: 0,
                global_search_generation: 0,
                edit_time_id: None,
                detail_habit: None,
                detail_suggestion: None,
                habit_selection: BTreeSet::new(),
                habit_selection_mode: false,
                undo: None,
                ticks: 0,
                system_dark: false,
                current_day: today,
            }),
            analytics_generation: Arc::new(AtomicU64::new(0)),
            achievements_seen: Arc::new(std::sync::Mutex::new(None)),
            tick_timer: RefCell::new(None),
            last_overview: Arc::new(std::sync::Mutex::new(None)),
            analytics_worker: RefCell::new(None),
            native_reminders_snapshot: RefCell::new(String::new()),
        })
    }

    /// Wires every Slint action exactly once.
    pub fn bind_callbacks(self: &Rc<Self>) {
        let Some(ui) = self.ui() else {
            return;
        };
        let actions = ui.global::<Actions>();
        {
            let this = Rc::clone(self);
            actions.on_navigate(move |page| this.navigate(page));
        }
        {
            let this = Rc::clone(self);
            actions.on_toast_action(move || this.undo_last_action());
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_fullscreen(move || this.toggle_fullscreen());
        }
        self.bind_today(&actions);
        self.bind_home(&actions);
        self.bind_sleep(&actions);
        self.bind_prefs(&actions);
        self.bind_habits(&actions);
        self.bind_calendar(&actions);
        self.bind_journal(&actions);
        self.bind_insights(&actions);
        self.bind_settings(&actions);
        self.bind_search(&actions);
        self.bind_review(&actions);
        self.bind_onboarding(&actions);
    }

    /// Loads the start screen, applies the saved theme, shows onboarding on
    /// first launch and starts the one-second UI clock.
    pub fn initialize(self: &Rc<Self>) {
        let settings = match self.services.settings.load() {
            Ok(settings) => settings,
            Err(error) => {
                if let Some(ui) = self.ui() {
                    fail(&ui, error.user_message());
                }
                AppSettings::default()
            }
        };
        let today = self.services.clock.today();
        {
            let mut state = self.state.borrow_mut();
            state.settings = settings.clone();
            if matches!(settings.insights_period, 7 | 30 | 90 | 365) {
                state.insights_period = settings.insights_period;
            }
            state.review_week_start = week_start_date(today, settings.week_starts_on);
        }
        if let Some(ui) = self.ui() {
            // The device colour scheme arrives through `Palette.dark-color-scheme`;
            // the state holder keeps it so later appearance changes can resolve
            // the "system" theme without the UI.
            self.state.borrow_mut().system_dark = ui.get_system_dark();
            apply_appearance(&ui, &settings, self.state.borrow().system_dark);
            apply_features(&ui, &settings);
            crate::i18n::set_language(settings.language.as_str());
            crate::i18n::apply_language(&ui, settings.language.as_str());
        }
        self.auto_backup_if_needed(&settings);
        self.schedule_auto_weekly_report(&settings);
        let start_page = settings.resolved_start_page();
        self.show_page(start_page);
        if !settings.onboarding_done {
            self.show_onboarding();
        }
        // Native platform integration: ask for notification permission once,
        // restore the foreground timer notification and publish the schedule.
        if settings.notifications_enabled
            && crate::android_native::is_android()
            && !crate::android_native::has_notification_permission()
        {
            crate::android_native::request_notification_permission();
        }
        self.sync_native_reminders_if_changed();
        self.sync_native_timer(settings.active_timer.as_ref());

        // Development aid for screenshots and manual QA; never in release builds.
        #[cfg(debug_assertions)]
        if let Ok(page) = std::env::var("HABITS_START_PAGE")
            && let Ok(page) = page.parse::<i32>()
        {
            self.show_page(page);
        }
        #[cfg(debug_assertions)]
        if let Ok(category) = std::env::var("HABITS_SETTINGS_CATEGORY")
            && !category.trim().is_empty()
        {
            self.open_settings_category(category.trim());
        }
        #[cfg(debug_assertions)]
        if let Ok(overlay) = std::env::var("HABITS_DEV_OVERLAY") {
            match overlay.as_str() {
                "sleep-history" => self.open_sleep_history(),
                "home-preview" => self.toggle_home_preview(),
                "habit-form" => self.open_habit_form(),
                _ => {}
            }
        }

        let weak = Rc::downgrade(self);
        let timer = slint::Timer::default();
        timer.start(TimerMode::Repeated, Duration::from_secs(1), move || {
            if let Some(this) = weak.upgrade() {
                this.on_tick();
            }
        });
        *self.tick_timer.borrow_mut() = Some(timer);
    }

    /// Schedules the daily automatic snapshot on a low-priority worker thread
    /// so first paint and navigation never wait for backup I/O.
    fn auto_backup_if_needed(&self, settings: &AppSettings) {
        if !settings.auto_backup {
            return;
        }
        let directory = settings
            .backup_directory
            .as_ref()
            .filter(|value| !value.trim().is_empty())
            .map_or_else(|| self.services.data_dir.join("backups"), PathBuf::from);
        let db = self.services.db.clone();
        let keep = usize::try_from(settings.auto_backup_keep)
            .unwrap_or(7)
            .max(1);
        let spawned = std::thread::Builder::new()
            .name("auto-backup".to_owned())
            .spawn(move || {
                let use_case =
                    BackupUseCase::new(Arc::new(SqliteBackupService::new(db, directory)));
                let today = Local::now().date_naive();
                let Ok(items) = use_case.list() else {
                    return;
                };
                let exists = items
                    .iter()
                    .any(|item| item.created_at.with_timezone(&Local).date_naive() == today);
                if !exists {
                    match use_case.create(Some("auto")) {
                        Ok(info) => {
                            tracing::info!(backup = %info.id, "daily automatic backup created");
                        }
                        Err(error) => tracing::warn!(%error, "automatic backup failed"),
                    }
                }
                // Rotation: keep only the newest `auto_backup_keep` automatic snapshots.
                if let Ok(items) = use_case.list() {
                    let auto: Vec<_> = items
                        .iter()
                        .filter(|item| item.id.ends_with("-auto"))
                        .collect();
                    for old in auto.into_iter().skip(keep) {
                        let _ = use_case.delete(&old.id);
                    }
                }
            });
        if let Err(error) = spawned {
            tracing::warn!(%error, "cannot start automatic backup worker");
        }
    }

    /// Writes the previous week's Markdown review into `<exports>/reports`
    /// once per week on a worker thread (skipped when the file already exists,
    /// the feature is off or there is nothing to report yet).
    fn schedule_auto_weekly_report(&self, settings: &AppSettings) {
        if !settings.auto_weekly_report || !settings.features.review {
            return;
        }
        let week_starts_on = settings.week_starts_on;
        let week_start = week_start_date(self.today(), week_starts_on);
        let previous_start = week_start - Days::new(7);
        let previous_end = week_start - Days::new(1);
        let Ok(range) = DateRange::new(previous_start, previous_end) else {
            return;
        };
        let directory = self.services.exports_dir.join("reports");
        let stem = format!("week-review-{previous_start}");
        if directory.join(format!("{stem}.md")).exists() {
            return;
        }
        let reports = self.services.reports.clone();
        let spawned = std::thread::Builder::new()
            .name("weekly-report".to_owned())
            .spawn(move || {
                match reports.export_named(
                    range,
                    week_starts_on,
                    ReportFormat::Markdown,
                    &directory,
                    &stem,
                ) {
                    Ok(path) => tracing::info!(report = %path.display(), "weekly report saved"),
                    Err(error) => tracing::warn!(%error, "automatic weekly report failed"),
                }
            });
        if let Err(error) = spawned {
            tracing::warn!(%error, "cannot start weekly report worker");
        }
    }

    /// Toggles borderless fullscreen, saves the preference and lets the
    /// `full-screen: AppState.full-screen` binding in app-window.slint move
    /// the native window.
    fn toggle_fullscreen(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let next = !self.state.borrow().settings.full_screen;
        match self.update_settings(|settings| settings.full_screen = next) {
            Ok(settings) => {
                ui.global::<AppState>()
                    .set_full_screen(settings.full_screen);
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn on_tick(&self) {
        let timer = self.state.borrow().settings.active_timer.clone();
        if let Some(timer) = timer {
            let (label, finished) = self.timer_label(&timer);
            if finished {
                self.finish_pomodoro(&timer);
                return;
            }
            if let Some(ui) = self.ui() {
                ui.global::<AppState>().set_time_timer_label(label.into());
            }
        }
        let tick = {
            let mut state = self.state.borrow_mut();
            state.ticks = state.ticks.wrapping_add(1);
            state.ticks
        };
        // Every 30 seconds refresh due reminders while the Today screen is
        // open, so a snoozed reminder comes back without user interaction.
        if tick % 30 == 0
            && let Some(ui) = self.ui()
            && ui.global::<AppState>().get_page() == 0
        {
            self.refresh_notifications(&ui);
        }
        // Persist an unsaved new-habit form as a draft (writes only on change).
        if tick % 2 == 0 {
            self.autosave_habit_draft_if_needed();
        }
        // Journal autosave: once a second while edited (debounce is natural
        // because the dirty flag only flips on real changes).
        self.autosave_journal_if_dirty();
        if tick % 2 == 0 {
            self.process_native_events();
            self.process_picker_result();
        }
        if tick % 30 == 0 {
            self.sync_native_reminders_if_changed();
        }
        // Midnight / day-start rollover: refresh the open screen when the
        // logical date changes under the user.
        let now_day = self.today();
        let previous_day = self.state.borrow().current_day;
        if now_day != previous_day {
            self.state.borrow_mut().current_day = now_day;
            if let Some(ui) = self.ui() {
                self.refresh_header(&ui);
                let page = ui.global::<AppState>().get_page();
                match page {
                    0 => self.refresh_today(),
                    1 => self.refresh_habits(),
                    2 => self.refresh_calendar(),
                    3 => self.refresh_journal(),
                    4 => self.refresh_insights(),
                    7 => self.refresh_review(),
                    _ => {}
                }
                toast(&ui, "Наступил новый день — экран обновлён", false);
            }
        }
    }

    /// Human label for the running timer and whether a pomodoro has finished.
    pub(super) fn timer_label(&self, timer: &ActiveTimer) -> (String, bool) {
        let now = if timer.paused_at.is_some() {
            timer
                .paused_at
                .unwrap_or_else(|| self.services.clock.now_utc())
        } else {
            self.services.clock.now_utc()
        };
        let elapsed = (now - timer.started_at).num_seconds().max(0);
        if timer.pomodoro {
            let settings = self.state.borrow().settings.clone();
            let (phase_minutes, phase_label, done_label) = match timer.phase {
                habits_domain::settings::TimerPhase::Work => (
                    i64::from(settings.pomodoro_minutes.max(1)),
                    "Помидор",
                    "Помидор завершён",
                ),
                habits_domain::settings::TimerPhase::Break => (
                    i64::from(settings.pomodoro_break_minutes.max(1)),
                    "Перерыв",
                    "Перерыв завершён",
                ),
                habits_domain::settings::TimerPhase::LongBreak => (
                    i64::from(settings.timer_long_break_minutes.max(1)),
                    "Длинный перерыв",
                    "Длинный перерыв завершён",
                ),
            };
            let remaining = phase_minutes * 60 - elapsed;
            if remaining <= 0 && timer.paused_at.is_none() {
                return (done_label.to_owned(), true);
            }
            let remaining = remaining.max(0);
            let label = format!(
                "{}:{:02} · {phase_label} · {}",
                remaining / 60,
                remaining % 60,
                timer.activity
            );
            (label, false)
        } else {
            let paused = if timer.paused_at.is_some() {
                " · пауза"
            } else {
                ""
            };
            (
                format!(
                    "{}{paused} · {}",
                    format::duration_hms(u64::try_from(elapsed).unwrap_or(0)),
                    timer.activity
                ),
                false,
            )
        }
    }

    fn finish_pomodoro(&self, timer: &ActiveTimer) {
        let Some(ui) = self.ui() else {
            return;
        };
        let settings = self.state.borrow().settings.clone();
        let now = self.services.clock.now_utc();
        let work_minutes = settings.pomodoro_minutes.clamp(5, 120);
        let break_minutes = settings.pomodoro_break_minutes.clamp(1, 60);
        let long_break_minutes = settings.timer_long_break_minutes.clamp(5, 60);
        let cycles_target = settings.timer_cycles_before_long_break.max(1);
        let message: String;
        match timer.phase {
            habits_domain::settings::TimerPhase::Work => {
                let logged = self.services.time.log_time_detailed(
                    timer.date,
                    timer.category,
                    &timer.activity,
                    work_minutes,
                    "",
                    Some(timer.started_at),
                    Some(now),
                    timer.habit_id,
                    "",
                    &timer.project,
                );
                if let Err(error) = logged {
                    fail(&ui, error.user_message());
                }
                // A timer started from a habit completes it automatically.
                if let Some(habit_id) = timer.habit_id
                    && let Err(error) = self
                        .services
                        .habits
                        .log_habit(habit_id, timer.date, None, "")
                {
                    tracing::warn!(%error, "timer could not complete linked habit");
                }
                let next_cycle = timer.cycle.saturating_add(1);
                let long = next_cycle >= u16::from(cycles_target);
                let next_phase = if long {
                    habits_domain::settings::TimerPhase::LongBreak
                } else {
                    habits_domain::settings::TimerPhase::Break
                };
                let phase_minutes = if long {
                    long_break_minutes
                } else {
                    break_minutes
                };
                if settings.timer_auto_start_break {
                    let mut next = timer.clone();
                    next.phase = next_phase;
                    next.started_at = now;
                    next.paused_at = None;
                    next.category = habits_domain::time_entry::TimeCategory::Neutral;
                    next.cycle = if long { 0 } else { next_cycle };
                    let _ = self.update_settings(|s| s.active_timer = Some(next));
                    message = format!(
                        "Помидор завершён. Начат {} на {phase_minutes} мин.",
                        next_phase.as_str()
                    );
                } else {
                    let _ = self.update_settings(|s| s.active_timer = None);
                    message = format!("Помидор завершён. Сделайте перерыв {phase_minutes} мин.");
                }
            }
            habits_domain::settings::TimerPhase::Break
            | habits_domain::settings::TimerPhase::LongBreak => {
                if settings.timer_auto_start_work {
                    let mut next = timer.clone();
                    next.phase = habits_domain::settings::TimerPhase::Work;
                    next.started_at = now;
                    next.paused_at = None;
                    next.category = habits_domain::time_entry::TimeCategory::Useful;
                    let _ = self.update_settings(|s| s.active_timer = Some(next));
                    message = "Перерыв завершён. Начата новая рабочая фаза.".to_owned();
                } else {
                    let _ = self.update_settings(|s| s.active_timer = None);
                    message = "Перерыв завершён. Можно начинать следующий помидор.".to_owned();
                }
            }
        }
        let active = self.state.borrow().settings.active_timer.clone();
        self.sync_native_timer(active.as_ref());
        self.feedback(true, false);
        toast(&ui, &message, false);
        if ui.global::<AppState>().get_page() == 0 {
            self.refresh_today();
        }
    }

    /// Short haptic/sound feedback respecting the user's preferences.
    pub(super) fn feedback(&self, success: bool, strong: bool) {
        let settings = self.state.borrow().settings.clone();
        if settings.haptics {
            crate::android_native::haptic(strong);
        }
        if success && settings.sounds {
            crate::android_native::play_tone(true);
        }
    }

    /// Recomputes the 14-day native reminder schedule and pushes it to the
    /// Android `AlarmManager` only when it actually changed.
    pub(super) fn sync_native_reminders_if_changed(&self) {
        let Ok(items) = self
            .services
            .reminders
            .upcoming_schedule(self.local_now(), 14)
        else {
            return;
        };
        let Ok(json) = serde_json::to_string(&items) else {
            return;
        };
        let mut snapshot = self.native_reminders_snapshot.borrow_mut();
        if *snapshot != json {
            crate::android_native::schedule_reminders(&json);
            *snapshot = json;
        }
    }

    /// Updates the Android foreground timer notification and keep-screen-on.
    pub(super) fn sync_native_timer(&self, timer: Option<&ActiveTimer>) {
        let Some(timer) = timer else {
            crate::android_native::stop_focus_timer();
            crate::android_native::set_keep_screen_on(false);
            return;
        };
        let settings = self.state.borrow().settings.clone();
        let started_ms = timer.started_at.timestamp_millis();
        let ends_ms = if timer.pomodoro && timer.paused_at.is_none() {
            let minutes = match timer.phase {
                habits_domain::settings::TimerPhase::Work => settings.pomodoro_minutes.max(1),
                habits_domain::settings::TimerPhase::Break => {
                    settings.pomodoro_break_minutes.max(1)
                }
                habits_domain::settings::TimerPhase::LongBreak => {
                    settings.timer_long_break_minutes.max(5)
                }
            };
            started_ms + i64::from(minutes) * 60_000
        } else {
            0
        };
        crate::android_native::start_focus_timer(
            &timer.activity,
            timer.phase.as_str(),
            started_ms,
            ends_ms,
            timer.pomodoro,
        );
        crate::android_native::set_keep_screen_on(
            settings.keep_screen_on_focus && timer.paused_at.is_none(),
        );
    }

    /// Applies actions performed from notification buttons and the widget.
    pub(super) fn process_native_events(&self) {
        let raw = crate::android_native::consume_pending_actions();
        if raw.is_empty() {
            return;
        }
        let mut refresh = false;
        let mut toast_text: Option<String> = None;
        for line in raw.lines() {
            let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
                continue;
            };
            let Some(action) = value.get("action").and_then(serde_json::Value::as_str) else {
                continue;
            };
            match action {
                "start_timer" => self.start_native_focus_timer(),
                "stop_timer" => self.stop_timer(),
                "quick_note" => self.open_quick_panel(),
                "complete" | "toggle" => {
                    refresh = true;
                    toast_text = Some("Привычка отмечена из уведомления".to_owned());
                }
                "add1" => {
                    refresh = true;
                    toast_text = Some("Добавлена одна единица из уведомления".to_owned());
                }
                "skip" => {
                    refresh = true;
                    toast_text = Some("День пропущен из уведомления".to_owned());
                }
                _ => {}
            }
        }
        if !refresh {
            return;
        }
        {
            let mut state = self.state.borrow_mut();
            state.calendar_data = None;
            state.detail_habit = None;
        }
        if let Some(ui) = self.ui() {
            match ui.global::<AppState>().get_page() {
                0 => self.refresh_today(),
                1 => self.refresh_habits(),
                2 => self.refresh_calendar(),
                3 => self.refresh_journal(),
                4 => self.refresh_insights(),
                7 => self.refresh_review(),
                _ => {}
            }
            if let Some(text) = toast_text {
                toast(&ui, text, false);
            }
        }
    }

    fn start_native_focus_timer(&self) {
        if self.state.borrow().settings.active_timer.is_some() {
            return;
        }
        let settings = self.state.borrow().settings.clone();
        let timer = ActiveTimer {
            activity: "Фокус".to_owned(),
            category: habits_domain::time_entry::TimeCategory::Useful,
            started_at: self.services.clock.now_utc(),
            date: self.today(),
            paused_at: None,
            pomodoro: settings.pomodoro && settings.features.pomodoro,
            habit_id: None,
            phase: habits_domain::settings::TimerPhase::Work,
            cycle: 0,
            project: String::new(),
        };
        if self
            .update_settings(|value| value.active_timer = Some(timer.clone()))
            .is_ok()
        {
            self.sync_native_timer(Some(&timer));
            if let Some(ui) = self.ui()
                && ui.global::<AppState>().get_page() == 0
            {
                self.refresh_today();
            }
        }
    }

    /// Consumes the result of a Storage Access Framework picker and imports
    /// the selected file (copying it to the existing import folder first).
    pub(super) fn process_picker_result(&self) {
        let result = crate::android_native::consume_picker_result();
        if result.is_empty() {
            return;
        }
        let Some(ui) = self.ui() else {
            return;
        };
        if let Some(rest) = result.strip_prefix("OK\n") {
            let source = PathBuf::from(rest.trim());
            let directory = self.services.exports_dir.join("import");
            if let Err(error) = std::fs::create_dir_all(&directory) {
                fail(&ui, format!("Не удалось открыть папку импорта: {error}"));
                return;
            }
            let is_csv = source
                .extension()
                .and_then(|value| value.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("csv"));
            let target_name = if is_csv {
                "habits.csv"
            } else {
                "habits-import.json"
            };
            let target = directory.join(target_name);
            if source != target
                && let Err(error) = std::fs::rename(&source, &target)
                    .or_else(|_| std::fs::copy(&source, &target).map(|_| ()))
            {
                fail(
                    &ui,
                    format!("Не удалось подготовить файл к импорту: {error}"),
                );
                return;
            }
            self.import_data();
        } else if let Some(rest) = result.strip_prefix("ERROR\n") {
            fail(&ui, format!("Не удалось выбрать файл: {}", rest.trim()));
        } else if result.starts_with("SAVED\n") {
            toast(&ui, "Файл сохранён в выбранное место", false);
        }
    }

    fn undo_last_action(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let Some(action) = self.state.borrow_mut().undo.take() else {
            return;
        };
        let result: AppResult<()> = match action {
            UndoAction::Time(entry) => self
                .services
                .repos
                .time_entries
                .upsert(&entry)
                .map_err(habits_application::AppError::from),
            UndoAction::Journal(entry) => self
                .services
                .repos
                .journal
                .upsert(&entry)
                .map_err(habits_application::AppError::from),
            UndoAction::Sleep(record) => self
                .services
                .repos
                .sleep
                .upsert(&record)
                .map_err(habits_application::AppError::from),
            UndoAction::HabitArchived(habit) => self
                .services
                .repos
                .habits
                .upsert(&habit)
                .map_err(habits_application::AppError::from),
            UndoAction::HabitEntry {
                habit_id,
                date,
                previous,
            } => match previous {
                Some(entry) => self
                    .services
                    .repos
                    .habit_entries
                    .upsert(&entry)
                    .map_err(habits_application::AppError::from),
                None => self
                    .services
                    .repos
                    .habit_entries
                    .delete(habit_id, date)
                    .map(|_| ())
                    .map_err(habits_application::AppError::from),
            },
            UndoAction::HabitEntries(touched) => self.services.repos.atomically(|| {
                for (habit_id, date, previous) in &touched {
                    match previous {
                        Some(entry) => self.services.repos.habit_entries.upsert(entry)?,
                        None => {
                            self.services.repos.habit_entries.delete(*habit_id, *date)?;
                        }
                    }
                }
                Ok(())
            }),
        };
        if let Err(error) = result {
            fail(&ui, error.user_message());
            return;
        }
        toast(&ui, "Действие отменено", false);
        match ui.global::<AppState>().get_page() {
            0 => self.refresh_today(),
            1 => self.refresh_habits(),
            2 => self.refresh_calendar(),
            3 => self.refresh_journal(),
            _ => {}
        }
        if ui.global::<AppState>().get_show_habit_detail() {
            self.refresh_habit_detail();
        }
    }

    pub(super) fn refresh_header(&self, ui: &AppWindow) {
        let today = self.today();
        let state = ui.global::<AppState>();
        state.set_today_long_date(format::long_date_ru(today).into());
        state.set_today_label(format::weekday_date_ru(today).into());
        state.set_header_day_label(format::day_number(today).into());
        state.set_header_month_label(format::month_genitive(today).into());
        state.set_header_weekday_label(format::weekday_name(today).into());
        state.set_header_year_label(today.year().to_string().into());
    }

    /// Recomputes the seven-day "week pulse" strip shown in the Today
    /// masthead: for each of the last seven days, how many scheduled habits
    /// were completed out of how many were due.
    pub(super) fn refresh_week_pulse(&self, ui: &AppWindow, today: NaiveDate) {
        let habits = self.services.habits.list_habits(false).unwrap_or_default();
        let start = today - Days::new(6);
        let entries = habits_domain::range::DateRange::new(start, today)
            .ok()
            .and_then(|range| self.services.repos.habit_entries.list_between(range).ok())
            .unwrap_or_default();
        let active_ids: std::collections::BTreeSet<HabitId> =
            habits.iter().map(|habit| habit.id).collect();
        let mut pulses = Vec::with_capacity(7);
        for offset in 0..7_u64 {
            let Some(day) = start.checked_add_days(Days::new(offset)) else {
                continue;
            };
            let total = habits
                .iter()
                .filter(|habit| habit.is_active_on(day) && habit.is_due_on(day))
                .count();
            let done = entries
                .iter()
                .filter(|entry| {
                    entry.date == day && entry.completed && active_ids.contains(&entry.habit_id)
                })
                .count();
            pulses.push(DayPulse {
                weekday: i32::try_from(day.weekday().num_days_from_monday()).unwrap_or(0),
                done: i32::try_from(done.min(total)).unwrap_or(0),
                total: i32::try_from(total).unwrap_or(0),
                is_today: day == today,
            });
        }
        ui.global::<AppState>()
            .set_week_pulse(ModelRc::new(VecModel::from(pulses)));
    }

    pub(super) fn ui(&self) -> Option<AppWindow> {
        self.ui.upgrade()
    }

    /// Current local date. A fixed time zone chosen in settings overrides the
    /// device time zone so dates and reminders follow the user's preference.
    pub(super) fn today(&self) -> NaiveDate {
        let settings = self.state.borrow().settings.clone();
        let now_local = self.local_now_with_offset(settings.timezone_offset_minutes);
        settings.logical_date(now_local.naive_local())
    }

    fn local_now_with_offset(&self, offset: Option<i32>) -> DateTime<FixedOffset> {
        if let Some(zone) = offset.and_then(|minutes| FixedOffset::east_opt(minutes * 60)) {
            self.services.clock.now_utc().with_timezone(&zone)
        } else {
            let local = Local::now();
            self.services.clock.now_utc().with_timezone(local.offset())
        }
    }

    /// Current local timestamp honouring the time-zone preference.
    pub(super) fn local_now(&self) -> DateTime<FixedOffset> {
        let offset = self.state.borrow().settings.timezone_offset_minutes;
        self.local_now_with_offset(offset)
    }

    pub(super) fn week_start(&self) -> DayOfWeek {
        self.state.borrow().settings.week_starts_on
    }

    /// Persists the page the user navigated to (restored on next launch).
    fn navigate(&self, page: i32) {
        let requested = page.clamp(0, 7);
        let enabled = self.state.borrow().settings.page_enabled(requested);
        let page = if enabled { requested } else { 0 };
        if let Some(ui) = self.ui()
            && ui.global::<AppState>().get_page() == 3
            && page != 3
        {
            self.autosave_journal_if_dirty();
        }
        self.persist_last_page(page);
        self.show_page(page);
    }

    fn persist_last_page(&self, page: i32) {
        let mut settings = self.state.borrow().settings.clone();
        if settings.last_page == page {
            return;
        }
        settings.last_page = page;
        match self.services.settings.save(&settings) {
            Ok(saved) => self.state.borrow_mut().settings = saved,
            Err(error) => tracing::warn!(%error, "cannot persist last page"),
        }
    }

    /// Opens Settings on a specific category (used by the "Настроить" buttons
    /// on Today and other screens).
    pub(super) fn open_settings_category(&self, category: &str) {
        let Some(ui) = self.ui() else {
            return;
        };
        {
            let mut internal = self.state.borrow_mut();
            internal.settings_query.clear();
            category.clone_into(&mut internal.settings_category);
        }
        {
            let state = ui.global::<AppState>();
            state.set_settings_query("".into());
            state.set_settings_category(category.into());
        }
        self.persist_last_page(5);
        self.show_page(5);
    }

    fn show_page(&self, page: i32) {
        let Some(ui) = self.ui() else {
            return;
        };
        let requested = page.clamp(0, 7);
        let page = if self.state.borrow().settings.page_enabled(requested) {
            requested
        } else {
            0
        };
        let (title, subtitle) = match page {
            0 => (
                crate::i18n::tr("Сегодня"),
                crate::i18n::tr("Ритм дня: привычки, сон, время и короткая заметка."),
            ),
            1 => (
                crate::i18n::tr("Привычки"),
                crate::i18n::tr("Управляйте списком и архивом. История не удаляется."),
            ),
            2 => (
                crate::i18n::tr("Календарь"),
                crate::i18n::tr("Месяц или неделя как карта: привычки, сон, время и дневник."),
            ),
            3 => (
                crate::i18n::tr("Дневник"),
                crate::i18n::tr("Одна страница в день. Контекст для закономерностей."),
            ),
            4 => (
                crate::i18n::tr("Анализ"),
                crate::i18n::tr("Статистика, связи и рекомендации по вашим данным."),
            ),
            5 => (
                crate::i18n::tr("Настройки"),
                crate::i18n::tr("Тема, шрифт, функции, цели, напоминания, копии и здоровье базы."),
            ),
            6 => (
                crate::i18n::tr("Поиск"),
                crate::i18n::tr("Поиск по привычкам, дневнику, времени и заметкам о сне."),
            ),
            _ => (
                crate::i18n::tr("Обзор"),
                crate::i18n::tr("Итоги недели, ритм по дням и заметка для себя."),
            ),
        };
        {
            let state = ui.global::<AppState>();
            state.set_page(page);
            state.set_page_title(title.into());
            state.set_page_subtitle(subtitle.into());
        }
        // Drop the previous toast: it belongs to the screen the user just left.
        ui.global::<AppState>().set_toast_text("".into());
        ui.global::<AppState>().set_toast_action("".into());
        self.refresh_header(&ui);

        match page {
            0 => self.refresh_today(),
            1 => self.refresh_habits(),
            2 => self.refresh_calendar(),
            3 => self.refresh_journal(),
            4 => self.refresh_insights(),
            5 => {
                ui.global::<AppState>().set_settings_scroll_y(0.0);
                self.refresh_settings();
            }
            6 => self.refresh_search(),
            _ => self.refresh_review(),
        }
    }

    /// Applies a mutation to the cached settings and saves them atomically.
    pub(super) fn update_settings(
        &self,
        mutate: impl FnOnce(&mut AppSettings),
    ) -> AppResult<AppSettings> {
        let mut settings = self.state.borrow().settings.clone();
        mutate(&mut settings);
        settings.validate()?;
        self.services.settings.save(&settings)?;
        self.state.borrow_mut().settings = settings.clone();
        Ok(settings)
    }

    pub(super) fn backup_dir(&self) -> PathBuf {
        self.state
            .borrow()
            .settings
            .backup_directory
            .clone()
            .filter(|value| !value.trim().is_empty())
            .map_or_else(|| self.services.data_dir.join("backups"), PathBuf::from)
    }
}

/// Idle time after the last keystroke before live search runs a query. One
/// frame of calm instead of a database query per character keeps typing smooth
/// on budget phones and avoids rebuilding result lists under the caret.
pub(super) const SEARCH_DEBOUNCE_MS: u64 = 140;

/// First day of the week containing `date` for the given week start.
pub(super) fn week_start_date(date: NaiveDate, week_start: DayOfWeek) -> NaiveDate {
    let offset = (i64::from(date.weekday().num_days_from_monday())
        - i64::try_from(week_start.index()).unwrap_or(i64::MAX))
    .rem_euclid(7);
    date - Days::new(offset as u64)
}

pub(super) use appearance::{
    apply_analytics_layout, apply_appearance, apply_font_scale, apply_home_layout,
    apply_sleep_params, publish_palette_previews as appearance_previews,
};

/// Refreshes Today (or only its data while the preview overlay is open) after
/// a layout change.
pub(super) fn refresh_today_or_layout(
    controller: &AppController,
    ui: &AppWindow,
    _settings: &AppSettings,
) {
    let state = ui.global::<AppState>();
    if state.get_page() == 0 || state.get_home_preview_open() {
        controller.refresh_today();
    }
}

/// Shared helper for formatting a habit change for the history list.
pub(super) fn change_line_ru(change: &HabitChange, date_label: &str) -> String {
    format!(
        "{date_label} · {}: {} → {}",
        change.field, change.old_value, change.new_value
    )
}

/// Feature switch metadata shown in Settings → Функции (index = stable id).
pub(super) const FEATURE_DEFS: [(&str, &str); 12] = [
    ("Учёт сна", "Карточка «Прошлая ночь», цель и недосып."),
    ("Дневной сон", "Кнопка «+ Дневной сон» на «Сегодня»."),
    ("Учёт времени", "Таймер, записи и цели по времени."),
    ("Дневник", "Раздел «Дневник» и заметка на «Сегодня»."),
    ("Календарь", "Раздел «Календарь»: месяц и неделя."),
    ("Обзор недели", "Раздел «Обзор» и итог недели."),
    ("Анализ", "Раздел «Анализ»: графики и рекомендации."),
    ("Поиск", "Раздел «Поиск» по всем данным."),
    (
        "Быстрый ввод",
        "Кнопка «+» в шапке: заметка, время и привычки.",
    ),
    ("Достижения", "Блок достижений в «Анализе»."),
    ("Помидор", "Режим помидора для таймера."),
    (
        "Автосохранение дневника",
        "Сохранять запись при уходе с экрана.",
    ),
];

/// Current value of a feature switch by its stable index.
pub(super) const fn feature_value(features: &FeatureSettings, index: usize) -> Option<bool> {
    Some(match index {
        0 => features.sleep,
        1 => features.naps,
        2 => features.time_tracking,
        3 => features.journal,
        4 => features.calendar,
        5 => features.review,
        6 => features.insights,
        7 => features.search,
        8 => features.quick_capture,
        9 => features.achievements,
        10 => features.pomodoro,
        11 => features.journal_autosave,
        _ => return None,
    })
}

/// Writes a feature switch by its stable index; returns false for unknown ids.
pub(super) fn set_feature_value(features: &mut FeatureSettings, index: usize, value: bool) -> bool {
    match index {
        0 => features.sleep = value,
        1 => features.naps = value,
        2 => features.time_tracking = value,
        3 => features.journal = value,
        4 => features.calendar = value,
        5 => features.review = value,
        6 => features.insights = value,
        7 => features.search = value,
        8 => features.quick_capture = value,
        9 => features.achievements = value,
        10 => features.pomodoro = value,
        11 => features.journal_autosave = value,
        _ => return false,
    }
    true
}

fn feature_rows(settings: &AppSettings, start: usize, end: usize) -> Vec<FeatureToggle> {
    (start..end)
        .map(|index| {
            let (label, hint) = FEATURE_DEFS.get(index).copied().unwrap_or(("", ""));
            FeatureToggle {
                id: i32::try_from(index).unwrap_or(0),
                label: label.into(),
                hint: hint.into(),
                enabled: feature_value(&settings.features, index).unwrap_or(false),
            }
        })
        .collect()
}

/// Publishes feature switches to the UI: page visibility, Today cards and
/// the two-column toggle list in Settings.
pub(super) fn apply_features(ui: &AppWindow, settings: &AppSettings) {
    let state = ui.global::<AppState>();
    let features = &settings.features;
    state.set_feature_sleep(features.sleep);
    state.set_feature_naps(features.naps);
    state.set_feature_time(features.time_tracking);
    state.set_feature_journal(features.journal);
    state.set_feature_calendar(features.calendar);
    state.set_feature_review(features.review);
    state.set_feature_insights(features.insights);
    state.set_feature_search(features.search);
    state.set_feature_quick(features.quick_capture);
    state.set_feature_achievements(features.achievements);
    state.set_feature_pomodoro(features.pomodoro);
    state.set_feature_toggles_left(ModelRc::new(VecModel::from(feature_rows(settings, 0, 6))));
    state.set_feature_toggles_right(ModelRc::new(VecModel::from(feature_rows(settings, 6, 12))));
}

pub(super) fn parse_id<T>(value: &str, entity: &str) -> Result<T, String>
where
    T: FromStr,
    T::Err: std::fmt::Display,
{
    value
        .parse()
        .map_err(|error| format!("Некорректный идентификатор {entity}: {error}"))
}

pub(super) fn parse_date(value: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(value, "%Y-%m-%d")
        .map_err(|error| format!("Некорректная дата «{value}»: {error}"))
}

/// Parses `#RRGGBB`, falling back to the ember accent.
pub(super) fn hex_color(value: &str) -> Color {
    let hex = value.strip_prefix('#').unwrap_or(value);
    if hex.len() == 6
        && let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&hex[0..2], 16),
            u8::from_str_radix(&hex[2..4], 16),
            u8::from_str_radix(&hex[4..6], 16),
        )
    {
        return Color::from_rgb_u8(r, g, b);
    }
    Color::from_rgb_u8(0xC0, 0x49, 0x1F)
}

/// Opens a directory in the system file manager (Explorer on Windows).
/// Android has no filesystem-wide "open folder" intent: the UI simply shows
/// the path in a toast instead (see the settings controller).
pub(super) fn open_folder(path: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(path)?;
    #[cfg(target_os = "android")]
    {
        let _ = path;
        return Ok(());
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer").arg(path).spawn()?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg(path).spawn()?;
        Ok(())
    }
    #[cfg(all(unix, not(target_os = "macos"), not(target_os = "android")))]
    {
        std::process::Command::new("xdg-open").arg(path).spawn()?;
        Ok(())
    }
}

/// Returns keyboard focus to the global shortcuts after an overlay closes.
pub(super) fn request_refocus(ui: &AppWindow) {
    let state = ui.global::<AppState>();
    state.set_refocus_tick(state.get_refocus_tick().wrapping_add(1));
}

/// Remembers the undo action and shows a toast with the "Отменить" button.
pub(super) fn toast_undo(ui: &AppWindow, message: impl Into<slint::SharedString>) {
    let state = ui.global::<AppState>();
    state.set_toast_text(message.into());
    state.set_toast_error(false);
    state.set_toast_action("Отменить".into());
    start_toast_timer(ui);
}

const TOAST_DURATION: Duration = Duration::from_secs(6);

thread_local! {
    // Single-shot timer for the toast bar. Calling `start` again restarts the
    // countdown, so a new message always gets its full 6 seconds even when it
    // replaces one that was about to expire.
    static TOAST_TIMER: slint::Timer = slint::Timer::default();
}

fn start_toast_timer(ui: &AppWindow) {
    let weak = ui.as_weak();
    TOAST_TIMER.with(|timer| {
        timer.start(TimerMode::SingleShot, TOAST_DURATION, move || {
            if let Some(ui) = weak.upgrade() {
                let state = ui.global::<AppState>();
                state.set_toast_text("".into());
                state.set_toast_action("".into());
            }
        });
    });
}

pub(super) fn toast(ui: &AppWindow, message: impl Into<slint::SharedString>, error: bool) {
    let state = ui.global::<AppState>();
    state.set_toast_text(message.into());
    state.set_toast_error(error);
    state.set_toast_action("".into());
    start_toast_timer(ui);
}

pub(super) fn fail(ui: &AppWindow, message: impl Into<slint::SharedString>) {
    toast(ui, message, true);
}

/// Keeps the achievement codes seen so far to toast newly unlocked ones.
pub(super) type SeenAchievements = Arc<std::sync::Mutex<Option<BTreeSet<String>>>>;
