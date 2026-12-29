//! Personalization controls: appearance (theme, palette, custom colours,
//! radius, density, icon style), general formats/time zone, and notification
//! rules. Every handler persists immediately and re-applies the visual theme.

use std::rc::Rc;

use habits_domain::palette::{self, is_hex_color};
use habits_domain::settings::{
    ACCENTS, AppSettings, DateFormat, InteractionDensity, Language, NotificationFrequency,
    NotificationRule, PALETTES, THEMES, TimeFormat, UiSize,
};
use slint::{ComponentHandle as _, ModelRc, VecModel};

use super::{AppController, apply_appearance, fail, toast};
use crate::format;
use crate::{Actions, AppState, AppWindow, NotificationRuleRow};

/// Notification categories in UI order: `(label, hint, has_time)`.
pub(super) const NOTIFICATION_META: [(&str, &str, bool); 7] = [
    (
        "Напоминания о привычках",
        "Время привычки или общее время категории. Срабатывают, если привычка ещё не отмечена.",
        true,
    ),
    (
        "Напоминания о сне",
        "Вечернее напоминание перед сном. Работает только при включённом учёте сна.",
        true,
    ),
    (
        "Напоминания о пробуждении",
        "Утреннее напоминание записать сон. Работает только при включённом учёте сна.",
        true,
    ),
    (
        "Невыполненные привычки",
        "Одно напоминание, если к этому времени остались открытые привычки.",
        true,
    ),
    (
        "Достижение целей",
        "Когда все дневные цели выполнены. Время не нужно — срабатывает по событию.",
        false,
    ),
    (
        "Еженедельные отчёты",
        "Итоги недели. Работает только при включённом разделе «Обзор».",
        true,
    ),
    (
        "Уведомления о прогрессе",
        "Периодическая сводка прогресса. Работает только при включённом разделе «Анализ».",
        true,
    ),
];

/// Quick colour swatches offered in the custom-colours editor.
const ACCENT_SWATCHES: [&str; 6] = [
    "#C0491F", "#2447E0", "#2F6F4F", "#7A3E8F", "#0E7490", "#B4532A",
];
const SECONDARY_SWATCHES: [&str; 6] = [
    "#3D5A80", "#0E7490", "#7A3E8F", "#2F6F4F", "#8A5A12", "#B3265A",
];

/// Whether a notification category can fire with the current feature switches.
pub(super) fn notification_rule_available(index: usize, settings: &AppSettings) -> bool {
    match index {
        1 | 2 => settings.features.sleep,
        5 => settings.features.review,
        6 => settings.features.insights,
        _ => index < 7,
    }
}

/// Human label of a fixed UTC offset (`None` = device time zone).
pub(super) fn timezone_label(offset_minutes: Option<i32>) -> String {
    let Some(minutes) = offset_minutes else {
        return "Системный".to_owned();
    };
    let sign = if minutes < 0 { '−' } else { '+' };
    let abs = minutes.abs();
    format!("UTC{sign}{:02}:{:02}", abs / 60, abs % 60)
}

