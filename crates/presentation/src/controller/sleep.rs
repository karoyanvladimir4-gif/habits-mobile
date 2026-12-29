//! Sleep personalization: schedule, visible parameters and the sleep journal
//! overlay (manual add / edit / delete of sleep history).

use std::rc::Rc;

use chrono::{Datelike as _, Days, FixedOffset, NaiveDate, NaiveTime, TimeZone as _};
use habits_application::sleep::LogSleep;
use habits_domain::ids::SleepRecordId;
use habits_domain::range::DateRange;
use habits_domain::settings::AppSettings;
use habits_domain::sleep::{SleepKind, SleepRecord};
use slint::{ComponentHandle as _, ModelRc, VecModel};

use super::{AppController, apply_sleep_params, fail, request_refocus, toast};
use crate::format;
use crate::{Actions, AppState, AppWindow, SleepRecordRow};

impl AppController {
    pub(super) fn bind_sleep(self: &Rc<Self>, actions: &Actions) {
        {
            let this = Rc::clone(self);
            actions.on_save_sleep_settings(move || this.save_sleep_settings());
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_sleep_weekend(move || this.toggle_sleep_weekend());
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_sleep_weekend_day(move |day| this.toggle_sleep_weekend_day(day));
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_sleep_param(move |param| this.toggle_sleep_param(param));
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_sleep_multiple(move || this.toggle_sleep_multiple());
        }
        {
            let this = Rc::clone(self);
            actions.on_open_sleep_history(move || this.open_sleep_history());
        }
        {
            let this = Rc::clone(self);
            actions.on_close_sleep_history(move || this.close_sleep_history());
        }
        {
            let this = Rc::clone(self);
            actions.on_sleep_history_new(move || this.sleep_history_new());
        }
        {
            let this = Rc::clone(self);
            actions.on_sleep_history_edit(move |id| this.sleep_history_edit(id.as_str()));
        }
        {
            let this = Rc::clone(self);
            actions.on_sleep_history_cancel(move || this.sleep_history_cancel());
        }
        {
            let this = Rc::clone(self);
            actions.on_sleep_history_save(move || this.sleep_history_save());
        }
        {
            let this = Rc::clone(self);
            actions.on_sleep_history_delete(move |id| this.sleep_history_delete(id.as_str()));
        }
        {
            let this = Rc::clone(self);
            actions.on_set_sleep_form_kind(move |kind| this.set_sleep_form_kind(kind));
        }
        {
            let this = Rc::clone(self);
            actions.on_set_sleep_form_quality(move |quality| {
                this.set_sleep_form_quality(quality);
            });
        }
    }

