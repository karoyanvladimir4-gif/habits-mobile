//! Home-screen personalization: card catalog, layout mutations and the data
//! for every optional home card. Hidden cards are never computed, so turning
//! off elements also saves work on slow devices.

use std::rc::Rc;

use chrono::{DateTime, Datelike as _, FixedOffset, NaiveDate, Timelike as _};
use habits_application::OverallProductivity;
use habits_application::habits::TodayHabit;
use habits_domain::range::DateRange;
use habits_domain::settings::{AppSettings, NotificationRule, home_card_available};
use habits_domain::sleep::{SleepKind, SleepRecord};
use habits_domain::time_entry::{TimeCategory, TimeEntry};
use slint::{ComponentHandle as _, ModelRc, VecModel};

use super::{
    AppController, apply_analytics_layout, apply_home_layout, fail, refresh_today_or_layout,
};
use crate::format;
use crate::{Actions, AppState, AppWindow, ChartBar, HeatCell, StatLineRow, Theme};

/// Static description of a home card (catalog order in `HOME_CARDS`).
pub(super) struct HomeCardMeta {
    pub label: &'static str,
    pub hint: &'static str,
    pub icon: i32,
}

const HOME_META: [HomeCardMeta; 22] = [
    HomeCardMeta {
        label: "Привычки на сегодня",
        hint: "Список привычек: отметки, прогресс и серия.",
        icon: 1,
    },
    HomeCardMeta {
        label: "Активные привычки",
        hint: "Сколько привычек сейчас в работе.",
        icon: 9,
    },
    HomeCardMeta {
        label: "Выполнение дневных целей",
        hint: "Процент выполненных целей дня: привычки, время, сон.",
        icon: 12,
    },
    HomeCardMeta {
        label: "Серия дней",
        hint: "Лучшая текущая серия среди привычек.",
        icon: 11,
    },
    HomeCardMeta {
        label: "Выполнено задач",
        hint: "Отметки привычек за сегодня.",
        icon: 9,
    },
    HomeCardMeta {
        label: "Календарь привычек",
        hint: "Последние 5 недель: где были выполнены привычки.",
        icon: 2,
    },
    HomeCardMeta {
        label: "Статистика за день",
        hint: "Фокус, привычки, время и сон за сегодня.",
        icon: 0,
    },
    HomeCardMeta {
        label: "Статистика за неделю",
        hint: "Итоги последних 7 дней.",
        icon: 12,
    },
    HomeCardMeta {
        label: "Статистика за месяц",
        hint: "Итоги последних 30 дней.",
        icon: 13,
    },
    HomeCardMeta {
        label: "Напоминания",
        hint: "Ближайшее напоминание и время до него.",
        icon: 17,
    },
    HomeCardMeta {
        label: "Ближайшие привычки",
        hint: "Привычки с напоминанием на сегодня.",
        icon: 17,
    },
    HomeCardMeta {
        label: "Общий прогресс",
        hint: "Средняя продуктивность за всё время.",
        icon: 12,
    },
    HomeCardMeta {
        label: "Баланс дня",
        hint: "Продуктивность за всё время и фокус сегодня.",
        icon: 0,
    },
    HomeCardMeta {
        label: "Информация о сне",
        hint: "Прошлая ночь, цель, стабильность и недосып.",
        icon: 16,
    },
    HomeCardMeta {
        label: "Продолжительность сна",
        hint: "Сколько длился последний ночной сон.",
        icon: 16,
    },
    HomeCardMeta {
        label: "Время пробуждения",
        hint: "Когда вы проснулись в последний раз.",
        icon: 17,
    },
    HomeCardMeta {
        label: "Рекомендуемая длительность сна",
        hint: "Ваша цель сна и её выполнение.",
        icon: 16,
    },
    HomeCardMeta {
        label: "До сна осталось",
        hint: "Сколько времени до планового отбоя.",
        icon: 17,
    },
    HomeCardMeta {
        label: "Дневной сон",
        hint: "Дневной сон за сегодня.",
        icon: 16,
    },
    HomeCardMeta {
        label: "График сна",
        hint: "Продолжительность ночного сна за 7 дней.",
        icon: 12,
    },
    HomeCardMeta {
        label: "Учёт времени",
        hint: "Таймер, записи и цели по времени.",
        icon: 17,
    },
    HomeCardMeta {
        label: "Дневник",
        hint: "Короткая заметка и переход в дневник.",
        icon: 3,
    },
];