impl AppController {
    pub(super) fn bind_prefs(self: &Rc<Self>, actions: &Actions) {
        {
            let this = Rc::clone(self);
            actions.on_system_theme_changed(move |dark| this.system_theme_changed(dark));
        }
        {
            let this = Rc::clone(self);
            actions.on_set_theme_mode(move |mode| this.set_theme_mode(mode));
        }
        {
            let this = Rc::clone(self);
            actions.on_set_palette(move |index| this.set_palette(index));
        }
        {
            let this = Rc::clone(self);
            actions.on_set_accent_index(move |index| this.set_accent_index(index));
        }
        {
            let this = Rc::clone(self);
            actions.on_pick_custom_color(move |field, color| {
                this.pick_custom_color(field, color);
            });
        }
        {
            let this = Rc::clone(self);
            actions.on_open_notifications_category(move || {
                this.open_settings_category("notifications");
            });
        }
        {
            let this = Rc::clone(self);
            actions.on_set_radius_slider(move |value| this.set_radius(value));
        }
        {
            let this = Rc::clone(self);
            actions.on_set_radius(move |value| this.set_radius(value));
        }
        {
            let this = Rc::clone(self);
            actions.on_set_density(move |value| this.set_density(value));
        }
        {
            let this = Rc::clone(self);
            actions.on_set_ui_size(move |value| this.set_ui_size(value));
        }
        {
            let this = Rc::clone(self);
            actions.on_set_icon_style(move |value| this.set_icon_style(value));
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_animations(move || this.toggle_animations());
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_energy_saving(move || this.toggle_energy_saving());
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_custom_colors(move || this.toggle_custom_colors());
        }
        {
            let this = Rc::clone(self);
            actions.on_apply_custom_colors(move || this.apply_custom_colors());
        }
        {
            let this = Rc::clone(self);
            actions.on_reset_custom_colors(move || this.reset_custom_colors());
        }
        {
            let this = Rc::clone(self);
            actions.on_set_time_format(move |value| this.set_time_format(value));
        }
        {
            let this = Rc::clone(self);
            actions.on_set_date_format(move |value| this.set_date_format(value));
        }
        {
            let this = Rc::clone(self);
            actions.on_step_timezone(move |delta| this.step_timezone(delta));
        }
        {
            let this = Rc::clone(self);
            actions.on_reset_timezone(move || this.reset_timezone());
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_auto_refresh(move || this.toggle_auto_refresh());
        }
        {
            let this = Rc::clone(self);
            actions.on_select_notification_rule(move |index| this.select_notification_rule(index));
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_notification_rule(move |index| this.toggle_notification_rule(index));
        }
        {
            let this = Rc::clone(self);
            actions.on_apply_notification_time(move || this.apply_notification_time());
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_notification_day(move |day| this.toggle_notification_day(day));
        }
        {
            let this = Rc::clone(self);
            actions.on_set_notification_frequency(move |value| {
                this.set_notification_frequency(value);
            });
        }
    }

    fn system_theme_changed(&self, dark: bool) {
        self.state.borrow_mut().system_dark = dark;
        let settings = self.state.borrow().settings.clone();
        if settings.theme == "system"
            && let Some(ui) = self.ui()
        {
            apply_appearance(&ui, &settings, dark);
        }
    }

    /// Re-applies appearance and republishes the appearance/general fields.
    fn after_appearance_change(&self, settings: &AppSettings) {
        let Some(ui) = self.ui() else {
            return;
        };
        let system_dark = self.state.borrow().system_dark;
        apply_appearance(&ui, settings, system_dark);
        self.refresh_prefs_fields(&ui, settings);
    }