    /// Reads and persists the sleep schedule fields from Settings → Сон.
    fn save_sleep_settings(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let state = ui.global::<AppState>();
        let parse = |value: slint::SharedString, name: &str| -> Result<Option<NaiveTime>, String> {
            let text = value.trim().to_string();
            if text.is_empty() {
                return Ok(None);
            }
            format::parse_hhmm(&text).map(Some).map_err(|_| {
                format!("{name}: укажите время в формате ЧЧ:ММ или оставьте поле пустым")
            })
        };
        let bedtime = match parse(state.get_sleep_bedtime_setting(), "Время отхода ко сну")
        {
            Ok(value) => value,
            Err(message) => {
                fail(&ui, message);
                return;
            }
        };
        let wake_time = match parse(state.get_sleep_wake_setting(), "Время пробуждения")
        {
            Ok(value) => value,
            Err(message) => {
                fail(&ui, message);
                return;
            }
        };
        let weekend_bedtime = match parse(state.get_sleep_weekend_bedtime(), "Отбой в выходные")
        {
            Ok(value) => value,
            Err(message) => {
                fail(&ui, message);
                return;
            }
        };
        let weekend_wake = match parse(state.get_sleep_weekend_wake(), "Подъём в выходные")
        {
            Ok(value) => value,
            Err(message) => {
                fail(&ui, message);
                return;
            }
        };
        let nap_goal_text = state.get_sleep_nap_goal_text().trim().to_string();
        let nap_goal_minutes = if nap_goal_text.is_empty() {
            0
        } else {
            match nap_goal_text.parse::<u32>() {
                Ok(value) if value <= 240 => value,
                _ => {
                    fail(&ui, "Цель дневного сна — целое число минут от 0 до 240");
                    return;
                }
            }
        };
        let result = self.update_settings(|settings| {
            settings.sleep.bedtime = bedtime;
            settings.sleep.wake_time = wake_time;
            settings.sleep.weekend_bedtime = weekend_bedtime;
            settings.sleep.weekend_wake = weekend_wake;
            settings.sleep.nap_goal_minutes = nap_goal_minutes;
        });
        match result {
            Ok(settings) => {
                apply_sleep_params(&ui, &settings);
                self.refresh_sleep_settings_fields(&ui, &settings);
                if ui.global::<AppState>().get_page() == 0 {
                    self.refresh_today();
                } else {
                    self.refresh_today_home_only();
                }
                toast(&ui, "Расписание сна сохранено", false);
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    pub(super) fn refresh_sleep_settings_fields(&self, ui: &AppWindow, settings: &AppSettings) {
        let state = ui.global::<AppState>();
        let sleep = &settings.sleep;
        let hm = |time: Option<NaiveTime>| {
            time.map_or_else(String::new, |value| value.format("%H:%M").to_string())
        };
        state.set_sleep_bedtime_setting(hm(sleep.bedtime).into());
        state.set_sleep_wake_setting(hm(sleep.wake_time).into());
        state.set_sleep_weekend_bedtime(hm(sleep.weekend_bedtime).into());
        state.set_sleep_weekend_wake(hm(sleep.weekend_wake).into());
        state.set_sleep_nap_goal_text(sleep.nap_goal_minutes.to_string().into());
        // Human summary of the sleep-related notification rules.
        let rules = &settings.notifications;
        let describe = |rule: &habits_domain::settings::NotificationRule, label: &str| {
            if settings.notifications_enabled && rule.enabled {
                rule.time.map_or_else(
                    || format!("{label}: вкл"),
                    |time| {
                        format!(
                            "{label}: вкл · {}",
                            format::time_hm(time, settings.time_format)
                        )
                    },
                )
            } else {
                format!("{label}: выкл")
            }
        };
        let summary = format!(
            "{} · {}",
            describe(&rules.sleep_reminder, "Перед сном"),
            describe(&rules.wake_reminder, "Пробуждение")
        );
        state.set_sleep_reminder_summary(summary.into());

        // Short schedule preview for the current day.
        let today = self.today();
        let weekday = today.weekday().num_days_from_monday() as u8;
        let day_kind = if sleep.separate_weekend && sleep.is_weekend(weekday) {
            "выходной день"
        } else {
            "обычный день"
        };
        let mut parts: Vec<String> = Vec::new();
        if let Some(bed) = sleep.bedtime_on(weekday) {
            parts.push(format!(
                "отбой {}",
                format::time_hm(bed, settings.time_format)
            ));
        }
        if let Some(wake) = sleep.wake_on(weekday) {
            parts.push(format!(
                "подъём {}",
                format::time_hm(wake, settings.time_format)
            ));
        }
        state.set_sleep_schedule_preview(
            if parts.is_empty() {
                "Расписание не задано — напоминания о сне работают по времени из раздела «Уведомления»."
                    .to_owned()
            } else {
                format!("Сегодня ({day_kind}): {}", parts.join(", "))
            }
            .into(),
        );
    }

    fn toggle_sleep_weekend(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let next = !self.state.borrow().settings.sleep.separate_weekend;
        match self.update_settings(|settings| settings.sleep.separate_weekend = next) {
            Ok(settings) => {
                apply_sleep_params(&ui, &settings);
                self.refresh_sleep_settings_fields(&ui, &settings);
                self.refresh_today_home_only();
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn toggle_sleep_weekend_day(&self, day: i32) {
        let Some(ui) = self.ui() else {
            return;
        };
        let Ok(day) = u8::try_from(day) else {
            return;
        };
        if day > 6 {
            return;
        }
        match self.update_settings(|settings| {
            if let Some(position) = settings.sleep.weekend_days.iter().position(|d| *d == day) {
                settings.sleep.weekend_days.remove(position);
            } else {
                settings.sleep.weekend_days.push(day);
            }
        }) {
            Ok(settings) => {
                apply_sleep_params(&ui, &settings);
                self.refresh_sleep_settings_fields(&ui, &settings);
                self.refresh_today_home_only();
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    /// Toggles one visible sleep parameter: 0 quality, 1 bedtime, 2 wake-up
    /// time, 3 consistency, 4 sleep debt, 5 sleep goal.
    fn toggle_sleep_param(&self, param: i32) {
        let Some(ui) = self.ui() else {
            return;
        };
        let result = self.update_settings(|settings| {
            let sleep = &mut settings.sleep;
            match param {
                0 => sleep.show_quality = !sleep.show_quality,
                1 => sleep.show_bedtime = !sleep.show_bedtime,
                2 => sleep.show_wake = !sleep.show_wake,
                3 => sleep.show_consistency = !sleep.show_consistency,
                4 => sleep.show_debt = !sleep.show_debt,
                5 => sleep.show_goal = !sleep.show_goal,
                _ => {}
            }
        });
        match result {
            Ok(settings) => {
                apply_sleep_params(&ui, &settings);
                if ui.global::<AppState>().get_page() == 0 {
                    self.refresh_today();
                } else {
                    self.refresh_today_home_only();
                }
                if ui.global::<AppState>().get_page() == 4 {
                    self.repopulate_analytics_from_cache();
                }
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn toggle_sleep_multiple(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let next = !self.state.borrow().settings.sleep.multiple_periods;
        match self.update_settings(|settings| settings.sleep.multiple_periods = next) {
            Ok(settings) => {
                apply_sleep_params(&ui, &settings);
                toast(
                    &ui,
                    if settings.sleep.multiple_periods {
                        "Можно записывать несколько периодов сна за день"
                    } else {
                        "Несколько периодов выключены — новые записи заменяют первые"
                    },
                    false,
                );
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    // ---- sleep journal overlay --------------------------------------------

    pub(super) fn open_sleep_history(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let state = ui.global::<AppState>();
        state.set_show_sleep_history(true);
        state.set_sleep_history_form_open(false);
        state.set_confirm_delete_sleep("".into());
        self.refresh_sleep_history();
    }

    fn close_sleep_history(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let state = ui.global::<AppState>();
        if state.get_show_sleep_history() {
            state.set_show_sleep_history(false);
            state.set_sleep_history_form_open(false);
            request_refocus(&ui);
        }
    }

    pub(super) fn refresh_sleep_history(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let settings = self.state.borrow().settings.clone();
        let today = self.today();
        let Ok(range) = DateRange::new(today - Days::new(59), today) else {
            return;
        };
        let mut records = self.services.sleep.history(range).unwrap_or_default();
        records.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| b.bedtime.cmp(&a.bedtime)));
        let nights: Vec<&SleepRecord> = records
            .iter()
            .filter(|record| record.kind == SleepKind::Night)
            .collect();
        let avg = if nights.is_empty() {
            String::new()
        } else {
            let total: u32 = nights.iter().map(|record| record.duration_minutes()).sum();
            format!(
                " · средний сон {}",
                format::duration_ru(total / u32::try_from(nights.len()).unwrap_or(1))
            )
        };
        let rows: Vec<SleepRecordRow> = records
            .iter()
            .map(|record| {
                let kind_label = match (record.kind, record.slot) {
                    (SleepKind::Night, 0) => "Ночной сон".to_owned(),
                    (SleepKind::Night, slot) => format!("Ночной сон · период {}", slot + 1),
                    (SleepKind::Nap, 0) => "Дневной сон".to_owned(),
                    (SleepKind::Nap, slot) => format!("Дневной сон №{}", slot + 1),
                };
                let window = if settings.sleep.show_bedtime || settings.sleep.show_wake {
                    format!(
                        "{} – {}",
                        format::datetime_hm(&record.bedtime, settings.time_format),
                        format::datetime_hm(&record.wake_time, settings.time_format)
                    )
                } else {
                    String::new()
                };
                SleepRecordRow {
                    id: record.id.to_string().into(),
                    date: format::date_with_format(record.date, settings.date_format).into(),
                    kind: i32::from(record.kind != SleepKind::Night),
                    kind_label: kind_label.into(),
                    window: window.into(),
                    duration: format::duration_ru(record.duration_minutes()).into(),
                    quality: if settings.sleep.show_quality {
                        i32::from(record.quality.value())
                    } else {
                        0
                    },
                    quality_label: if settings.sleep.show_quality {
                        format!("качество {}/5", record.quality.value()).into()
                    } else {
                        "".into()
                    },
                }
            })
            .collect();
        let state = ui.global::<AppState>();
        state.set_sleep_history_rows(ModelRc::new(VecModel::from(rows)));
        state.set_sleep_history_summary(
            format!(
                "Записей за 60 дней: {}{avg}. Здесь можно добавить сон вручную, изменить или удалить запись.",
                records.len()
            )
            .into(),
        );
    }

    fn sleep_history_new(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let settings = self.state.borrow().settings.clone();
        let today = self.today();
        let weekday = today.weekday().num_days_from_monday() as u8;
        let state = ui.global::<AppState>();
        state.set_sleep_history_form_open(true);
        state.set_sleep_form_title("Новая запись сна".into());
        state.set_sleep_form_date(today.format("%Y-%m-%d").to_string().into());
        state.set_sleep_form_kind(0);
        state.set_sleep_form_bedtime(
            settings
                .sleep
                .bedtime_on(weekday)
                .map_or_else(
                    || "23:00".to_owned(),
                    |time| time.format("%H:%M").to_string(),
                )
                .into(),
        );
        state.set_sleep_form_wake(
            settings
                .sleep
                .wake_on(weekday)
                .map_or_else(
                    || "07:00".to_owned(),
                    |time| time.format("%H:%M").to_string(),
                )
                .into(),
        );
        state.set_sleep_form_quality(3);
        state.set_sleep_form_editing_id("".into());
        state.set_sleep_form_hint(
            "Дата — день пробуждения. Для ночного сна время отбоя может быть больше времени подъёма (тогда это предыдущий день)."
                .into(),
        );
        state.set_confirm_delete_sleep("".into());
    }

    fn sleep_history_edit(&self, id: &str) {
        let Some(ui) = self.ui() else {
            return;
        };
        let Ok(record_id) = id.parse::<SleepRecordId>() else {
            return;
        };
        let today = self.today();
        let Ok(range) = DateRange::new(today - Days::new(59), today) else {
            return;
        };
        let Some(record) = self
            .services
            .sleep
            .history(range)
            .unwrap_or_default()
            .into_iter()
            .find(|record| record.id == record_id)
        else {
            return;
        };
        let state = ui.global::<AppState>();
        state.set_sleep_history_form_open(true);
        state.set_sleep_form_title("Изменить запись сна".into());
        state.set_sleep_form_date(record.date.format("%Y-%m-%d").to_string().into());
        state.set_sleep_form_kind(i32::from(record.kind != SleepKind::Night));
        state.set_sleep_form_bedtime(record.bedtime.format("%H:%M").to_string().into());
        state.set_sleep_form_wake(record.wake_time.format("%H:%M").to_string().into());
        state.set_sleep_form_quality(i32::from(record.quality.value()));
        state.set_sleep_form_editing_id(record.id.to_string().into());
        state.set_sleep_form_hint(
            "Время указывается в 24-часовом формате ЧЧ:ММ. Изменения сохраняются в истории.".into(),
        );
        state.set_confirm_delete_sleep("".into());
    }

    fn sleep_history_cancel(&self) {
        if let Some(ui) = self.ui() {
            ui.global::<AppState>().set_sleep_history_form_open(false);
            ui.global::<AppState>().set_sleep_form_editing_id("".into());
        }
    }

    fn set_sleep_form_kind(&self, kind: i32) {
        if let Some(ui) = self.ui() {
            ui.global::<AppState>()
                .set_sleep_form_kind(i32::from(kind == 1));
        }
    }

    fn set_sleep_form_quality(&self, quality: i32) {
        if let Some(ui) = self.ui() {
            ui.global::<AppState>()
                .set_sleep_form_quality(quality.clamp(1, 5));
        }
    }

    fn sleep_history_save(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let state = ui.global::<AppState>();
        let date_text = state.get_sleep_form_date().trim().to_string();
        let Ok(date) = NaiveDate::parse_from_str(&date_text, "%Y-%m-%d") else {
            fail(&ui, "Дата должна быть в формате ГГГГ-ММ-ДД");
            return;
        };
        let today = self.today();
        if date > today {
            fail(&ui, "Нельзя записать сон будущей датой");
            return;
        }
        let (Ok(bedtime), Ok(wake)) = (
            format::parse_hhmm(state.get_sleep_form_bedtime().trim()),
            format::parse_hhmm(state.get_sleep_form_wake().trim()),
        ) else {
            fail(&ui, "Время должно быть в формате ЧЧ:ММ");
            return;
        };
        let kind = if state.get_sleep_form_kind() == 1 {
            SleepKind::Nap
        } else {
            SleepKind::Night
        };
        if kind == SleepKind::Nap && wake <= bedtime {
            fail(&ui, "Конец дневного сна должен быть позже начала");
            return;
        }
        let quality = u8::try_from(state.get_sleep_form_quality().clamp(1, 5)).unwrap_or(3);
        let settings = self.state.borrow().settings.clone();
        let offset = self.local_now().offset().to_owned();
        let (bed_date, wake_date) = match kind {
            SleepKind::Night if bedtime > wake => (date.pred_opt().unwrap_or(date), date),
            _ => (date, date),
        };
        let (Some(bed_local), Some(wake_local)) = (
            local_datetime(offset, bed_date, bedtime),
            local_datetime(offset, wake_date, wake),
        ) else {
            fail(
                &ui,
                "Это время неоднозначно из-за перехода часов. Выберите другое.",
            );
            return;
        };
        // Editing keeps the period index; a new nap gets the next period when
        // several periods per day are enabled.
        let editing = state.get_sleep_form_editing_id().trim().to_string();
        let existing = if editing.is_empty() {
            None
        } else {
            editing.parse::<SleepRecordId>().ok().and_then(|id| {
                DateRange::new(today - Days::new(59), today)
                    .ok()
                    .and_then(|range| self.services.sleep.history(range).ok())
                    .and_then(|records| records.into_iter().find(|record| record.id == id))
            })
        };
        let slot = match (&existing, kind) {
            (Some(record), _) => record.slot,
            (None, SleepKind::Night) => 0,
            (None, SleepKind::Nap) => self
                .services
                .sleep
                .next_nap_slot(date, settings.sleep.multiple_periods)
                .unwrap_or(0),
        };
        let note = existing
            .as_ref()
            .map(|record| record.note.clone())
            .unwrap_or_default();
        let command = LogSleep {
            date,
            kind,
            bedtime: bed_local,
            wake_time: wake_local,
            quality,
            note,
            slot,
            latency_minutes: 0,
            awakenings: 0,
            awakening_minutes: 0,
            factors: Vec::new(),
        };
        match self.services.sleep.log_sleep(&command) {
            Ok(_) => {
                state.set_sleep_history_form_open(false);
                state.set_sleep_form_editing_id("".into());
                toast(
                    &ui,
                    if existing.is_some() {
                        "Запись сна обновлена"
                    } else {
                        "Сон записан"
                    },
                    false,
                );
                self.refresh_sleep_history();
                self.refresh_today_after_sleep_change();
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn sleep_history_delete(&self, id: &str) {
        let Some(ui) = self.ui() else {
            return;
        };
        let state = ui.global::<AppState>();
        if state.get_confirm_delete_sleep() != id {
            state.set_confirm_delete_sleep(id.into());
            return;
        }
        let Ok(record_id) = id.parse::<SleepRecordId>() else {
            return;
        };
        let today = self.today();
        let record = DateRange::new(today - Days::new(59), today)
            .ok()
            .and_then(|range| self.services.sleep.history(range).ok())
            .and_then(|records| records.into_iter().find(|record| record.id == record_id));
        match self.services.sleep.delete(record_id) {
            Ok(true) => {
                state.set_confirm_delete_sleep("".into());
                if let Some(record) = record {
                    self.state.borrow_mut().undo = Some(super::UndoAction::Sleep(record));
                    super::toast_undo(&ui, "Запись сна удалена");
                } else {
                    toast(&ui, "Запись сна удалена", false);
                }
                self.refresh_sleep_history();
                self.refresh_today_after_sleep_change();
            }
            Ok(false) => {
                state.set_confirm_delete_sleep("".into());
                self.refresh_sleep_history();
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }
}

fn local_datetime(
    offset: FixedOffset,
    date: NaiveDate,
    time: NaiveTime,
) -> Option<chrono::DateTime<FixedOffset>> {
    offset.from_local_datetime(&date.and_time(time)).single()
}
