//! Settings screen: preferences, goals, database health, backups and exports.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use chrono::{Local, NaiveTime};
use habits_application::BackupUseCase;
use habits_application::data_export::MAX_IMPORT_BYTES;
use habits_application::data_export::{
    export_json, habits_ics, render_habits_csv, render_sleep_csv, render_time_csv,
};
use habits_domain::days::DayOfWeek;
use habits_domain::settings::{AppSettings, PINNED_SECTIONS};
use habits_infrastructure::{
    DatabaseStats, ENCRYPTED_EXTENSION, EncryptedBackupService, SqliteBackupService,
    list_encrypted_backups,
};
use slint::{ComponentHandle as _, ModelRc, VecModel};
use zeroize::Zeroizing;

use super::{
    AppController, apply_appearance, apply_features, apply_font_scale, fail, feature_value,
    open_folder, refresh_today_or_layout, set_feature_value, toast, week_start_date,
};
use crate::format;
use crate::{Actions, AppState, AppWindow, BackupRow};

impl AppController {
    pub(super) fn bind_settings(self: &Rc<Self>, actions: &Actions) {
        {
            let this = Rc::clone(self);
            actions.on_set_week_start(move |value| this.set_week_start(value));
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_notifications(move || this.toggle_notifications());
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_auto_backup(move || this.toggle_auto_backup());
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_auto_weekly_report(move || this.toggle_auto_weekly_report());
        }
        {
            let this = Rc::clone(self);
            actions.on_save_settings(move || this.save_settings());
        }
        {
            let this = Rc::clone(self);
            actions.on_create_backup(move || this.create_backup());
        }
        {
            let this = Rc::clone(self);
            actions.on_create_encrypted_backup(move || this.create_encrypted_backup());
        }
        {
            let this = Rc::clone(self);
            actions.on_restore_encrypted_backup(move || this.restore_encrypted_backup());
        }
        {
            let this = Rc::clone(self);
            actions.on_restore_backup(move |id| this.restore_backup(id.as_str()));
        }
        {
            let this = Rc::clone(self);
            actions.on_cancel_restore(move || this.cancel_restore());
        }
        {
            let this = Rc::clone(self);
            actions.on_request_delete_backup(move |id| this.request_delete_backup(id.as_str()));
        }
        {
            let this = Rc::clone(self);
            actions.on_delete_backup(move |id| this.delete_backup(id.as_str()));
        }
        {
            let this = Rc::clone(self);
            actions.on_cancel_delete_backup(move || this.cancel_delete_backup());
        }
        {
            let this = Rc::clone(self);
            actions.on_check_database(move || this.check_database());
        }
        {
            let this = Rc::clone(self);
            actions.on_optimize_database(move || this.optimize_database());
        }
        {
            let this = Rc::clone(self);
            actions.on_export_all_data(move || this.export_all_data());
        }
        {
            let this = Rc::clone(self);
            actions.on_open_data_folder(move || this.open_data_folder());
        }
        {
            let this = Rc::clone(self);
            actions.on_open_backups_folder(move || this.open_backups_folder());
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_settings_advanced(move || this.toggle_settings_advanced());
        }
        {
            let this = Rc::clone(self);
            actions.on_run_settings_search(move || this.run_settings_search());
        }
        {
            let this = Rc::clone(self);
            actions.on_set_settings_category(move |category| {
                this.set_settings_category(category.as_str());
            });
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_settings_pin(move |id| this.toggle_settings_pin(id.as_str()));
        }
        {
            let this = Rc::clone(self);
            actions.on_reset_settings_section(move |id| this.reset_settings_section(id.as_str()));
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_autostart(move || this.toggle_autostart());
        }
        {
            let this = Rc::clone(self);
            actions.on_export_csv_bundle(move || this.export_csv_bundle());
        }
        {
            let this = Rc::clone(self);
            actions.on_export_ics(move || this.export_ics());
        }
        {
            let this = Rc::clone(self);
            actions.on_import_data(move || this.import_data());
        }
        {
            let this = Rc::clone(self);
            actions.on_export_diagnostics(move || this.export_diagnostics());
        }
        {
            let this = Rc::clone(self);
            actions.on_set_font_scale(move |percent| this.set_font_scale(percent));
        }
        {
            let this = Rc::clone(self);
            actions.on_set_start_page(move |page| this.set_start_page(page));
        }
        {
            let this = Rc::clone(self);
            actions.on_set_language(move |index| this.set_language(index));
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_feature(move |index| this.toggle_feature(index));
        }
        {
            let this = Rc::clone(self);
            actions.on_request_reset_settings(move || this.request_reset_settings());
        }
        {
            let this = Rc::clone(self);
            actions.on_confirm_reset_settings(move || this.confirm_reset_settings());
        }
        {
            let this = Rc::clone(self);
            actions.on_cancel_reset_settings(move || this.cancel_reset_settings());
        }
        {
            let this = Rc::clone(self);
            actions.on_replay_onboarding(move || this.replay_onboarding());
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_simple_mode(move || {
                this.commit_settings_change(|settings| {
                    settings.simple_mode = !settings.simple_mode;
                });
            });
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_amoled(move || {
                this.commit_settings_change(|settings| settings.amoled = !settings.amoled);
            });
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_high_contrast(move || {
                this.commit_settings_change(|settings| {
                    settings.high_contrast = !settings.high_contrast;
                });
            });
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_timer_auto_break(move || {
                this.commit_settings_change(|settings| {
                    settings.timer_auto_start_break = !settings.timer_auto_start_break;
                });
            });
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_timer_auto_work(move || {
                this.commit_settings_change(|settings| {
                    settings.timer_auto_start_work = !settings.timer_auto_start_work;
                });
            });
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_quiet_hours(move || {
                this.commit_settings_change(|settings| {
                    settings.notifications.quiet_hours_enabled =
                        !settings.notifications.quiet_hours_enabled;
                });
            });
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_warm_texts(move || {
                this.commit_settings_change(|settings| {
                    settings.notifications.warm_texts = !settings.notifications.warm_texts;
                });
            });
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_hide_lock_content(move || {
                this.commit_settings_change(|settings| {
                    settings.notifications.hide_content_on_lock_screen =
                        !settings.notifications.hide_content_on_lock_screen;
                });
            });
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_journal_focus(move || {
                this.commit_settings_change(|settings| {
                    settings.journal_settings.focus_mode = !settings.journal_settings.focus_mode;
                });
            });
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_journal_mood_chips(move || {
                this.commit_settings_change(|settings| {
                    settings.journal_settings.mood_chips = !settings.journal_settings.mood_chips;
                });
            });
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_privacy_recents(move || {
                this.commit_settings_change(|settings| {
                    settings.privacy_protect_recents = !settings.privacy_protect_recents;
                });
            });
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_evening_ritual(move || {
                this.commit_settings_change(|settings| {
                    settings.sleep.evening_ritual = !settings.sleep.evening_ritual;
                });
            });
        }
        {
            let this = Rc::clone(self);
            actions.on_set_day_start(move |hour| {
                let hour = hour.clamp(0, 6);
                this.commit_settings_change(|settings| {
                    settings.day_start_hour = u8::try_from(hour).unwrap_or(0);
                });
            });
        }
        {
            let this = Rc::clone(self);
            actions.on_wipe_all_data(move || this.wipe_all_data());
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_haptics(move || {
                this.commit_settings_change(|settings| settings.haptics = !settings.haptics);
            });
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_sounds(move || {
                this.commit_settings_change(|settings| settings.sounds = !settings.sounds);
            });
        }
        {
            let this = Rc::clone(self);
            actions.on_share_latest_export(move || this.share_latest_export());
        }
        actions.on_open_notification_settings(crate::android_native::open_notification_settings);
    }