    fn set_theme_mode(&self, mode: i32) {
        let Some(ui) = self.ui() else {
            return;
        };
        let Some(theme) = usize::try_from(mode)
            .ok()
            .and_then(|index| THEMES.get(index))
        else {
            return;
        };
        match self.update_settings(|settings| (*theme).clone_into(&mut settings.theme)) {
            Ok(settings) => self.after_appearance_change(&settings),
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn set_palette(&self, index: i32) {
        let Some(ui) = self.ui() else {
            return;
        };
        let Some(id) = usize::try_from(index)
            .ok()
            .and_then(|slot| PALETTES.get(slot))
            .copied()
        else {
            return;
        };
        match self.update_settings(|settings| {
            id.clone_into(&mut settings.palette);
            // Custom colours would hide the chosen palette; turn them off.
            settings.custom_colors.enabled = false;
        }) {
            Ok(settings) => self.after_appearance_change(&settings),
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn set_accent_index(&self, index: i32) {
        let Some(ui) = self.ui() else {
            return;
        };
        let Some(accent) = usize::try_from(index)
            .ok()
            .and_then(|slot| ACCENTS.get(slot))
            .copied()
        else {
            return;
        };
        match self.update_settings(|settings| accent.clone_into(&mut settings.accent)) {
            Ok(settings) => self.after_appearance_change(&settings),
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    /// Writes one of the quick colour swatches into a custom-colour field:
    /// field 0 accent, 1 secondary.
    fn pick_custom_color(&self, field: i32, color_index: i32) {
        let Some(ui) = self.ui() else {
            return;
        };
        let Ok(color_index) = usize::try_from(color_index) else {
            return;
        };
        let state = ui.global::<AppState>();
        match field {
            0 => {
                if let Some(value) = ACCENT_SWATCHES.get(color_index) {
                    state.set_settings_custom_accent((*value).into());
                }
            }
            1 => {
                if let Some(value) = SECONDARY_SWATCHES.get(color_index) {
                    state.set_settings_custom_secondary((*value).into());
                }
            }
            _ => {}
        }
    }

    fn set_radius(&self, value: i32) {
        let Some(ui) = self.ui() else {
            return;
        };
        let Ok(radius) = u32::try_from(value.clamp(0, 24)) else {
            return;
        };
        match self.update_settings(|settings| settings.radius_px = radius) {
            Ok(settings) => self.after_appearance_change(&settings),
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn set_density(&self, value: i32) {
        let Some(ui) = self.ui() else {
            return;
        };
        let density = match value {
            0 => InteractionDensity::Compact,
            2 => InteractionDensity::Spacious,
            _ => InteractionDensity::Comfortable,
        };
        match self.update_settings(|settings| settings.density = density) {
            Ok(settings) => self.after_appearance_change(&settings),
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn set_ui_size(&self, value: i32) {
        let Some(ui) = self.ui() else {
            return;
        };
        let size = match value {
            0 => UiSize::Small,
            2 => UiSize::Large,
            _ => UiSize::Normal,
        };
        match self.update_settings(|settings| settings.ui_size = size) {
            Ok(settings) => self.after_appearance_change(&settings),
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn set_icon_style(&self, value: i32) {
        let Some(ui) = self.ui() else {
            return;
        };
        let style = match value {
            1 => habits_domain::settings::IconStyle::Bold,
            2 => habits_domain::settings::IconStyle::Filled,
            _ => habits_domain::settings::IconStyle::Line,
        };
        match self.update_settings(|settings| settings.icon_style = style) {
            Ok(settings) => self.after_appearance_change(&settings),
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn toggle_animations(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let current = self.state.borrow().settings.animations;
        match self.update_settings(|settings| settings.animations = !current) {
            Ok(settings) => self.after_appearance_change(&settings),
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn toggle_energy_saving(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let next = !self.state.borrow().settings.energy_saving;
        match self.update_settings(|settings| settings.energy_saving = next) {
            Ok(settings) => {
                self.after_appearance_change(&settings);
                toast(
                    &ui,
                    if settings.energy_saving {
                        "Энергосбережение включено: тени и анимации отключены"
                    } else {
                        "Энергосбережение выключено"
                    },
                    false,
                );
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn toggle_custom_colors(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let next = !self.state.borrow().settings.custom_colors.enabled;
        match self.update_settings(|settings| {
            settings.custom_colors.enabled = next;
            settings.custom_colors.repair();
        }) {
            Ok(settings) => {
                self.after_appearance_change(&settings);
                toast(
                    &ui,
                    if settings.custom_colors.enabled {
                        "Свои цвета включены"
                    } else {
                        "Свои цвета выключены — используется палитра"
                    },
                    false,
                );
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn apply_custom_colors(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let state = ui.global::<AppState>();
        let read = |value: slint::SharedString| value.trim().to_ascii_uppercase();
        let accent = read(state.get_settings_custom_accent());
        let secondary = read(state.get_settings_custom_secondary());
        let background = read(state.get_settings_custom_background());
        let surface = read(state.get_settings_custom_surface());
        let text = read(state.get_settings_custom_text());
        for (label, value) in [
            ("Основной акцент", &accent),
            ("Вторичный цвет", &secondary),
            ("Цвет фона", &background),
            ("Цвет карточек", &surface),
            ("Цвет текста", &text),
        ] {
            if !is_hex_color(value) {
                fail(
                    &ui,
                    format!("{label}: укажите цвет в формате #RRGGBB, например #2F6F4F"),
                );
                return;
            }
        }
        let result = self.update_settings(|settings| {
            settings.custom_colors.enabled = true;
            accent.clone_into(&mut settings.custom_colors.accent);
            secondary.clone_into(&mut settings.custom_colors.secondary);
            background.clone_into(&mut settings.custom_colors.background);
            surface.clone_into(&mut settings.custom_colors.surface);
            text.clone_into(&mut settings.custom_colors.text);
        });
        match result {
            Ok(settings) => {
                self.after_appearance_change(&settings);
                state.set_settings_custom_status(
                    "Свои цвета применены. Контраст текста и кнопок проверен автоматически.".into(),
                );
                toast(&ui, "Свои цвета применены", false);
            }
            Err(error) => {
                state.set_settings_custom_status(error.user_message().into());
            }
        }
    }

    fn reset_custom_colors(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let defaults = habits_domain::settings::CustomColors::default();
        match self.update_settings(|settings| settings.custom_colors = defaults) {
            Ok(settings) => {
                self.after_appearance_change(&settings);
                ui.global::<AppState>()
                    .set_settings_custom_status("Свои цвета сброшены.".into());
                toast(&ui, "Свои цвета сброшены", false);
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn set_time_format(&self, value: i32) {
        let Some(ui) = self.ui() else {
            return;
        };
        let format = if value == 1 {
            TimeFormat::H12
        } else {
            TimeFormat::H24
        };
        match self.update_settings(|settings| settings.time_format = format) {
            Ok(settings) => self.after_format_change(&settings),
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn set_date_format(&self, value: i32) {
        let Some(ui) = self.ui() else {
            return;
        };
        let format = match value {
            1 => DateFormat::Iso,
            2 => DateFormat::Mdy,
            _ => DateFormat::Dmy,
        };
        match self.update_settings(|settings| settings.date_format = format) {
            Ok(settings) => self.after_format_change(&settings),
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn after_format_change(&self, settings: &AppSettings) {
        let Some(ui) = self.ui() else {
            return;
        };
        self.refresh_prefs_fields(&ui, settings);
        self.refresh_sleep_settings_fields(&ui, settings);
        self.refresh_today_or_preview();
        if ui.global::<AppState>().get_show_sleep_history() {
            self.refresh_sleep_history();
        }
    }

    fn step_timezone(&self, delta: i32) {
        let Some(ui) = self.ui() else {
            return;
        };
        let current = self.state.borrow().settings.timezone_offset_minutes;
        let next = match current {
            None => {
                if delta >= 0 {
                    0
                } else {
                    -60
                }
            }
            Some(minutes) => minutes.saturating_add(delta.signum() * 60).clamp(-720, 840),
        };
        match self.update_settings(|settings| settings.timezone_offset_minutes = Some(next)) {
            Ok(settings) => {
                self.refresh_prefs_fields(&ui, &settings);
                self.refresh_sleep_settings_fields(&ui, &settings);
                self.refresh_after_time_change(&ui, &settings);
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn reset_timezone(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        match self.update_settings(|settings| settings.timezone_offset_minutes = None) {
            Ok(settings) => {
                self.refresh_prefs_fields(&ui, &settings);
                self.refresh_sleep_settings_fields(&ui, &settings);
                self.refresh_after_time_change(&ui, &settings);
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn refresh_after_time_change(&self, ui: &AppWindow, settings: &AppSettings) {
        // "Today" may now be a different calendar day.
        let _ = settings;
        if ui.global::<AppState>().get_page() == 0
            || ui.global::<AppState>().get_home_preview_open()
        {
            self.refresh_today();
        }
        if ui.global::<AppState>().get_show_sleep_history() {
            self.refresh_sleep_history();
        }
    }

    fn toggle_auto_refresh(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let next = !self.state.borrow().settings.auto_refresh_stats;
        match self.update_settings(|settings| settings.auto_refresh_stats = next) {
            Ok(settings) => {
                ui.global::<AppState>()
                    .set_settings_auto_refresh(settings.auto_refresh_stats);
                toast(
                    &ui,
                    if settings.auto_refresh_stats {
                        "Статистика обновляется автоматически"
                    } else {
                        "Автообновление выключено — обновляйте вручную в «Анализе»"
                    },
                    false,
                );
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    // ---- notification rules -----------------------------------------------

    fn select_notification_rule(&self, index: i32) {
        let Some(ui) = self.ui() else {
            return;
        };
        let state = ui.global::<AppState>();
        let Ok(index_usize) = usize::try_from(index) else {
            return;
        };
        if index_usize >= NOTIFICATION_META.len() {
            return;
        }
        if state.get_notification_editing() == index {
            state.set_notification_editing(-1);
            return;
        }
        state.set_notification_editing(index);
        self.publish_notification_editor(&ui, index_usize);
    }

    fn publish_notification_editor(&self, ui: &AppWindow, index: usize) {
        let settings = self.state.borrow().settings.clone();
        let Some(rule) = settings.notifications.rule(index) else {
            return;
        };
        let state = ui.global::<AppState>();
        let (label, hint, has_time) = NOTIFICATION_META[index];
        state.set_notif_selected_label(label.into());
        state.set_notif_selected_hint(hint.into());
        state.set_notif_selected_available(notification_rule_available(index, &settings));
        state.set_notif_has_time(has_time);
        state.set_notif_time(
            rule.time
                .map_or_else(String::new, |time| time.format("%H:%M").to_string())
                .into(),
        );
        state.set_notif_frequency(i32::try_from(rule.frequency.index()).unwrap_or(0));
        let days: Vec<bool> = (0..7_u8).map(|day| rule.days & (1 << day) != 0).collect();
        state.set_notif_days(ModelRc::new(VecModel::from(days)));
    }

    fn toggle_notification_rule(&self, index: i32) {
        let Some(ui) = self.ui() else {
            return;
        };
        let Ok(index_usize) = usize::try_from(index) else {
            return;
        };
        if index_usize >= NOTIFICATION_META.len() {
            return;
        }
        {
            let settings = self.state.borrow().settings.clone();
            if !notification_rule_available(index_usize, &settings) {
                toast(
                    &ui,
                    "Категория недоступна: включите соответствующий раздел в функциях",
                    true,
                );
                return;
            }
        }
        let result = self.update_settings(|settings| {
            if let Some(rule) = settings.notifications.rule_mut(index_usize) {
                rule.enabled = !rule.enabled;
            }
        });
        match result {
            Ok(settings) => {
                self.publish_notification_rules(&ui, &settings);
                if ui.global::<AppState>().get_notification_editing() == index {
                    self.publish_notification_editor(&ui, index_usize);
                }
                self.refresh_sleep_settings_fields(&ui, &settings);
                self.refresh_today_or_preview();
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn apply_notification_time(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let state = ui.global::<AppState>();
        let Ok(index) = usize::try_from(state.get_notification_editing()) else {
            return;
        };
        if index >= NOTIFICATION_META.len() || !NOTIFICATION_META[index].2 {
            return;
        }
        let text = state.get_notif_time().trim().to_string();
        let time = if text.is_empty() {
            None
        } else if let Ok(value) = format::parse_hhmm(&text) {
            Some(value)
        } else {
            fail(&ui, "Время должно быть в формате ЧЧ:ММ (например, 21:30)");
            return;
        };
        let result = self.update_settings(|settings| {
            if let Some(rule) = settings.notifications.rule_mut(index) {
                rule.time = time;
            }
        });
        match result {
            Ok(settings) => {
                self.publish_notification_rules(&ui, &settings);
                self.publish_notification_editor(&ui, index);
                self.refresh_sleep_settings_fields(&ui, &settings);
                self.refresh_today_or_preview();
                toast(&ui, "Время уведомления сохранено", false);
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn toggle_notification_day(&self, day: i32) {
        let Some(ui) = self.ui() else {
            return;
        };
        let Ok(day) = u8::try_from(day) else {
            return;
        };
        if day > 6 {
            return;
        }
        let Ok(index) = usize::try_from(ui.global::<AppState>().get_notification_editing()) else {
            return;
        };
        if index >= NOTIFICATION_META.len() {
            return;
        }
        let result = self.update_settings(|settings| {
            if let Some(rule) = settings.notifications.rule_mut(index) {
                rule.days ^= 1 << day;
            }
        });
        match result {
            Ok(settings) => {
                self.publish_notification_rules(&ui, &settings);
                self.publish_notification_editor(&ui, index);
                self.refresh_today_or_preview();
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn set_notification_frequency(&self, value: i32) {
        let Some(ui) = self.ui() else {
            return;
        };
        let Ok(index) = usize::try_from(ui.global::<AppState>().get_notification_editing()) else {
            return;
        };
        if index >= NOTIFICATION_META.len() {
            return;
        }
        let frequency =
            NotificationFrequency::from_index(usize::try_from(value.clamp(0, 2)).unwrap_or(0));
        let result = self.update_settings(|settings| {
            if let Some(rule) = settings.notifications.rule_mut(index) {
                rule.frequency = frequency;
            }
        });
        match result {
            Ok(settings) => {
                self.publish_notification_rules(&ui, &settings);
                self.publish_notification_editor(&ui, index);
                self.refresh_today_or_preview();
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    /// Publishes the notification rule cards (time formatted per preference;
    /// the editor always edits 24-hour `HH:MM`).
    #[allow(clippy::unused_self)]
    pub(super) fn publish_notification_rules(&self, ui: &AppWindow, settings: &AppSettings) {
        let rows: Vec<NotificationRuleRow> = NOTIFICATION_META
            .iter()
            .enumerate()
            .map(|(index, (label, hint, has_time))| {
                let rule = settings
                    .notifications
                    .rule(index)
                    .cloned()
                    .unwrap_or_else(|| {
                        NotificationRule::new(false, None, 0x7F, NotificationFrequency::Daily)
                    });
                NotificationRuleRow {
                    index: i32::try_from(index).unwrap_or(0),
                    label: (*label).into(),
                    hint: (*hint).into(),
                    enabled: rule.enabled,
                    time: if *has_time {
                        rule.time
                            .map_or_else(String::new, |time| {
                                format::time_hm(time, settings.time_format)
                            })
                            .into()
                    } else {
                        slint::SharedString::new()
                    },
                    has_time: *has_time,
                    frequency: i32::try_from(rule.frequency.index()).unwrap_or(0),
                    available: notification_rule_available(index, settings),
                }
            })
            .collect();
        ui.global::<AppState>()
            .set_notification_rules(ModelRc::new(VecModel::from(rows)));
    }

    /// Republishes appearance, general and notification fields from settings.
    pub(super) fn refresh_prefs_fields(&self, ui: &AppWindow, settings: &AppSettings) {
        let state = ui.global::<AppState>();
        state.set_settings_theme_mode(match settings.theme.as_str() {
            "dark" => 1,
            "system" => 2,
            _ => 0,
        });
        state.set_settings_palette(
            i32::try_from(
                PALETTES
                    .iter()
                    .position(|id| *id == settings.palette)
                    .unwrap_or(0),
            )
            .unwrap_or(0),
        );
        state.set_settings_accent(
            i32::try_from(
                ACCENTS
                    .iter()
                    .position(|id| *id == settings.accent)
                    .unwrap_or(0),
            )
            .unwrap_or(0),
        );
        state.set_settings_radius(i32::try_from(settings.radius_px).unwrap_or(18));
        state.set_settings_density(match settings.density {
            InteractionDensity::Compact => 0,
            InteractionDensity::Comfortable => 1,
            InteractionDensity::Spacious => 2,
        });
        state.set_settings_ui_size(match settings.ui_size {
            UiSize::Small => 0,
            UiSize::Normal => 1,
            UiSize::Large => 2,
        });
        state.set_settings_icon_style(match settings.icon_style {
            habits_domain::settings::IconStyle::Line => 0,
            habits_domain::settings::IconStyle::Bold => 1,
            habits_domain::settings::IconStyle::Filled => 2,
        });
        state.set_settings_energy_saving(settings.energy_saving);
        state.set_settings_animations(settings.animations);
        state.set_settings_custom_colors(settings.custom_colors.enabled);
        state.set_settings_custom_accent(settings.custom_colors.accent.clone().into());
        state.set_settings_custom_secondary(settings.custom_colors.secondary.clone().into());
        state.set_settings_custom_background(settings.custom_colors.background.clone().into());
        state.set_settings_custom_surface(settings.custom_colors.surface.clone().into());
        state.set_settings_custom_text(settings.custom_colors.text.clone().into());
        state.set_settings_language(match settings.language {
            Language::Hy => 1,
            Language::En => 2,
            Language::Ru => 0,
        });
        state.set_settings_font_scale(i32::try_from(settings.font_scale).unwrap_or(100));
        state.set_settings_pin_home(settings.pinned_sections.iter().any(|id| id == "home"));
        state.set_settings_pin_sleep(settings.pinned_sections.iter().any(|id| id == "sleep"));
        state.set_settings_pin_analytics(
            settings.pinned_sections.iter().any(|id| id == "analytics"),
        );
        state.set_settings_pin_notifications(
            settings
                .pinned_sections
                .iter()
                .any(|id| id == "notifications"),
        );
        state.set_settings_pin_general(settings.pinned_sections.iter().any(|id| id == "general"));
        state.set_settings_advanced(settings.settings_advanced);
        state.set_settings_simple_mode(settings.simple_mode);
        state.set_settings_amoled(settings.amoled);
        state.set_settings_high_contrast(settings.high_contrast);
        state.set_settings_timer_auto_break(settings.timer_auto_start_break);
        state.set_settings_timer_auto_work(settings.timer_auto_start_work);
        state.set_settings_quiet_hours(settings.notifications.quiet_hours_enabled);
        state.set_settings_warm_texts(settings.notifications.warm_texts);
        state.set_settings_hide_lock_content(settings.notifications.hide_content_on_lock_screen);
        state.set_settings_journal_focus(settings.journal_settings.focus_mode);
        state.set_settings_journal_mood_chips(settings.journal_settings.mood_chips);
        state.set_settings_privacy_recents(settings.privacy_protect_recents);
        state.set_settings_evening_ritual(settings.sleep.evening_ritual);
        state.set_settings_haptics(settings.haptics);
        state.set_settings_sounds(settings.sounds);
        state.set_settings_day_start(i32::from(settings.day_start_hour));

        // ---- general formats & time zone ---------------------------------
        state.set_settings_time_format(match settings.time_format {
            TimeFormat::H24 => 0,
            TimeFormat::H12 => 1,
        });
        state.set_settings_date_format(match settings.date_format {
            DateFormat::Dmy => 0,
            DateFormat::Iso => 1,
            DateFormat::Mdy => 2,
        });
        state.set_settings_timezone_label(timezone_label(settings.timezone_offset_minutes).into());
        state.set_settings_timezone_custom(settings.timezone_offset_minutes.is_some());
        let now = self.local_now();
        state.set_settings_now_preview(
            format!(
                "Сейчас: {} · {}",
                format::datetime_hm(&now, settings.time_format),
                format::date_with_format(now.date_naive(), settings.date_format)
            )
            .into(),
        );
        state.set_settings_auto_refresh(settings.auto_refresh_stats);
        state.set_settings_week_start(i32::from(
            settings.week_starts_on == habits_domain::days::DayOfWeek::Sunday,
        ));

        self.publish_notification_rules(ui, settings);
        // Keep the open rule editor in sync (e.g. after reset or restore).
        let editing = state.get_notification_editing();
        if let Ok(index) = usize::try_from(editing)
            && index < NOTIFICATION_META.len()
        {
            self.publish_notification_editor(ui, index);
        }
        // Sync slider mirror values (font scale, radius).
        state.set_settings_compact_cards(settings.compact_cards);
        state.set_settings_week_start(i32::from(
            settings.week_starts_on == habits_domain::days::DayOfWeek::Sunday,
        ));
        // Palette previews follow the resolved light/dark mode.
        let dark = palette::resolve_dark(settings, self.state.borrow().system_dark);
        let _ = dark;
        super::appearance_previews(ui, settings);
    }

    fn refresh_today_or_preview(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let state = ui.global::<AppState>();
        if state.get_page() == 0 || state.get_home_preview_open() {
            self.refresh_today();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timezone_labels_are_human_readable() {
        assert_eq!(timezone_label(None), "Системный");
        assert_eq!(timezone_label(Some(0)), "UTC+00:00");
        assert_eq!(timezone_label(Some(180)), "UTC+03:00");
        assert_eq!(timezone_label(Some(-210)), "UTC−03:30");
        assert_eq!(timezone_label(Some(345)), "UTC+05:45");
    }

    #[test]
    fn notification_categories_follow_feature_switches() {
        let mut settings = AppSettings::default();
        for index in 0..NOTIFICATION_META.len() {
            assert!(
                notification_rule_available(index, &settings),
                "rule {index}"
            );
        }
        assert!(!notification_rule_available(
            NOTIFICATION_META.len(),
            &settings
        ));
        settings.features.sleep = false;
        assert!(!notification_rule_available(1, &settings));
        assert!(!notification_rule_available(2, &settings));
        assert!(notification_rule_available(0, &settings));
        assert!(notification_rule_available(3, &settings));
        settings.features.review = false;
        assert!(!notification_rule_available(5, &settings));
        settings.features.insights = false;
        assert!(!notification_rule_available(6, &settings));
    }
}