/// Metadata for a home card id; unknown ids fall back to the first card.
pub(super) fn home_card_meta(id: &str) -> &'static HomeCardMeta {
    habits_domain::settings::HOME_CARDS
        .iter()
        .position(|candidate| *candidate == id)
        .and_then(|index| HOME_META.get(index))
        .unwrap_or(&HOME_META[0])
}

/// Static label + hint of an analytics block.
pub(super) struct AnalyticsBlockMeta {
    pub label: &'static str,
    pub hint: &'static str,
}

const ANALYTICS_META: [AnalyticsBlockMeta; 25] = [
    AnalyticsBlockMeta {
        label: "Лучшее время и пропуски",
        hint: "Когда привычки даются легче и что чаще пропускается.",
    },
    AnalyticsBlockMeta {
        label: "Ключевые показатели",
        hint: "Главные числа выбранного периода.",
    },
    AnalyticsBlockMeta {
        label: "Статистика за день",
        hint: "Итоги сегодняшнего дня.",
    },
    AnalyticsBlockMeta {
        label: "Статистика за неделю",
        hint: "Итоги последних 7 дней.",
    },
    AnalyticsBlockMeta {
        label: "Статистика за месяц",
        hint: "Итоги последних 30 дней.",
    },
    AnalyticsBlockMeta {
        label: "Статистика за год",
        hint: "Итоги последних 365 дней.",
    },
    AnalyticsBlockMeta {
        label: "Процент выполнения привычек",
        hint: "Доля выполненных привычек за период.",
    },
    AnalyticsBlockMeta {
        label: "Динамика прогресса",
        hint: "Изменение продуктивности к прошлому периоду.",
    },
    AnalyticsBlockMeta {
        label: "Серии привычек",
        hint: "Лучшая текущая и рекордная серии.",
    },
    AnalyticsBlockMeta {
        label: "Пропущенные дни",
        hint: "Дни без единой выполненной привычки.",
    },
    AnalyticsBlockMeta {
        label: "Успешные дни",
        hint: "Дни, когда выполнены все запланированные привычки.",
    },
    AnalyticsBlockMeta {
        label: "Среднее выполненных привычек",
        hint: "Сколько привычек в среднем закрывается за день.",
    },
    AnalyticsBlockMeta {
        label: "Сравнение периодов",
        hint: "Текущий период против предыдущего.",
    },
    AnalyticsBlockMeta {
        label: "Общий прогресс",
        hint: "Средняя продуктивность за всё время.",
    },
    AnalyticsBlockMeta {
        label: "Статистика сна",
        hint: "Сон, качество и связь с продуктивностью.",
    },
    AnalyticsBlockMeta {
        label: "Средняя продолжительность сна",
        hint: "Средний ночной сон за период.",
    },
    AnalyticsBlockMeta {
        label: "Регулярность пробуждения",
        hint: "Насколько стабильно время подъёма.",
    },
    AnalyticsBlockMeta {
        label: "Регулярность отхода ко сну",
        hint: "Насколько стабильно время отбоя.",
    },
    AnalyticsBlockMeta {
        label: "Дневной сон",
        hint: "Количество и средняя длительность дневного сна.",
    },
    AnalyticsBlockMeta {
        label: "Ритм по дням",
        hint: "Фокус и сон за последние 14 дней.",
    },
    AnalyticsBlockMeta {
        label: "Год в клетках",
        hint: "Календарь активности за год.",
    },
    AnalyticsBlockMeta {
        label: "Привычки за период",
        hint: "Выполнение и серии по каждой привычке.",
    },
    AnalyticsBlockMeta {
        label: "Рекомендации",
        hint: "Подсказки на основе ваших данных.",
    },
    AnalyticsBlockMeta {
        label: "Графики прогресса",
        hint: "Настраиваемые графики по показателям.",
    },
    AnalyticsBlockMeta {
        label: "Достижения",
        hint: "Открытые и будущие достижения.",
    },
];