    /// Permanently erases every user record after the confirmation word and
    /// removes local backups, then returns to the first-launch onboarding.
    fn wipe_all_data(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let typed = ui
            .global::<AppState>()
            .get_wipe_confirm_text()
            .trim()
            .to_uppercase();
        if typed != "СТЕРЕТЬ" && typed != "ERASE" {
            fail(
                &ui,
                "Чтобы удалить все данные, введите слово СТЕРЕТЬ (или ERASE).",
            );
            return;
        }
        if let Err(error) = self.services.db.wipe_all_data() {
            fail(&ui, format!("Не удалось удалить данные: {error}"));
            return;
        }
        // Remove local backup files as well: backups belong to the erased data.
        for directory in [self.backup_dir(), self.encrypted_dir()] {
            if let Ok(entries) = std::fs::read_dir(&directory) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_file() {
                        let _ = std::fs::remove_file(path);
                    }
                }
            }
        }
        let defaults = AppSettings::default();
        let _ = self.services.settings.save(&defaults);
        {
            let today = self.today();
            let mut internal = self.state.borrow_mut();
            internal.settings = defaults.clone();
            internal.insights_period = defaults.insights_period;
            internal.review_week_start = week_start_date(today, defaults.week_starts_on);
            internal.calendar_data = None;
            internal.calendar_filter = None;
            internal.detail_habit = None;
            internal.habit_selection.clear();
            internal.habit_selection_mode = false;
            internal.undo = None;
            internal.journal_tag_filter.clear();
            internal.journal_search.clear();
            internal.selected_day = today;
            internal.journal_date = today;
        }
        ui.global::<AppState>().set_wipe_confirm_text("".into());
        apply_features(&ui, &defaults);
        let dark = self.state.borrow().system_dark;
        apply_appearance(&ui, &defaults, dark);
        self.refresh_settings();
        self.show_page(0);
        if !defaults.onboarding_done {
            self.show_onboarding();
        }
        toast(&ui, "Все данные удалены", false);
    }

    /// Persists a small boolean/number setting, re-applies behaviour and
    /// republishes the settings UI fields immediately.
    pub(super) fn commit_settings_change(&self, mutate: impl FnOnce(&mut AppSettings)) {
        let Some(ui) = self.ui() else {
            return;
        };
        match self.update_settings(mutate) {
            Ok(settings) => {
                apply_features(&ui, &settings);
                let dark = self.state.borrow().system_dark;
                apply_appearance(&ui, &settings, dark);
                self.refresh_prefs_fields(&ui, &settings);
                if ui.global::<AppState>().get_page() == 0 {
                    self.refresh_today();
                } else {
                    self.refresh_today_home_only();
                }
                toast(&ui, "Настройка сохранена", false);
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    pub(super) fn refresh_settings(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let settings = match self.services.settings.load() {
            Ok(settings) => settings,
            Err(error) => {
                fail(&ui, error.user_message());
                AppSettings::default()
            }
        };
        {
            let mut internal = self.state.borrow_mut();
            if matches!(settings.insights_period, 7 | 30 | 90 | 365) {
                internal.insights_period = settings.insights_period;
            }
            internal.settings = settings.clone();
        }

        let state = ui.global::<AppState>();
        state.set_settings_notifications(settings.notifications_enabled);
        state.set_settings_auto_backup(settings.auto_backup);
        state.set_settings_auto_weekly_report(settings.auto_weekly_report);
        state.set_settings_compact_cards(settings.compact_cards);
        state.set_settings_theme(i32::from(settings.theme == "dark"));
        state.set_settings_autostart(settings.autostart);
        state.set_settings_auto_backup_keep(settings.auto_backup_keep.to_string().into());
        state.set_settings_weekly_goal(settings.weekly_useful_goal_minutes.to_string().into());
        state.set_settings_wasted_limit(settings.wasted_limit_minutes.to_string().into());
        state.set_settings_productivity_goal(settings.productivity_goal.to_string().into());
        state.set_settings_data_path(self.services.data_dir.display().to_string().into());
        state.set_settings_version(
            format!(
                "Habits {} · схема БД v{}",
                env!("CARGO_PKG_VERSION"),
                self.services.db.schema_version().unwrap_or(0)
            )
            .into(),
        );
        state.set_settings_font_scale(i32::try_from(settings.font_scale).unwrap_or(100));
        state.set_settings_start_page(settings.start_page);
        state.set_settings_pomodoro_minutes(settings.pomodoro_minutes.to_string().into());
        state.set_settings_pomodoro_break(settings.pomodoro_break_minutes.to_string().into());
        state.set_settings_default_reminder(
            settings
                .default_habit_reminder
                .map_or_else(String::new, |time| time.format("%H:%M").to_string())
                .into(),
        );
        state.set_confirm_reset_settings(false);
        state.set_pomodoro_label(format!("Помидор {} мин", settings.pomodoro_minutes).into());
        state.set_hide_completed(settings.hide_completed_today);
        state.set_confirm_delete_backup("".into());
        state.set_settings_reminder_time(
            settings
                .daily_reminder_time
                .map_or_else(String::new, |time| time.format("%H:%M").to_string())
                .into(),
        );
        state.set_settings_backup_dir(
            settings
                .backup_directory
                .clone()
                .unwrap_or_else(|| self.services.data_dir.join("backups").display().to_string())
                .into(),
        );
        state.set_settings_useful_goal(settings.useful_minutes_goal.to_string().into());
        state.set_settings_sleep_goal(format::hours_ru(settings.sleep_goal_minutes).into());

        // Restoring a backup or resetting settings may change appearance and
        // feature switches, so re-apply everything whenever this screen loads.
        apply_features(&ui, &settings);
        apply_appearance(&ui, &settings, self.state.borrow().system_dark);
        crate::i18n::set_language(settings.language.as_str());
        crate::i18n::apply_language(&ui, settings.language.as_str());
        self.refresh_prefs_fields(&ui, &settings);
        self.refresh_sleep_settings_fields(&ui, &settings);

        self.refresh_health(&ui);
        self.refresh_db_stats(&ui);
        self.refresh_backups(&ui);
        self.refresh_encrypted_status(&ui);
        self.refresh_settings_view();
    }

    fn encrypted_dir(&self) -> PathBuf {
        self.services.exports_dir.join("encrypted")
    }

    fn refresh_encrypted_status(&self, ui: &AppWindow) {
        let count = list_encrypted_backups(&self.encrypted_dir()).len();
        ui.global::<AppState>()
            .set_encrypted_count(i32::try_from(count).unwrap_or(0));
    }

    /// Writes a passphrase-encrypted snapshot (`.hbk`) into the visible
    /// `encrypted` export folder. The passphrase is never persisted.
    fn create_encrypted_backup(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let passphrase = Zeroizing::new(
            ui.global::<AppState>()
                .get_encrypted_passphrase()
                .to_string(),
        );
        if passphrase.chars().count() < habits_infrastructure::MIN_PASSPHRASE_CHARS {
            fail(
                &ui,
                format!(
                    "Парольная фраза должна быть не короче {} символов",
                    habits_infrastructure::MIN_PASSPHRASE_CHARS
                ),
            );
            return;
        }
        let directory = self.encrypted_dir();
        let stamp = Local::now().format("%Y%m%d-%H%M%S-%3f");
        let mut target = directory.join(format!("habits-backup-{stamp}.{ENCRYPTED_EXTENSION}"));
        // Two exports started within the same millisecond must not overwrite
        // each other: pick the first free suffix.
        let mut suffix = 2_u32;
        while target.exists() {
            target = directory.join(format!(
                "habits-backup-{stamp}-{suffix}.{ENCRYPTED_EXTENSION}"
            ));
            suffix += 1;
        }
        let service = EncryptedBackupService::new(&self.services.db, self.backup_dir());
        match service.export_encrypted(&target, &passphrase) {
            Ok(path) => {
                let byte_count = std::fs::metadata(&path).map_or(0, |meta| meta.len());
                let state = ui.global::<AppState>();
                state.set_encrypted_passphrase("".into());
                state.set_encrypted_status(
                    format!(
                        "Создано: {} ({})",
                        path.display(),
                        format::bytes_ru(byte_count)
                    )
                    .into(),
                );
                toast(&ui, "Зашифрованная копия создана", false);
                self.refresh_encrypted_status(&ui);
            }
            Err(error) => fail(&ui, error.to_string()),
        }
    }

    /// Decrypts and restores the newest `.hbk` file from the `encrypted`
    /// export folder. On a wrong passphrase or a corrupt file the live
    /// database is left untouched.
    fn restore_encrypted_backup(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let passphrase = Zeroizing::new(
            ui.global::<AppState>()
                .get_encrypted_passphrase()
                .to_string(),
        );
        if passphrase.is_empty() {
            fail(&ui, "Введите парольную фразу от зашифрованной копии");
            return;
        }
        let directory = self.encrypted_dir();
        let Some(latest) = list_encrypted_backups(&directory).into_iter().next() else {
            fail(
                &ui,
                format!("В папке {} нет файлов .hbk", directory.display()),
            );
            return;
        };
        let service = EncryptedBackupService::new(&self.services.db, self.backup_dir());
        match service.restore_encrypted(&latest.path, &passphrase) {
            Ok(_) => {
                {
                    let mut internal = self.state.borrow_mut();
                    internal.calendar_data = None;
                    internal.calendar_filter = None;
                    internal.pending_notifications.clear();
                    internal.edit_time_id = None;
                    internal.habit_form_editing = None;
                }
                if let Ok(settings) = self.services.settings.load() {
                    self.state.borrow_mut().settings = settings.clone();
                    apply_appearance(&ui, &settings, self.state.borrow().system_dark);
                    apply_features(&ui, &settings);
                    crate::i18n::set_language(settings.language.as_str());
                    crate::i18n::apply_language(&ui, settings.language.as_str());
                }
                let state = ui.global::<AppState>();
                state.set_encrypted_passphrase("".into());
                state.set_encrypted_status(format!("Восстановлено из {}", latest.id).into());
                self.refresh_settings();
                toast(&ui, "Данные восстановлены из зашифрованной копии", false);
            }
            Err(error) => fail(&ui, error.to_string()),
        }
    }

    fn refresh_health(&self, ui: &AppWindow) {
        let state = ui.global::<AppState>();
        match self.services.db.integrity_check() {
            Ok(report) => {
                let version = self.services.db.schema_version().unwrap_or(0);
                state.set_db_health(
                    if report.ok {
                        format!("База в порядке · схема v{version} · WAL")
                    } else {
                        format!("Проблема с базой: {}", report.messages.join("; "))
                    }
                    .into(),
                );
            }
            Err(error) => state.set_db_health(format!("Проверка не удалась: {error}").into()),
        }
    }

    fn refresh_db_stats(&self, ui: &AppWindow) {
        if let Ok(stats) = self.services.db.stats() {
            ui.global::<AppState>()
                .set_db_stats(database_stats_text(&stats).into());
        }
    }

    fn refresh_backups(&self, ui: &AppWindow) {
        let directory = self.backup_dir();
        let use_case = BackupUseCase::new(Arc::new(SqliteBackupService::new(
            self.services.db.clone(),
            directory,
        )));
        match use_case.list() {
            Ok(items) => {
                let rows: Vec<BackupRow> = items
                    .into_iter()
                    .map(|item| BackupRow {
                        id: item.id.into(),
                        created: format::backup_time(item.created_at).into(),
                        size: format::bytes_ru(item.size_bytes).into(),
                    })
                    .collect();
                ui.global::<AppState>()
                    .set_backups(ModelRc::new(VecModel::from(rows)));
            }
            Err(error) => {
                ui.global::<AppState>()
                    .set_backup_status(format!("Не удалось прочитать копии: {error}").into());
            }
        }
    }

    fn set_week_start(&self, value: i32) {
        let Some(ui) = self.ui() else {
            return;
        };
        let week = if value == 1 {
            DayOfWeek::Sunday
        } else {
            DayOfWeek::Monday
        };
        match self.update_settings(|settings| settings.week_starts_on = week) {
            Ok(settings) => {
                let today = self.today();
                {
                    let mut internal = self.state.borrow_mut();
                    internal.review_week_start = week_start_date(today, settings.week_starts_on);
                    internal.calendar_data = None;
                }
                ui.global::<AppState>().set_settings_week_start(i32::from(
                    settings.week_starts_on == DayOfWeek::Sunday,
                ));
                self.refresh_prefs_fields(&ui, &settings);
                self.refresh_settings_view();
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn toggle_notifications(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let next = !self.state.borrow().settings.notifications_enabled;
        match self.update_settings(|settings| settings.notifications_enabled = next) {
            Ok(settings) => {
                ui.global::<AppState>()
                    .set_settings_notifications(settings.notifications_enabled);
                if settings.notifications_enabled
                    && crate::android_native::is_android()
                    && !crate::android_native::has_notification_permission()
                {
                    crate::android_native::request_notification_permission();
                }
                self.refresh_prefs_fields(&ui, &settings);
                self.refresh_sleep_settings_fields(&ui, &settings);
                self.refresh_today_if_visible(&ui);
                self.sync_native_reminders_if_changed();
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    /// Refreshes Today only while it is the visible screen or preview.
    fn refresh_today_if_visible(&self, ui: &AppWindow) {
        let state = ui.global::<AppState>();
        if state.get_page() == 0 || state.get_home_preview_open() {
            self.refresh_today();
        }
    }

    fn toggle_auto_backup(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let next = !self.state.borrow().settings.auto_backup;
        match self.update_settings(|settings| settings.auto_backup = next) {
            Ok(settings) => ui
                .global::<AppState>()
                .set_settings_auto_backup(settings.auto_backup),
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn toggle_auto_weekly_report(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let next = !self.state.borrow().settings.auto_weekly_report;
        match self.update_settings(|settings| settings.auto_weekly_report = next) {
            Ok(settings) => ui
                .global::<AppState>()
                .set_settings_auto_weekly_report(settings.auto_weekly_report),
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn save_settings(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let state = ui.global::<AppState>();
        let week_starts_on = if state.get_settings_week_start() == 1 {
            DayOfWeek::Sunday
        } else {
            DayOfWeek::Monday
        };
        let reminder_text = state.get_settings_reminder_time().to_string();
        let daily_reminder_time = if reminder_text.trim().is_empty() {
            None
        } else {
            let Ok(time) = NaiveTime::parse_from_str(reminder_text.trim(), "%H:%M") else {
                fail(&ui, "Время напоминания должно быть в формате ЧЧ:ММ");
                return;
            };
            Some(time)
        };
        let backup_text = state.get_settings_backup_dir().to_string();
        let backup_directory = if backup_text.trim().is_empty() {
            None
        } else {
            Some(backup_text.trim().to_owned())
        };
        let Ok(useful_minutes_goal) = state.get_settings_useful_goal().trim().parse::<u32>() else {
            fail(
                &ui,
                "Цель полезного времени — целое число минут от 0 до 1440",
            );
            return;
        };
        if useful_minutes_goal > 24 * 60 {
            fail(&ui, "Цель полезного времени — не больше 1440 минут");
            return;
        }
        let Ok(sleep_hours) = state
            .get_settings_sleep_goal()
            .trim()
            .replace(',', ".")
            .parse::<f64>()
        else {
            fail(&ui, "Цель сна — число часов от 0 до 24, например 8 или 7.5");
            return;
        };
        if !sleep_hours.is_finite() || !(0.0..=24.0).contains(&sleep_hours) {
            fail(&ui, "Цель сна — число часов от 0 до 24, например 8 или 7.5");
            return;
        }

        let parse_u32 = |value: slint::SharedString, name: &str| -> Result<u32, String> {
            value
                .trim()
                .parse::<u32>()
                .map_err(|_| format!("{name}: введите целое число"))
        };
        let weekly_useful_goal_minutes =
            match parse_u32(state.get_settings_weekly_goal(), "Цель недели") {
                Ok(value) if value <= 7 * 24 * 60 => value,
                _ => {
                    fail(&ui, "Цель недели — целое число минут от 0 до 10080");
                    return;
                }
            };
        let wasted_limit_minutes = match parse_u32(state.get_settings_wasted_limit(), "Лимит")
        {
            Ok(value) if value <= 24 * 60 => value,
            _ => {
                fail(&ui, "Лимит бесполезного времени — от 0 до 1440 минут");
                return;
            }
        };
        let productivity_goal = match parse_u32(state.get_settings_productivity_goal(), "Цель")
        {
            Ok(value) if value <= 100 => value,
            _ => {
                fail(&ui, "Цель продуктивности — от 0 до 100");
                return;
            }
        };
        let auto_backup_keep = match parse_u32(state.get_settings_auto_backup_keep(), "Автокопии")
        {
            Ok(value) if (1..=60).contains(&value) => value,
            _ => {
                fail(&ui, "Хранить автокопий: целое число от 1 до 60");
                return;
            }
        };
        let sleep_reminder_text = state.get_settings_sleep_reminder().trim().to_string();
        let sleep_reminder = if sleep_reminder_text.is_empty() {
            None
        } else {
            let Ok(time) = NaiveTime::parse_from_str(&sleep_reminder_text, "%H:%M") else {
                fail(&ui, "Напоминание лечь спать должно быть в формате ЧЧ:ММ");
                return;
            };
            Some(time)
        };
        let pomodoro_minutes = match parse_u32(state.get_settings_pomodoro_minutes(), "Помидор")
        {
            Ok(value) if (5..=120).contains(&value) => value,
            _ => {
                fail(&ui, "Длительность помидора — целое число минут от 5 до 120");
                return;
            }
        };
        let pomodoro_break_minutes = match parse_u32(state.get_settings_pomodoro_break(), "Перерыв")
        {
            Ok(value) if (1..=60).contains(&value) => value,
            _ => {
                fail(&ui, "Перерыв после помидора — целое число минут от 1 до 60");
                return;
            }
        };
        let default_reminder_text = state.get_settings_default_reminder().trim().to_string();
        let default_habit_reminder = if default_reminder_text.is_empty() {
            None
        } else {
            let Ok(time) = NaiveTime::parse_from_str(&default_reminder_text, "%H:%M") else {
                fail(
                    &ui,
                    "Напоминание новых привычек должно быть в формате ЧЧ:ММ или пустым",
                );
                return;
            };
            Some(time)
        };

        let mut settings = self.state.borrow().settings.clone();
        settings.week_starts_on = week_starts_on;
        settings.notifications_enabled = state.get_settings_notifications();
        settings.daily_reminder_time = daily_reminder_time;
        settings.backup_directory = backup_directory;
        settings.useful_minutes_goal = useful_minutes_goal;
        settings.weekly_useful_goal_minutes = weekly_useful_goal_minutes;
        settings.wasted_limit_minutes = wasted_limit_minutes;
        settings.productivity_goal = productivity_goal;
        settings.auto_backup_keep = auto_backup_keep;
        settings.sleep_reminder = sleep_reminder;
        settings.pomodoro_minutes = pomodoro_minutes;
        settings.pomodoro_break_minutes = pomodoro_break_minutes;
        settings.default_habit_reminder = default_habit_reminder;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        {
            settings.sleep_goal_minutes = (sleep_hours * 60.0).round() as u32;
        }

        match self.services.settings.save(&settings) {
            Ok(saved) => {
                let settings = saved;
                let pomodoro_label = format!("Помидор {} мин", settings.pomodoro_minutes);
                {
                    let mut internal = self.state.borrow_mut();
                    internal.settings = settings;
                    internal.calendar_data = None;
                }
                ui.global::<AppState>()
                    .set_pomodoro_label(pomodoro_label.into());
                toast(&ui, "Настройки сохранены", false);
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn create_backup(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let use_case = BackupUseCase::new(Arc::new(SqliteBackupService::new(
            self.services.db.clone(),
            self.backup_dir(),
        )));
        match use_case.create(Some("manual")) {
            Ok(info) => {
                ui.global::<AppState>().set_backup_status(
                    format!("Создано: {}", format::backup_time(info.created_at)).into(),
                );
                toast(&ui, "Резервная копия создана", false);
                self.refresh_backups(&ui);
                self.refresh_db_stats(&ui);
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn restore_backup(&self, id: &str) {
        let Some(ui) = self.ui() else {
            return;
        };
        let state = ui.global::<AppState>();
        if state.get_confirm_restore() != id {
            state.set_confirm_delete_backup("".into());
            state.set_confirm_restore(id.into());
            return;
        }
        state.set_confirm_restore("".into());
        let use_case = BackupUseCase::new(Arc::new(SqliteBackupService::new(
            self.services.db.clone(),
            self.backup_dir(),
        )));
        match use_case.restore(id) {
            Ok(_) => {
                {
                    let mut internal = self.state.borrow_mut();
                    internal.calendar_data = None;
                    internal.calendar_filter = None;
                    internal.pending_notifications.clear();
                    internal.edit_time_id = None;
                    internal.habit_form_editing = None;
                }
                self.refresh_settings();
                ui.global::<AppState>().set_settings_scroll_y(0.0);
                toast(&ui, "Данные восстановлены из копии", false);
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn cancel_restore(&self) {
        if let Some(ui) = self.ui() {
            ui.global::<AppState>().set_confirm_restore("".into());
        }
    }

    fn request_delete_backup(&self, id: &str) {
        if let Some(ui) = self.ui() {
            let state = ui.global::<AppState>();
            state.set_confirm_restore("".into());
            state.set_confirm_delete_backup(id.into());
        }
    }

    fn cancel_delete_backup(&self) {
        if let Some(ui) = self.ui() {
            ui.global::<AppState>().set_confirm_delete_backup("".into());
        }
    }

    fn delete_backup(&self, id: &str) {
        let Some(ui) = self.ui() else {
            return;
        };
        ui.global::<AppState>().set_confirm_delete_backup("".into());
        let use_case = BackupUseCase::new(Arc::new(SqliteBackupService::new(
            self.services.db.clone(),
            self.backup_dir(),
        )));
        match use_case.delete(id) {
            Ok(()) => {
                self.refresh_backups(&ui);
                toast(&ui, "Резервная копия удалена", false);
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn check_database(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        self.refresh_health(&ui);
        let ok = self
            .services
            .db
            .integrity_check()
            .is_ok_and(|report| report.ok);
        if ok {
            toast(&ui, "Проверка завершена: база в порядке", false);
        } else {
            fail(&ui, "Проверка нашла проблемы — подробности в плашке выше");
        }
    }

    fn optimize_database(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let before = self.services.db.stats().map(|stats| stats.size_bytes).ok();
        match self.services.db.optimize() {
            Ok(()) => {
                self.refresh_db_stats(&ui);
                let after = self.services.db.stats().map(|stats| stats.size_bytes).ok();
                let message = match (before, after) {
                    (Some(before), Some(after)) => format!(
                        "База оптимизирована: {} → {}",
                        format::bytes_ru(before),
                        format::bytes_ru(after)
                    ),
                    _ => "База оптимизирована".to_owned(),
                };
                toast(&ui, message, false);
            }
            Err(error) => fail(&ui, format!("Не удалось оптимизировать базу: {error}")),
        }
    }

    /// Imports `habits-import.json` and/or `habits.csv` from
    /// `<exports>/import/` (visible over USB / file manager on Android).
    /// Everything is validated before writing; the summary is shown in a toast
    /// and stored in the Data section.
    pub(super) fn import_data(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let directory = self.services.exports_dir.join("import");
        let json_path = directory.join("habits-import.json");
        let csv_path = directory.join("habits.csv");
        if !json_path.exists() && !csv_path.exists() && crate::android_native::is_android() {
            let _ = std::fs::create_dir_all(&directory);
            crate::android_native::open_import_picker(directory.to_string_lossy().as_ref());
            return;
        }
        let mut parts: Vec<String> = Vec::new();
        let today = self.today();
        // Safety snapshot before any mass import: even a valid import can be
        // rolled back if its result is not what the user expected.
        if json_path.exists() || csv_path.exists() {
            let use_case = BackupUseCase::new(Arc::new(SqliteBackupService::new(
                self.services.db.clone(),
                self.backup_dir(),
            )));
            match use_case.create(Some("pre-import")) {
                Ok(info) => tracing::info!(backup = %info.id, "pre-import safety snapshot created"),
                Err(error) => {
                    fail(
                        &ui,
                        format!(
                            "Не удалось создать страховочную копию перед импортом: {}",
                            error.user_message()
                        ),
                    );
                    return;
                }
            }
        }
        if json_path.exists() {
            let result = read_import_file(&json_path).and_then(|text| {
                habits_application::import_json(&self.services.repos, &text, today)
            });
            match result {
                Ok(summary) => parts.push(format!(
                    "JSON: привычек {}, отметок {}, сна {}, времени {}, дневника {}{}",
                    summary.habits,
                    summary.habit_entries,
                    summary.sleep_records,
                    summary.time_entries,
                    summary.journal_entries,
                    if summary.settings_updated {
                        ", настройки обновлены"
                    } else {
                        ""
                    }
                )),
                Err(error) => {
                    ui.global::<AppState>().set_settings_import_status(
                        format!("JSON не импортирован: {}", error.user_message()).into(),
                    );
                    fail(
                        &ui,
                        format!("Импорт JSON отклонён: {}", error.user_message()),
                    );
                    return;
                }
            }
        }
        if csv_path.exists() {
            let result = read_import_file(&csv_path).and_then(|text| {
                habits_application::import_habits_csv(&self.services.repos, &text, today)
            });
            match result {
                Ok(summary) => parts.push(format!(
                    "CSV: отметок {}, пропущено строк {}",
                    summary.habit_entries, summary.rows_skipped
                )),
                Err(error) => {
                    ui.global::<AppState>().set_settings_import_status(
                        format!("CSV не импортирован: {}", error.user_message()).into(),
                    );
                    fail(
                        &ui,
                        format!("Импорт CSV отклонён: {}", error.user_message()),
                    );
                    return;
                }
            }
        }
        if parts.is_empty() {
            let message = format!(
                "Положите файл habits-import.json или habits.csv в папку {} и повторите.",
                directory.display()
            );
            ui.global::<AppState>()
                .set_settings_import_status(message.clone().into());
            fail(&ui, message);
            return;
        }
        // Reload settings from the imported file if it was updated and apply
        // appearance/features immediately.
        if let Ok(settings) = self.services.settings.load() {
            self.state.borrow_mut().settings = settings.clone();
            apply_appearance(&ui, &settings, self.state.borrow().system_dark);
            apply_features(&ui, &settings);
            crate::i18n::set_language(settings.language.as_str());
            crate::i18n::apply_language(&ui, settings.language.as_str());
        }
        let message = format!("Импорт завершён · {}", parts.join(" · "));
        ui.global::<AppState>()
            .set_settings_import_status(message.clone().into());
        self.refresh_settings();
        toast(&ui, message, false);
    }

    /// Writes a diagnostic report without any personal records.
    fn export_diagnostics(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let settings = self.state.borrow().settings.clone();
        let stats = match self.services.db.stats() {
            Ok(stats) => stats,
            Err(error) => {
                fail(&ui, format!("Ошибка базы данных: {error}"));
                return;
            }
        };
        let integrity = self.services.db.integrity_check().ok();
        let input = habits_application::DiagnosticsInput {
            generated_at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            app_version: env!("CARGO_PKG_VERSION").to_owned(),
            os: std::env::consts::OS.to_owned(),
            arch: std::env::consts::ARCH.to_owned(),
            schema_version: stats.schema_version,
            db_size_bytes: stats.size_bytes,
            counts: habits_application::DiagnosticsCounts {
                habits: stats.habits,
                archived_habits: stats.archived_habits,
                habit_entries: stats.habit_entries,
                sleep_records: stats.sleep_records,
                time_entries: stats.time_entries,
                journal_entries: stats.journal_entries,
                notifications: stats.notifications,
            },
            integrity_ok: integrity.as_ref().is_some_and(|report| report.ok),
            integrity_messages: integrity.map(|report| report.messages).unwrap_or_default(),
            language: settings.language.as_str().to_owned(),
            theme: settings.theme.clone(),
            font_scale: settings.font_scale,
            compact_cards: settings.compact_cards,
            animations: settings.animations,
            today_blocks: settings.normalized_today_blocks(),
        };
        let text = habits_application::render_diagnostics(&input);
        let directory = self.services.exports_dir.join("diagnostics");
        let path = directory.join(format!(
            "habits-diagnostics-{}.txt",
            Local::now().format("%Y-%m-%d-%H%M%S")
        ));
        match std::fs::create_dir_all(&directory).and_then(|()| std::fs::write(&path, text)) {
            Ok(()) => toast(
                &ui,
                format!(
                    "Диагностический отчёт сохранён (без личных записей): {}",
                    path.display()
                ),
                false,
            ),
            Err(error) => fail(&ui, format!("Не удалось сохранить отчёт: {error}")),
        }
    }

    fn export_all_data(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let reads = self.services.repos.reads();
        let settings = self.state.borrow().settings.clone();
        let today = self.today();
        let text = match export_json(&reads, &settings, today) {
            Ok(text) => text,
            Err(error) => {
                fail(&ui, error.user_message());
                return;
            }
        };
        let directory = self.services.exports_dir.join("exports");
        let path = directory.join(format!(
            "habits-export-{}.json",
            Local::now().format("%Y-%m-%d-%H%M%S")
        ));
        let written =
            std::fs::create_dir_all(&directory).and_then(|()| std::fs::write(&path, text));
        match written {
            Ok(()) => {
                if let Some(name) = path.file_name().and_then(|value| value.to_str()) {
                    crate::android_native::save_export_file(path.to_string_lossy().as_ref(), name);
                }
                toast(
                    &ui,
                    format!("Данные экспортированы: {}", path.display()),
                    false,
                );
            }
            Err(error) => fail(&ui, format!("Не удалось сохранить экспорт: {error}")),
        }
    }

    fn share_latest_export(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let mut newest: Option<(std::time::SystemTime, PathBuf)> = None;
        for dir in [
            self.services.exports_dir.clone(),
            self.services.exports_dir.join("exports"),
            self.services.exports_dir.join("reports"),
            self.services.exports_dir.join("encrypted"),
        ] {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_file() {
                    continue;
                }
                let Ok(modified) = entry.metadata().and_then(|meta| meta.modified()) else {
                    continue;
                };
                if newest.as_ref().is_none_or(|(time, _)| modified > *time) {
                    newest = Some((modified, path));
                }
            }
        }
        let Some((_, path)) = newest else {
            fail(
                &ui,
                "Пока нет файлов экспорта или копий — сначала создайте экспорт.",
            );
            return;
        };
        let ext = path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("")
            .to_lowercase();
        let mime = match ext.as_str() {
            "json" => "application/json",
            "csv" => "text/csv",
            "ics" => "text/calendar",
            "md" => "text/markdown",
            "txt" => "text/plain",
            "png" => "image/png",
            "pdf" => "application/pdf",
            _ => "application/octet-stream",
        };
        let title = path
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("Habits");
        crate::android_native::share_file(path.to_string_lossy().as_ref(), mime, title);
        if !crate::android_native::is_android() {
            toast(&ui, format!("Файл для отправки: {}", path.display()), false);
        }
    }

    fn open_data_folder(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        match open_folder(&self.services.data_dir) {
            Ok(()) => {
                // Android has no file-manager intent for an app-private folder:
                // show where the data lives instead.
                #[cfg(target_os = "android")]
                toast(
                    &ui,
                    format!("Данные приложения: {}", self.services.data_dir.display()),
                    false,
                );
                #[cfg(not(target_os = "android"))]
                let _ = &ui;
            }
            Err(error) => fail(&ui, format!("Не удалось открыть папку: {error}")),
        }
    }

    fn open_backups_folder(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let directory = self.backup_dir();
        match open_folder(&directory) {
            Ok(()) => {
                #[cfg(target_os = "android")]
                toast(
                    &ui,
                    format!("Резервные копии: {}", directory.display()),
                    false,
                );
                #[cfg(not(target_os = "android"))]
                let _ = &ui;
            }
            Err(error) => fail(&ui, format!("Не удалось открыть папку копий: {error}")),
        }
    }

    fn set_font_scale(&self, percent: i32) {
        let Some(ui) = self.ui() else {
            return;
        };
        let Ok(percent) = u32::try_from(percent) else {
            return;
        };
        if !(85..=115).contains(&percent) {
            return;
        }
        match self.update_settings(|settings| settings.font_scale = percent) {
            Ok(settings) => {
                apply_font_scale(&ui, settings.font_scale);
                ui.global::<AppState>()
                    .set_settings_font_scale(i32::try_from(settings.font_scale).unwrap_or(100));
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn set_language(&self, index: i32) {
        let Some(ui) = self.ui() else {
            return;
        };
        let language = match index {
            1 => habits_domain::settings::Language::Hy,
            2 => habits_domain::settings::Language::En,
            _ => habits_domain::settings::Language::Ru,
        };
        match self.update_settings(|settings| settings.language = language) {
            Ok(settings) => {
                crate::i18n::set_language(settings.language.as_str());
                crate::i18n::apply_language(&ui, settings.language.as_str());
                let state = ui.global::<AppState>();
                state.set_settings_language(match settings.language {
                    habits_domain::settings::Language::Hy => 1,
                    habits_domain::settings::Language::En => 2,
                    habits_domain::settings::Language::Ru => 0,
                });
                let page = state.get_page();
                self.show_page(page);
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn set_start_page(&self, page: i32) {
        let Some(ui) = self.ui() else {
            return;
        };
        let page = page.clamp(-1, 7);
        match self.update_settings(|settings| settings.start_page = page) {
            Ok(settings) => {
                ui.global::<AppState>()
                    .set_settings_start_page(settings.start_page);
                if page >= 0 && !settings.page_enabled(page) {
                    toast(
                        &ui,
                        "Этот раздел отключён в функциях — при запуске откроется «Сегодня»",
                        false,
                    );
                }
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn toggle_feature(&self, index: i32) {
        let Some(ui) = self.ui() else {
            return;
        };
        let Ok(index) = usize::try_from(index) else {
            return;
        };
        let Some(current) = feature_value(&self.state.borrow().settings.features, index) else {
            return;
        };
        match self.update_settings(|settings| {
            set_feature_value(&mut settings.features, index, !current);
            if !settings.features.pomodoro {
                settings.pomodoro = false;
            }
        }) {
            Ok(settings) => {
                apply_features(&ui, &settings);
                apply_appearance(&ui, &settings, self.state.borrow().system_dark);
                {
                    let state = ui.global::<AppState>();
                    state.set_pomodoro_enabled(settings.pomodoro && settings.features.pomodoro);
                }
                self.refresh_prefs_fields(&ui, &settings);
                self.refresh_sleep_settings_fields(&ui, &settings);
                self.refresh_settings_view();
                refresh_today_or_layout(self, &ui, &settings);
                if ui.global::<AppState>().get_page() == 4 {
                    self.refresh_insights();
                }
                self.refresh_notifications_now(&ui);
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn request_reset_settings(&self) {
        if let Some(ui) = self.ui() {
            ui.global::<AppState>().set_confirm_reset_settings(true);
        }
    }

    fn cancel_reset_settings(&self) {
        if let Some(ui) = self.ui() {
            ui.global::<AppState>().set_confirm_reset_settings(false);
        }
    }

    fn confirm_reset_settings(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let previous = self.state.borrow().settings.clone();
        // User data stored inside settings survives a preference reset.
        let defaults = AppSettings {
            onboarding_done: true,
            active_timer: previous.active_timer.clone(),
            weekly_reviews: previous.weekly_reviews.clone(),
            last_page: 0,
            ..AppSettings::default()
        };
        if previous.autostart && !defaults.autostart {
            let _ = set_windows_autostart(false);
        }
        if let Err(error) = self.services.settings.save(&defaults) {
            fail(&ui, error.user_message());
            return;
        }
        {
            let today = self.today();
            let mut internal = self.state.borrow_mut();
            internal.settings = defaults.clone();
            internal.insights_period = defaults.insights_period;
            internal.review_week_start = week_start_date(today, defaults.week_starts_on);
            internal.calendar_data = None;
            internal.calendar_filter = None;
            "Все".clone_into(&mut internal.habit_category_filter);
            "Все".clone_into(&mut internal.insight_category_filter);
            internal.journal_tag_filter.clear();
        }
        apply_features(&ui, &defaults);
        apply_appearance(&ui, &defaults, self.state.borrow().system_dark);
        crate::i18n::set_language(defaults.language.as_str());
        crate::i18n::apply_language(&ui, defaults.language.as_str());
        self.refresh_settings();
        ui.global::<AppState>().set_settings_scroll_y(0.0);
        refresh_today_or_layout(self, &ui, &defaults);
        toast(&ui, "Настройки сброшены", false);
    }

    // ---- settings hub: search, categories, pinning, resets ----------------

    /// Recomputes which settings sections are visible for the current search
    /// query, category chip and Essential/Advanced layer, plus pin flags.
    fn refresh_settings_view(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let state = ui.global::<AppState>();
        let (query, category) = {
            let internal = self.state.borrow();
            (
                internal.settings_query.trim().to_lowercase(),
                internal.settings_category.clone(),
            )
        };
        let settings = self.state.borrow().settings.clone();
        let advanced = settings.settings_advanced;
        let states = settings_section_states(
            query.as_str(),
            category.as_str(),
            advanced,
            &settings.pinned_sections,
        );
        let any_visible = states.iter().any(|(_, visible, _)| *visible);
        for (id, visible, pinned) in &states {
            match *id {
                "home" => {
                    state.set_settings_show_home(*visible);
                    state.set_settings_pin_home(*pinned);
                }
                "appearance" => {
                    state.set_settings_show_appearance(*visible);
                    state.set_settings_pin_appearance(*pinned);
                }
                "sleep" => {
                    state.set_settings_show_sleep(*visible);
                    state.set_settings_pin_sleep(*pinned);
                }
                "analytics" => {
                    state.set_settings_show_analytics(*visible);
                    state.set_settings_pin_analytics(*pinned);
                }
                "notifications" => {
                    state.set_settings_show_notifications(*visible);
                    state.set_settings_pin_notifications(*pinned);
                }
                "general" => {
                    state.set_settings_show_general(*visible);
                    state.set_settings_pin_general(*pinned);
                }
                "goals" => {
                    state.set_settings_show_goals(*visible);
                    state.set_settings_pin_goals(*pinned);
                }
                "features" => {
                    state.set_settings_show_features(*visible);
                    state.set_settings_pin_features(*pinned);
                }
                "data" => {
                    state.set_settings_show_data(*visible);
                    state.set_settings_pin_data(*pinned);
                }
                _ => {
                    state.set_settings_show_help(*visible);
                    state.set_settings_pin_help(*pinned);
                }
            }
        }
        // The hub (list of sections) is shown only when nothing is searched
        // and "Все разделы" is selected; otherwise only matching sections show.
        let hub = category == "all" && query.is_empty();
        state.set_settings_hub_visible(hub);
        state.set_settings_favorites_visible(states.iter().any(|(_, _, pinned)| *pinned));
        state.set_settings_show_interface(false);
        state.set_settings_show_reminders(false);
        state.set_settings_pin_interface(false);
        state.set_settings_pin_reminders(false);
        state.set_settings_search_empty(!any_visible && !hub);
        state.set_settings_advanced(advanced);
    }

    fn run_settings_search(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let query = ui.global::<AppState>().get_settings_query().to_string();
        self.state.borrow_mut().settings_query = query;
        self.refresh_settings_view();
        ui.global::<AppState>().set_settings_scroll_y(0.0);
    }

    fn set_settings_category(&self, category: &str) {
        let Some(ui) = self.ui() else {
            return;
        };
        let valid = [
            "all",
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
        if !valid.contains(&category) {
            return;
        }
        category.clone_into(&mut self.state.borrow_mut().settings_category);
        let state = ui.global::<AppState>();
        state.set_settings_category(category.into());
        // Choosing a section clears an active search so the section is shown.
        if !state.get_settings_query().is_empty() {
            state.set_settings_query("".into());
            self.state.borrow_mut().settings_query.clear();
        }
        self.refresh_settings_view();
        state.set_settings_scroll_y(0.0);
    }

    fn toggle_settings_advanced(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let current = self.state.borrow().settings.settings_advanced;
        match self.update_settings(|settings| settings.settings_advanced = !current) {
            Ok(settings) => {
                let category = self.state.borrow().settings_category.clone();
                let advanced_only = SETTINGS_SECTIONS
                    .iter()
                    .any(|(id, only_advanced, _)| *id == category && *only_advanced);
                if advanced_only && !settings.settings_advanced {
                    self.set_settings_category("all");
                } else {
                    self.refresh_settings_view();
                }
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn toggle_settings_pin(&self, id: &str) {
        let Some(ui) = self.ui() else {
            return;
        };
        if !PINNED_SECTIONS.contains(&id) {
            return;
        }
        let pinned_now = self
            .state
            .borrow()
            .settings
            .pinned_sections
            .iter()
            .any(|pinned| pinned == id);
        let section = id.to_owned();
        match self.update_settings(|settings| {
            if pinned_now {
                settings.pinned_sections.retain(|pinned| pinned != &section);
            } else if !settings
                .pinned_sections
                .iter()
                .any(|pinned| pinned == &section)
            {
                settings.pinned_sections.push(section.clone());
            }
        }) {
            Ok(settings) => {
                self.refresh_prefs_fields(&ui, &settings);
                self.refresh_settings_view();
                toast(
                    &ui,
                    crate::i18n::tr(if pinned_now {
                        "Раздел убран из избранного"
                    } else {
                        "Раздел закреплён в избранном"
                    }),
                    false,
                );
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    /// Resets only the settings that belong to one section to their defaults;
    /// habits, sleep records, journal, backups and every other section stay
    /// untouched.
    fn reset_settings_section(&self, id: &str) {
        let Some(ui) = self.ui() else {
            return;
        };
        if !PINNED_SECTIONS.contains(&id) {
            return;
        }
        let defaults = AppSettings::default();
        let previous = self.state.borrow().settings.clone();
        let result = self.update_settings(|settings| match id {
            "home" => settings.home_cards.clone_from(&defaults.home_cards),
            "appearance" => {
                settings.theme.clone_from(&defaults.theme);
                settings.palette.clone_from(&defaults.palette);
                settings.accent.clone_from(&defaults.accent);
                settings.custom_colors = defaults.custom_colors.clone();
                settings.radius_px = defaults.radius_px;
                settings.density = defaults.density;
                settings.ui_size = defaults.ui_size;
                settings.icon_style = defaults.icon_style;
                settings.energy_saving = defaults.energy_saving;
                settings.font_scale = defaults.font_scale;
                settings.language = defaults.language;
                settings.animations = defaults.animations;
            }
            "sleep" => {
                settings.sleep = defaults.sleep.clone();
                settings.sleep_goal_minutes = defaults.sleep_goal_minutes;
            }
            "analytics" => {
                settings
                    .analytics_blocks
                    .clone_from(&defaults.analytics_blocks);
                settings.insights_period = defaults.insights_period;
                settings.chart_count = defaults.chart_count;
                settings.chart_metrics.clone_from(&defaults.chart_metrics);
            }
            "notifications" => {
                settings.notifications_enabled = defaults.notifications_enabled;
                settings.notifications = defaults.notifications.clone();
                settings.daily_reminder_time = defaults.daily_reminder_time;
                settings.sleep_reminder = defaults.sleep_reminder;
            }
            "general" => {
                settings.time_format = defaults.time_format;
                settings.date_format = defaults.date_format;
                settings.timezone_offset_minutes = defaults.timezone_offset_minutes;
                settings.week_starts_on = defaults.week_starts_on;
                settings.start_page = defaults.start_page;
                settings.hide_completed_today = defaults.hide_completed_today;
                settings.compact_cards = defaults.compact_cards;
                settings.auto_refresh_stats = defaults.auto_refresh_stats;
            }
            "goals" => {
                settings.useful_minutes_goal = defaults.useful_minutes_goal;
                settings.sleep_goal_minutes = defaults.sleep_goal_minutes;
                settings.weekly_useful_goal_minutes = defaults.weekly_useful_goal_minutes;
                settings.wasted_limit_minutes = defaults.wasted_limit_minutes;
                settings.productivity_goal = defaults.productivity_goal;
                settings.pomodoro_minutes = defaults.pomodoro_minutes;
                settings.pomodoro_break_minutes = defaults.pomodoro_break_minutes;
                settings.default_habit_reminder = defaults.default_habit_reminder;
            }
            "features" => settings.features = defaults.features.clone(),
            "data" => {
                settings.auto_backup = defaults.auto_backup;
                settings.auto_weekly_report = defaults.auto_weekly_report;
                settings.auto_backup_keep = defaults.auto_backup_keep;
                settings
                    .backup_directory
                    .clone_from(&defaults.backup_directory);
            }
            _ => {}
        });
        match result {
            Ok(settings) => {
                let today = self.today();
                {
                    let mut internal = self.state.borrow_mut();
                    internal.insights_period = settings.insights_period;
                    internal.review_week_start = week_start_date(today, settings.week_starts_on);
                    internal.calendar_data = None;
                }
                apply_features(&ui, &settings);
                apply_appearance(&ui, &settings, self.state.borrow().system_dark);
                if settings.language != previous.language {
                    crate::i18n::set_language(settings.language.as_str());
                    crate::i18n::apply_language(&ui, settings.language.as_str());
                }
                self.refresh_settings();
                refresh_today_or_layout(self, &ui, &settings);
                if ui.global::<AppState>().get_page() == 4 {
                    self.refresh_insights();
                }
                toast(&ui, crate::i18n::tr("Настройки раздела сброшены"), false);
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn replay_onboarding(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        if let Err(error) = self.update_settings(|settings| settings.onboarding_done = false) {
            fail(&ui, error.user_message());
            return;
        }
        self.show_onboarding();
    }

    fn toggle_autostart(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let next = !self.state.borrow().settings.autostart;
        if let Err(message) = set_windows_autostart(next) {
            fail(&ui, format!("Не удалось изменить автозапуск: {message}"));
            return;
        }
        match self.update_settings(|settings| settings.autostart = next) {
            Ok(settings) => {
                ui.global::<AppState>()
                    .set_settings_autostart(settings.autostart);
                toast(
                    &ui,
                    if settings.autostart {
                        "Автозапуск с Windows включён"
                    } else {
                        "Автозапуск с Windows выключен"
                    },
                    false,
                );
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn export_csv_bundle(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let reads = self.services.repos.reads();
        let today = self.today();
        let directory = self.services.exports_dir.join("exports");
        let written = (|| -> Result<(), String> {
            let habits = render_habits_csv(&reads, today).map_err(|error| error.user_message())?;
            let time = render_time_csv(&reads, today).map_err(|error| error.user_message())?;
            let sleep = render_sleep_csv(&reads, today).map_err(|error| error.user_message())?;
            std::fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
            for (name, content) in [
                (format!("habits-{today}.csv"), habits),
                (format!("time-{today}.csv"), time),
                (format!("sleep-{today}.csv"), sleep),
            ] {
                std::fs::write(directory.join(name), content).map_err(|error| error.to_string())?;
            }
            Ok(())
        })();
        match written {
            Ok(()) => toast(
                &ui,
                format!("CSV сохранены (3 файла): {}", directory.display()),
                false,
            ),
            Err(message) => fail(&ui, format!("Не удалось сохранить CSV: {message}")),
        }
    }

    fn export_ics(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let habits = match self.services.habits.list_habits(false) {
            Ok(habits) => habits,
            Err(error) => {
                fail(&ui, error.user_message());
                return;
            }
        };
        if habits.is_empty() {
            fail(&ui, "Нет активных привычек для экспорта в календарь");
            return;
        }
        let today = self.today();
        let ics = habits_ics(&habits, today);
        let directory = self.services.exports_dir.join("exports");
        let path = directory.join(format!("habits-{today}.ics"));
        let written = std::fs::create_dir_all(&directory).and_then(|()| std::fs::write(&path, ics));
        match written {
            Ok(()) => toast(
                &ui,
                format!("Календарь .ics сохранён: {}", path.display()),
                false,
            ),
            Err(error) => fail(&ui, format!("Не удалось сохранить .ics: {error}")),
        }
    }
}

/// Reads an import file with a hard size limit so a huge or non-UTF-8 file in
/// the import folder can never exhaust memory or panic the app.
fn read_import_file(path: &Path) -> Result<String, habits_application::AppError> {
    use habits_application::AppError;
    use std::io::Read as _;
    let metadata = std::fs::metadata(path).map_err(|error| AppError::Report(error.to_string()))?;
    if metadata.len() > MAX_IMPORT_BYTES as u64 {
        return Err(AppError::invalid(format!(
            "Файл {} слишком большой: максимум {} МБ.",
            path.display(),
            MAX_IMPORT_BYTES / (1024 * 1024)
        )));
    }
    // Read at most one byte over the limit, even if the file grew (or the
    // metadata lied) after the check above, so memory stays bounded.
    let file = std::fs::File::open(path).map_err(|error| AppError::Report(error.to_string()))?;
    let mut bytes = Vec::new();
    file.take((MAX_IMPORT_BYTES as u64) + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| AppError::Report(error.to_string()))?;
    if bytes.len() > MAX_IMPORT_BYTES {
        return Err(AppError::invalid("Файл импорта слишком большой."));
    }
    String::from_utf8(bytes).map_err(|_| AppError::invalid("Файл импорта не в кодировке UTF-8."))
}

/// Adds or removes the HKCU Run entry for the current executable.
fn set_windows_autostart(enable: bool) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let exe = std::env::current_exe().map_err(|error| error.to_string())?;
        let mut command = std::process::Command::new("reg");
        if enable {
            command.args([
                "add",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                "/v",
                "Habits",
                "/t",
                "REG_SZ",
                "/d",
                &format!("\"{}\"", exe.display()),
                "/f",
            ]);
        } else {
            command.args([
                "delete",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                "/v",
                "Habits",
                "/f",
            ]);
        }
        let status = command
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map_err(|error| error.to_string())?;
        if status.success() || !enable {
            Ok(())
        } else {
            Err("reg.exe завершился с ошибкой".to_owned())
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = enable;
        Ok(())
    }
}

fn database_stats_text(stats: &DatabaseStats) -> String {
    format!(
        "Файл {} · привычек {} · отметок {} · дневник {} · время {} · сон {}",
        format::bytes_ru(stats.size_bytes),
        stats.habits,
        stats.habit_entries,
        stats.journal_entries,
        stats.time_entries,
        stats.sleep_records
    )
}

/// Pure visibility computation of the Settings hub. For every section in
/// [`SETTINGS_SECTIONS`] order returns `(id, visible, pinned)`:
/// - the Essential layer hides sections marked advanced-only;
/// - the category chip restricts to one section (`"all"` shows everything);
/// - the search query must match the section's keyword blob (case-insensitive);
/// - `pinned` only marks the star, it never hides anything.
fn settings_section_states(
    query: &str,
    category: &str,
    advanced: bool,
    pinned: &[String],
) -> Vec<(&'static str, bool, bool)> {
    let query = query.trim().to_lowercase();
    SETTINGS_SECTIONS
        .iter()
        .map(|(id, advanced_only, keywords)| {
            let layer_ok = !advanced_only || advanced;
            let category_ok = category == "all" || category == *id;
            let text_ok = query.is_empty() || keywords.contains(query.as_str());
            let is_pinned = pinned.iter().any(|item| item == id);
            (*id, layer_ok && category_ok && text_ok, is_pinned)
        })
        .collect()
}

/// Settings sections for search, category chips and pinning:
/// `(id, advanced-only, lowercase search keywords in RU / EN / HY)`.
const SETTINGS_SECTIONS: [(&str, bool, &str); 10] = [
    (
        "home",
        false,
        "главный экран сегодня карточки элементы порядок виджеты статистика календарь напоминания сон прогресс home today screen cards elements order widgets layout preview предпросмотр",
    ),
    (
        "appearance",
        false,
        "тема оформление цвет цвета акцент палитра шрифт размер скругление плотность иконки стиль свои цвета светлая тёмная системная минимал полночь океан лес лаванда песок монохром энергосбережение анимации theme appearance colour color accent palette font size language light dark system custom radius density icons minimal midnight ocean forest lavender sand monochrome",
    ),
    (
        "sleep",
        false,
        "сон сонный сонный расписание отбой подъём пробуждение дневной сон дневного сна несколько периодов параметры качество регулярность история записей sleep nap bedtime wake schedule history periods quality",
    ),
    (
        "analytics",
        false,
        "аналитика анализ статистика показатели блоки графики отчёты период сравнение серии пропущенные успешные регулярность analytics stats blocks charts period compare",
    ),
    (
        "notifications",
        false,
        "уведомления напоминания правило время дни частота привычки сон пробуждение цели отчёты прогресс notifications reminders rule days frequency",
    ),
    (
        "general",
        false,
        "дополнительно общие формат времени даты часовой пояс неделя язык начало страница вибрация звук тактильная автообновление статистики energy general time date format timezone week start page language",
    ),
    (
        "goals",
        false,
        "цели лимиты полезное время сон неделя бесполезное продуктивность помидор таймер goals limits useful sleep week wasted productivity pomodoro timer",
    ),
    (
        "features",
        true,
        "функции модули возможности включить выключить достижения поиск календарь дневник анализ обзор features modules switches",
    ),
    (
        "data",
        true,
        "данные копии резервные копии база экспорт csv ics json проверка оптимизация backup database data export restore encrypted encryption hbk passphrase weekly report шифрование пароль отчёт недели",
    ),
    (
        "help",
        true,
        "помощь сброс онбординг приложение версия справка help reset onboarding about version",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn visible(states: &[(&'static str, bool, bool)]) -> Vec<&'static str> {
        states
            .iter()
            .filter(|(_, visible, _)| *visible)
            .map(|(id, _, _)| *id)
            .collect()
    }

    #[test]
    fn essential_layer_hides_advanced_sections() {
        let states = settings_section_states("", "all", false, &["appearance".to_owned()]);
        assert_eq!(
            visible(&states),
            vec![
                "home",
                "appearance",
                "sleep",
                "analytics",
                "notifications",
                "general",
                "goals"
            ]
        );
        assert!(states[1].2, "appearance is pinned");
        let all = settings_section_states("", "all", true, &[]);
        assert_eq!(all.len(), 10);
        assert!(all.iter().all(|(_, visible, _)| *visible));
    }

    #[test]
    fn search_matches_russian_and_english_keywords() {
        let accent = settings_section_states("Акцент", "all", true, &[]);
        assert_eq!(visible(&accent), vec!["appearance"]);
        let backup = settings_section_states("backup", "all", false, &[]);
        let backup_visible = visible(&backup);
        assert_eq!(
            backup_visible,
            Vec::<&str>::new(),
            "data section needs the advanced layer"
        );
        let backup_advanced = settings_section_states("backup", "all", true, &[]);
        assert_eq!(visible(&backup_advanced), vec!["data"]);
        for query in ["шифрован", "hbk", "encrypted", "weekly"] {
            let found = settings_section_states(query, "all", true, &[]);
            assert_eq!(visible(&found), vec!["data"], "query {query}");
        }
        // "отчёт" is discoverable from both weekly report blocks (data + notifications).
        let report = settings_section_states("отчёт", "all", true, &[]);
        assert!(visible(&report).contains(&"data"));
        assert!(visible(&report).contains(&"notifications"));
        let sleep = settings_section_states("дневной сон", "all", false, &[]);
        assert!(visible(&sleep).contains(&"sleep"));
        let home = settings_section_states("карточки", "all", false, &[]);
        assert_eq!(visible(&home), vec!["home"]);
        let nothing = settings_section_states("zzzz-no-match", "all", true, &[]);
        let nothing_visible = visible(&nothing);
        assert_eq!(nothing_visible, Vec::<&str>::new());
    }

    #[test]
    fn category_chip_restricts_to_one_section() {
        let notifications = settings_section_states("", "notifications", false, &[]);
        assert_eq!(visible(&notifications), vec!["notifications"]);
        let sleep = settings_section_states("", "sleep", false, &[]);
        assert_eq!(visible(&sleep), vec!["sleep"]);
        let unknown = settings_section_states("", "nope", true, &[]);
        assert_eq!(visible(&unknown), Vec::<&str>::new());
        // Advanced-only categories stay hidden until the layer is unfolded.
        let data = settings_section_states("", "data", false, &[]);
        assert_eq!(visible(&data), Vec::<&str>::new());
    }

    #[test]
    fn unknown_pinned_ids_are_ignored() {
        let pinned = vec!["appearance".to_owned(), "legacy-id".to_owned()];
        let states = settings_section_states("", "all", false, &pinned);
        let pinned_ids: Vec<&str> = states
            .iter()
            .filter(|(_, _, p)| *p)
            .map(|(id, _, _)| *id)
            .collect();
        assert_eq!(pinned_ids, vec!["appearance"]);
    }

    #[test]
    fn import_reader_guards_size_and_encoding() {
        let dir = tempfile::tempdir().unwrap();
        let ok = dir.path().join("ok.json");
        std::fs::write(&ok, "{\"format\":\"habits-export\"}").unwrap();
        assert_eq!(
            read_import_file(&ok).unwrap(),
            "{\"format\":\"habits-export\"}"
        );

        let binary = dir.path().join("binary.json");
        std::fs::write(&binary, [0xff, 0xfe, 0x00, 0x80]).unwrap();
        let error = read_import_file(&binary).unwrap_err();
        assert!(error.user_message().contains("UTF-8"));

        let huge = dir.path().join("huge.json");
        let file = std::fs::File::create(&huge).unwrap();
        file.set_len(MAX_IMPORT_BYTES as u64 + 1).unwrap();
        drop(file);
        let error = read_import_file(&huge).unwrap_err();
        assert!(error.user_message().contains("большой"));

        assert!(read_import_file(&dir.path().join("missing.json")).is_err());
    }
}