/// Metadata for an analytics block id; unknown ids fall back to the first.
pub(super) fn analytics_block_meta(id: &str) -> AnalyticsBlockMeta {
    habits_domain::settings::ANALYTICS_BLOCKS
        .iter()
        .position(|candidate| *candidate == id)
        .and_then(|index| ANALYTICS_META.get(index))
        .map_or(
            AnalyticsBlockMeta {
                label: ANALYTICS_META[0].label,
                hint: ANALYTICS_META[0].hint,
            },
            |meta| AnalyticsBlockMeta {
                label: meta.label,
                hint: meta.hint,
            },
        )
}

impl AppController {
    pub(super) fn bind_home(self: &Rc<Self>, actions: &Actions) {
        {
            let this = Rc::clone(self);
            actions.on_toggle_home_preview(move || this.toggle_home_preview());
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_home_card(move |index| this.toggle_home_card(index));
        }
        {
            let this = Rc::clone(self);
            actions.on_move_home_card(move |from, to| this.move_home_card(from, to));
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_home_card_compact(move |index| this.toggle_home_card_compact(index));
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_home_card_large(move |index| this.toggle_home_card_large(index));
        }
        {
            let this = Rc::clone(self);
            actions.on_reset_home_cards(move || this.reset_home_cards());
        }
        {
            let this = Rc::clone(self);
            actions.on_open_home_settings(move || this.open_settings_category("home"));
        }
    }

    pub(super) fn toggle_home_preview(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let state = ui.global::<AppState>();
        let next = !state.get_home_preview_open();
        if next {
            // Make sure the preview shows fresh data even when the editor is
            // opened from Settings.
            self.refresh_today();
        }
        state.set_home_preview_open(next);
        if !next {
            super::request_refocus(&ui);
        }
    }

    /// Applies a home layout mutation and refreshes the affected screens.
    fn mutate_home_cards(
        &self,
        mutate: impl FnOnce(&mut Vec<habits_domain::settings::HomeCardSetting>),
    ) {
        let Some(ui) = self.ui() else {
            return;
        };
        match self.update_settings(|settings| mutate(&mut settings.home_cards)) {
            Ok(settings) => {
                apply_home_layout(&ui, &settings);
                refresh_today_or_layout(self, &ui, &settings);
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn toggle_home_card(&self, index: i32) {
        let Ok(index) = usize::try_from(index) else {
            return;
        };
        let Some(id) = habits_domain::settings::HOME_CARDS.get(index).copied() else {
            return;
        };
        {
            let settings = self.state.borrow().settings.clone();
            if !home_card_available(id, &settings.features) {
                return;
            }
        }
        self.mutate_home_cards(|cards| {
            if let Some(card) = cards.iter_mut().find(|card| card.id == id) {
                card.visible = !card.visible;
            }
        });
    }

    fn move_home_card(&self, from: i32, to: i32) {
        let (Ok(from), Ok(to)) = (usize::try_from(from), usize::try_from(to)) else {
            return;
        };
        self.mutate_home_cards(|cards| {
            if from < cards.len() && to < cards.len() && from != to {
                let card = cards.remove(from);
                cards.insert(to, card);
            }
        });
    }

    fn toggle_home_card_compact(&self, index: i32) {
        let Ok(index) = usize::try_from(index) else {
            return;
        };
        let Some(id) = habits_domain::settings::HOME_CARDS.get(index).copied() else {
            return;
        };
        self.mutate_home_cards(|cards| {
            if let Some(card) = cards.iter_mut().find(|card| card.id == id) {
                card.compact = !card.compact;
            }
        });
    }

    fn toggle_home_card_large(&self, index: i32) {
        let Ok(index) = usize::try_from(index) else {
            return;
        };
        let Some(id) = habits_domain::settings::HOME_CARDS.get(index).copied() else {
            return;
        };
        self.mutate_home_cards(|cards| {
            if let Some(card) = cards.iter_mut().find(|card| card.id == id) {
                card.large = !card.large;
            }
        });
    }

    fn reset_home_cards(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let defaults = AppSettings::default().home_cards;
        match self.update_settings(|settings| settings.home_cards = defaults) {
            Ok(settings) => {
                apply_home_layout(&ui, &settings);
                refresh_today_or_layout(self, &ui, &settings);
                super::toast(&ui, "Главный экран настроен по умолчанию", false);
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    pub(super) fn mutate_analytics_blocks(
        &self,
        mutate: impl FnOnce(&mut Vec<habits_domain::settings::AnalyticsBlockSetting>),
    ) {
        let Some(ui) = self.ui() else {
            return;
        };
        match self.update_settings(|settings| mutate(&mut settings.analytics_blocks)) {
            Ok(settings) => {
                apply_analytics_layout(&ui, &settings);
                if ui.global::<AppState>().get_page() == 4 {
                    self.repopulate_analytics_from_cache();
                }
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    /// Recomputes the optional home cards. Only cards that are effectively
    /// visible are calculated; hidden cards cost nothing.
    #[allow(clippy::too_many_arguments, clippy::too_many_lines)]
    pub(super) fn refresh_home(
        &self,
        ui: &AppWindow,
        settings: &AppSettings,
        today: NaiveDate,
        board: &[TodayHabit],
        week_entries: &[TimeEntry],
        sleep_history: &[SleepRecord],
        today_night: Option<&SleepRecord>,
        overall: Option<&OverallProductivity>,
        today_score: Option<f64>,
    ) {
        let state = ui.global::<AppState>();
        let features = &settings.features;
        let local = self.local_now();
        let now_time = local.time();
        let weekday = today.weekday().num_days_from_monday() as u8;
        let due_count = board.len();
        let done_count = board.iter().filter(|item| item.is_completed()).count();
        let today_sleep_actual = {
            let mut found = false;
            let total = sleep_history
                .iter()
                .filter(|record| record.date == today && record.kind == SleepKind::Night)
                .fold(0_u32, |acc, record| {
                    found = true;
                    acc.saturating_add(record.actual_sleep_minutes())
                });
            found.then_some(total)
        };
        let theme = ui.global::<Theme>();

        // ---- active habits ------------------------------------------------
        if settings.home_card_shown("active_habits") {
            let active = self
                .services
                .habits
                .list_habits(false)
                .map_or(0, |items| items.len());
            state.set_home_active_habits(active.to_string().into());
            state.set_home_active_habits_hint(format!("Сегодня по расписанию: {due_count}").into());
        }

        // ---- daily goals (also used for the "goals reached" notification) --
        {
            let mut parts: Vec<String> = Vec::new();
            let mut sum = 0.0_f64;
            let mut count = 0_u32;
            if due_count > 0 {
                let habit_share = f64::from(u32::try_from(done_count).unwrap_or(0))
                    / f64::from(u32::try_from(due_count).unwrap_or(1));
                parts.push(format!("привычки {:.0}%", habit_share * 100.0));
                sum += habit_share.min(1.0);
                count += 1;
            }
            if features.time_tracking && settings.useful_minutes_goal > 0 {
                let useful: u32 = week_entries
                    .iter()
                    .filter(|entry| entry.date == today && entry.category == TimeCategory::Useful)
                    .fold(0_u32, |acc, entry| {
                        acc.saturating_add(entry.minutes.value())
                    });
                let share = (f64::from(useful) / f64::from(settings.useful_minutes_goal)).min(1.0);
                parts.push(format!("время {:.0}%", share * 100.0));
                sum += share;
                count += 1;
            }
            if features.sleep
                && settings.sleep_goal_minutes > 0
                && let Some(minutes) = today_sleep_actual
            {
                let share = (f64::from(minutes) / f64::from(settings.sleep_goal_minutes)).min(1.0);
                parts.push(format!("сон {:.0}%", share * 100.0));
                sum += share;
                count += 1;
            }
            let total = if count > 0 {
                ((sum / f64::from(count)) * 100.0).round().clamp(0.0, 100.0) as i32
            } else {
                0
            };
            state.set_home_daily_goals_pct(total);
            state.set_home_daily_goals_label(format!("{total}%").into());
            state.set_home_daily_goals_hint(parts.join(" · ").into());
        }

        // ---- streak -------------------------------------------------------
        if settings.home_card_shown("streak") {
            let best = board.iter().max_by_key(|item| item.current_streak);
            let (value, hint) = match best {
                Some(item) if item.current_streak > 0 => (
                    format::streak_ru(item.current_streak, item.streak_unit),
                    format!("Лучшая серия · {}", item.habit.name.as_str()),
                ),
                _ => (
                    "0 дней".to_owned(),
                    "Отметьте привычку сегодня, чтобы начать серию.".to_owned(),
                ),
            };
            state.set_home_streak_value(value.into());
            state.set_home_streak_hint(hint.into());
        }

        // ---- tasks done ---------------------------------------------------
        if settings.home_card_shown("tasks_done") {
            let hint = if due_count == 0 {
                "На сегодня привычек нет".to_owned()
            } else {
                format!("из {due_count} по плану на сегодня")
            };
            state.set_home_tasks_done(done_count.to_string().into());
            state.set_home_tasks_done_hint(hint.into());
        }

        // ---- habit calendar (5 weeks) ------------------------------------
        if settings.home_card_shown("habit_calendar") {
            let start = today - chrono::Days::new(34);
            let mut cells = Vec::with_capacity(35);
            let mut planned_days = 0_u32;
            let mut full_days = 0_u32;
            let calendar = DateRange::new(start, today)
                .ok()
                .and_then(|range| self.services.calendar.range(range).ok());
            if let Some(month) = calendar {
                for day in &month.days {
                    let summary = day.summary;
                    let level = if summary.due_habits == 0 {
                        0
                    } else {
                        planned_days += 1;
                        if summary.completed_habits == 0 {
                            1
                        } else if summary.completed_habits >= summary.due_habits {
                            full_days += 1;
                            3
                        } else {
                            2
                        }
                    };
                    cells.push(HeatCell { level });
                }
            }
            state.set_home_calendar_cells(ModelRc::new(VecModel::from(cells)));
            state.set_home_calendar_hint(
                format!("Полных дней: {full_days} из {planned_days} с планом").into(),
            );
        }

        // ---- statistics blocks -------------------------------------------
        if settings.home_card_shown("stats_day") {
            let focus = today_score.unwrap_or(0.0);
            let mut detail: Vec<String> = Vec::new();
            if features.time_tracking {
                let useful: u32 = week_entries
                    .iter()
                    .filter(|entry| entry.date == today && entry.category == TimeCategory::Useful)
                    .map(|entry| entry.minutes.value())
                    .sum();
                detail.push(format!("полезно {}", format::minutes_hhmm(useful)));
            }
            if features.sleep
                && let Some(minutes) = today_sleep_actual
            {
                detail.push(format!("сон {}", format::duration_ru(minutes)));
            }
            state.set_home_stat_day_value(format!("{focus:.0} из 100").into());
            state.set_home_stat_day_hint(
                format!("Привычки: {done_count} из {due_count} · фокус дня").into(),
            );
            state.set_home_stat_day_detail(detail.join(" · ").into());
        }
        if settings.home_card_shown("stats_week") || settings.home_card_shown("stats_month") {
            let stat_text = |days: u64| -> (String, String, String) {
                let start = today - chrono::Days::new(days - 1);
                let mut due_total = 0_u32;
                let mut done_total = 0_u32;
                let mut active_days = 0_u32;
                let mut done_days = 0_u32;
                if let Ok(range) = DateRange::new(start, today)
                    && let Ok(calendar) = self.services.calendar.range(range)
                {
                    for day in &calendar.days {
                        let summary = day.summary;
                        if summary.due_habits == 0 {
                            continue;
                        }
                        active_days += 1;
                        due_total = due_total.saturating_add(summary.due_habits);
                        let done = summary.completed_habits.min(summary.due_habits);
                        done_total = done_total.saturating_add(done);
                        if done >= summary.due_habits {
                            done_days += 1;
                        }
                    }
                }
                let detail = if active_days == 0 {
                    format!("С планом дней: 0 · выполнено {done_total}")
                } else {
                    format!("Выполнено {done_total} из {due_total} · полных дней {done_days}")
                };
                let value = if due_total == 0 {
                    "Мало данных".to_owned()
                } else {
                    format!(
                        "{:.0}% привычек",
                        f64::from(done_total) / f64::from(due_total) * 100.0
                    )
                };
                let hint = format!("За {days} дн. · активных дней {active_days}");
                (value, hint, detail)
            };
            if settings.home_card_shown("stats_week") {
                let (value, hint, detail) = stat_text(7);
                state.set_home_stat_week_value(value.into());
                state.set_home_stat_week_hint(hint.into());
                state.set_home_stat_week_detail(detail.into());
            }
            if settings.home_card_shown("stats_month") {
                let (value, hint, detail) = stat_text(30);
                state.set_home_stat_month_value(value.into());
                state.set_home_stat_month_hint(hint.into());
                state.set_home_stat_month_detail(detail.into());
            }
        }

        // ---- reminders & upcoming habits ---------------------------------
        if settings.home_card_shown("reminders") || settings.home_card_shown("upcoming_habits") {
            let habit_rule = &settings.notifications.habit_reminders;
            let mut habit_reminders: Vec<(chrono::NaiveTime, String, bool)> = Vec::new();
            if habit_rule.active_on(today) {
                for item in board {
                    if let Some(time) = item.habit.reminder.or(habit_rule.time) {
                        habit_reminders.push((
                            time,
                            item.habit.name.as_str().to_owned(),
                            item.is_completed(),
                        ));
                    }
                }
            }
            habit_reminders.sort_by_key(|(time, _, _)| *time);

            if settings.home_card_shown("upcoming_habits") {
                let rows: Vec<StatLineRow> = habit_reminders
                    .iter()
                    .map(|(time, name, completed)| StatLineRow {
                        label: format::time_hm(*time, settings.time_format).into(),
                        value: name.clone().into(),
                        hint: if *completed {
                            "выполнено".into()
                        } else if *time < now_time {
                            "время прошло".into()
                        } else {
                            "запланировано".into()
                        },
                    })
                    .collect();
                state.set_home_upcoming(ModelRc::new(VecModel::from(rows)));
                state.set_home_upcoming_empty(if settings.notifications_enabled {
                    "На сегодня нет привычек с напоминанием.".into()
                } else {
                    "Уведомления выключены в настройках.".into()
                });
            }

            if settings.home_card_shown("reminders") {
                let mut upcoming: Vec<(chrono::NaiveTime, String)> = Vec::new();
                if settings.notifications_enabled {
                    for (time, name, completed) in &habit_reminders {
                        if !completed && *time >= now_time {
                            upcoming.push((*time, name.clone()));
                        }
                    }
                    let also = |rule: &NotificationRule, enabled: bool, label: &str| {
                        if enabled
                            && rule.active_on(today)
                            && let Some(time) = rule.time
                            && time >= now_time
                        {
                            Some((time, label.to_owned()))
                        } else {
                            None
                        }
                    };
                    let rules = &settings.notifications;
                    if let Some(item) =
                        also(&rules.unfinished_reminder, true, "Незакрытые привычки")
                    {
                        upcoming.push(item);
                    }
                    if let Some(item) = also(
                        &rules.sleep_reminder,
                        features.sleep,
                        "Напоминание перед сном",
                    ) {
                        upcoming.push(item);
                    }
                    if let Some(item) = also(
                        &rules.wake_reminder,
                        features.sleep,
                        "Напоминание о пробуждении",
                    ) {
                        upcoming.push(item);
                    }
                    if let Some(item) = also(
                        &rules.progress_update,
                        features.insights,
                        "Прогресс за период",
                    ) {
                        upcoming.push(item);
                    }
                    if let Some(item) = also(&rules.weekly_report, features.review, "Итоги недели")
                    {
                        upcoming.push(item);
                    }
                }
                upcoming.sort_by_key(|(time, _)| *time);
                let (next, hint) = if !settings.notifications_enabled {
                    (
                        "Уведомления выключены".to_owned(),
                        "Включите их в Настройки → Уведомления.".to_owned(),
                    )
                } else if let Some((time, label)) = upcoming.first() {
                    (
                        format!(
                            "{} · {}",
                            format::time_hm(*time, settings.time_format),
                            label
                        ),
                        "Напоминания показываются, пока приложение открыто.".to_owned(),
                    )
                } else {
                    (
                        "На сегодня напоминаний больше нет".to_owned(),
                        "Напоминания показываются, пока приложение открыто.".to_owned(),
                    )
                };
                state.set_home_reminders_next(next.into());
                state.set_home_reminders_hint(hint.into());
            }
        }

        // ---- overall progress --------------------------------------------
        if settings.home_card_shown("overall_progress") {
            if let Some(value) = overall {
                let average = value.average;
                state.set_home_overall_value(
                    average
                        .map_or_else(|| "—".to_owned(), |score| format!("{score:.0}/100"))
                        .into(),
                );
                state.set_home_overall_percent(
                    average.map_or(0, |score| score.round().clamp(0.0, 100.0) as i32),
                );
                state.set_home_overall_hint(
                    format!(
                        "Средняя продуктивность за {} дн. с данными",
                        value.days_with_data
                    )
                    .into(),
                );
            } else {
                state.set_home_overall_value("—".into());
                state.set_home_overall_percent(0);
                state.set_home_overall_hint("Пока мало данных для оценки.".into());
            }
        }

        // ---- sleep cards --------------------------------------------------
        let latest_night: Option<&SleepRecord> = sleep_history
            .iter()
            .filter(|record| record.kind == SleepKind::Night)
            .max_by_key(|record| record.date)
            .or(today_night);
        let latest_night_date = sleep_history
            .iter()
            .filter(|record| record.kind == SleepKind::Night)
            .map(|record| record.date)
            .max()
            .or_else(|| today_night.map(|record| record.date));
        let latest_sleep_actual: Option<u32> = latest_night_date.map(|date| {
            sleep_history
                .iter()
                .filter(|record| record.date == date && record.kind == SleepKind::Night)
                .fold(0_u32, |acc, record| {
                    acc.saturating_add(record.actual_sleep_minutes())
                })
        });
        if settings.home_card_shown("sleep_duration") {
            let (value, hint) = latest_night.map_or_else(
                || ("—".to_owned(), "Нет записи о ночном сне".to_owned()),
                |record| {
                    (
                        format::duration_ru(
                            latest_sleep_actual.unwrap_or_else(|| record.actual_sleep_minutes()),
                        ),
                        format!(
                            "Последний ночной сон · {}",
                            format::date_with_format(record.date, settings.date_format)
                        ),
                    )
                },
            );
            state.set_home_sleep_duration(value.into());
            state.set_home_sleep_duration_hint(hint.into());
        }
        if settings.home_card_shown("sleep_wake") {
            let (value, hint) = latest_night.map_or_else(
                || ("—".to_owned(), "Нет записи о пробуждении".to_owned()),
                |record| {
                    (
                        format::datetime_hm(&record.wake_time, settings.time_format),
                        format!(
                            "Последнее пробуждение · {}",
                            format::date_with_format(record.date, settings.date_format)
                        ),
                    )
                },
            );
            state.set_home_sleep_wake(value.into());
            state.set_home_sleep_wake_hint(hint.into());
        }
        if settings.home_card_shown("sleep_recommended") {
            let goal = settings.sleep_goal_minutes;
            if goal == 0 {
                state.set_home_sleep_goal_value("Цель сна выключена".into());
                state.set_home_sleep_goal_hint("Задайте её в Настройки → Сон.".into());
                state.set_home_sleep_goal_met(false);
            } else {
                let last = latest_sleep_actual.unwrap_or(0);
                state.set_home_sleep_goal_value(format::duration_ru(goal).into());
                state.set_home_sleep_goal_met(last >= goal);
                let hint = if latest_night.is_none() {
                    "Рекомендуемая продолжительность сна".to_owned()
                } else if last >= goal {
                    "Цель достигнута в последнюю ночь".to_owned()
                } else {
                    format!(
                        "В последнюю ночь не хватило {}",
                        format::duration_ru(goal - last)
                    )
                };
                state.set_home_sleep_goal_hint(hint.into());
            }
        }
        if settings.home_card_shown("sleep_time_left") {
            let planned = settings.sleep.bedtime_on(weekday);
            let (value, hint) = match (
                planned,
                settings.sleep.minutes_until_bedtime(now_time, weekday),
            ) {
                (Some(bed), Some(minutes)) => {
                    let bed_min = i64::from(bed.hour() * 60 + bed.minute());
                    let now_min = i64::from(now_time.hour() * 60 + now_time.minute());
                    let value = if now_min >= bed_min && now_min < bed_min + 120 {
                        "Пора спать".to_owned()
                    } else if minutes >= 60 {
                        format!("{} ч {} мин", minutes / 60, minutes % 60)
                    } else {
                        format!("{minutes} мин")
                    };
                    (
                        value,
                        format!(
                            "До планового отбоя · {}",
                            format::time_hm(bed, settings.time_format)
                        ),
                    )
                }
                _ => (
                    "Расписание не задано".to_owned(),
                    "Укажите время отбоя в Настройки → Сон.".to_owned(),
                ),
            };
            state.set_home_sleep_left(value.into());
            state.set_home_sleep_left_hint(hint.into());
        }
        if settings.home_card_shown("nap_info") {
            let naps: Vec<&SleepRecord> = sleep_history
                .iter()
                .filter(|record| record.date == today && record.kind == SleepKind::Nap)
                .collect();
            let total: u32 = naps
                .iter()
                .map(|record| record.actual_sleep_minutes())
                .fold(0_u32, u32::saturating_add);
            let value = if naps.is_empty() {
                "Нет записи".to_owned()
            } else if naps.len() > 1 {
                format!("{} · {} раза", format::duration_ru(total), naps.len())
            } else {
                format::duration_ru(total)
            };
            let goal = settings.sleep.nap_goal_minutes;
            let hint = if goal > 0 {
                format!("Цель дневного сна: {} · сегодня", format::duration_ru(goal))
            } else {
                "Дневной сон за сегодня".to_owned()
            };
            state.set_home_nap_summary(value.into());
            state.set_home_nap_hint(hint.into());
        }
        if settings.home_card_shown("sleep_chart") {
            let indigo = theme.get_indigo();
            let start = today - chrono::Days::new(6);
            let mut bars = Vec::with_capacity(7);
            let mut with_data = 0_u32;
            let mut total_minutes = 0_u32;
            for offset in 0..7_u64 {
                let Some(day) = start.checked_add_days(chrono::Days::new(offset)) else {
                    continue;
                };
                let day_records: Vec<&SleepRecord> = sleep_history
                    .iter()
                    .filter(|record| record.date == day && record.kind == SleepKind::Night)
                    .collect();
                let minutes = if day_records.is_empty() {
                    None
                } else {
                    Some(day_records.iter().fold(0_u32, |acc, record| {
                        acc.saturating_add(record.actual_sleep_minutes())
                    }))
                };
                if let Some(value) = minutes {
                    with_data += 1;
                    total_minutes = total_minutes.saturating_add(value);
                }
                bars.push(ChartBar {
                    label: day.day().to_string().into(),
                    value: minutes.map_or(0, |value| {
                        ((f64::from(value) / 720.0) * 100.0)
                            .round()
                            .clamp(0.0, 100.0) as i32
                    }),
                    color: indigo,
                    missing: minutes.is_none(),
                });
            }
            state.set_home_sleep_bars(ModelRc::new(VecModel::from(bars)));
            state.set_home_sleep_chart_hint(
                if with_data == 0 {
                    "Нет записей за последние 7 дней.".to_owned()
                } else {
                    format!(
                        "Средний сон за 7 дней: {}",
                        format::duration_ru(total_minutes.checked_div(with_data).unwrap_or(0))
                    )
                }
                .into(),
            );
        }
    }
}

/// Formats a local timestamp using the 12/24-hour preference (used by tests).
#[allow(dead_code)]
pub(super) fn format_local_time(value: &DateTime<FixedOffset>, settings: &AppSettings) -> String {
    format::datetime_hm(value, settings.time_format)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metadata_covers_every_home_card_and_analytics_block() {
        for id in habits_domain::settings::HOME_CARDS {
            let meta = home_card_meta(id);
            assert!(!meta.label.is_empty(), "home card {id} label");
            assert!(!meta.hint.is_empty(), "home card {id} hint");
            assert!(meta.icon >= 0 && meta.icon <= 20, "home card {id} icon");
        }
        assert_eq!(HOME_META.len(), habits_domain::settings::HOME_CARDS.len());
        for id in habits_domain::settings::ANALYTICS_BLOCKS {
            let meta = analytics_block_meta(id);
            assert!(!meta.label.is_empty(), "analytics block {id} label");
            assert!(!meta.hint.is_empty(), "analytics block {id} hint");
        }
        assert_eq!(
            ANALYTICS_META.len(),
            habits_domain::settings::ANALYTICS_BLOCKS.len()
        );
    }
}
