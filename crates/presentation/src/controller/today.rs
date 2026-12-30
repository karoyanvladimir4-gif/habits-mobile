//! Today screen: habit ticks, step progress, day score, sleep, naps, time
//! tracking with a live timer, reminders.

use std::rc::Rc;

use chrono::{Datelike as _, NaiveDate, NaiveTime, TimeZone as _};
use habits_analytics::productivity::ProductivityBand;
use habits_analytics::sleep_stats::sleep_stats;
use habits_analytics::time_distribution::time_distribution;
use habits_application::{LogSleep, OverallProductivity, TodayHabit};
use habits_domain::habit::HabitLevel;
use habits_domain::habit_entry::HabitEntry;
use habits_domain::ids::{HabitId, TimeEntryId};
use habits_domain::notification::Notification;
use habits_domain::range::DateRange;
use habits_domain::settings::ActiveTimer;
use habits_domain::sleep::{SleepKind, SleepRecord};
use habits_domain::time_entry::{TimeCategory, TimeEntry};
use slint::{ComponentHandle as _, ModelRc, VecModel};

use super::{AppController, UndoAction, fail, hex_color, parse_id, toast, toast_undo};
use crate::format;
use crate::{Actions, AppState, AppWindow, HabitRow, TimeRow};

fn percent(part: u32, total: u32) -> i32 {
    if total == 0 {
        return 0;
    }
    ((f64::from(part) / f64::from(total)) * 100.0)
        .round()
        .clamp(0.0, 100.0) as i32
}

/// Routine slot as shown in the habit line ("Утро · ежедневно").
pub(super) fn routine_prefix(routine: &str) -> &'static str {
    match routine {
        "morning" => "Утро",
        "day" => "День",
        "evening" => "Вечер",
        _ => "",
    }
}

/// Builds one Today/quick-panel row from a board item. Shared by the Today
/// screen and the quick-capture panel so both always agree.
pub(super) fn today_habit_row_on(item: &TodayHabit, date: chrono::NaiveDate) -> HabitRow {
    let habit = &item.habit;
    let target_for = habit.target_for(date);
    let target = if item.skipped {
        "пропуск".to_owned()
    } else if habit.negative {
        match &item.entry {
            Some(entry) if entry.completed => "чистый день".to_owned(),
            Some(_) => "срыв".to_owned(),
            None => "отметить".to_owned(),
        }
    } else {
        match &item.entry {
            Some(entry) if !entry.completed => format!(
                "{} / {}",
                format::number_ru(entry.amount),
                format::target_ru(target_for, &habit.unit)
            ),
            _ => format::target_ru(target_for, &habit.unit),
        }
    };
    let level = if item.skipped || habit.negative {
        0
    } else {
        match &item.entry {
            Some(entry) if entry.completed => {
                if habit
                    .stretch_amount
                    .is_some_and(|stretch| entry.amount >= stretch)
                {
                    4
                } else {
                    3
                }
            }
            Some(entry) if entry.amount > 0.0 => match habit.level_for(date, entry.amount) {
                HabitLevel::Minimum => 2,
                HabitLevel::Partial => 1,
                _ => 0,
            },
            _ => 0,
        }
    };
    let amount = item.entry.as_ref().map_or(0.0, |entry| entry.amount);
    let can_decrement = !habit.negative
        && !item.skipped
        && item.entry.as_ref().is_some_and(|entry| entry.amount > 0.0);
    let can_minimum = !habit.negative
        && !item.skipped
        && !item.is_completed()
        && habit.min_amount.is_some_and(|min| amount < min);
    let routine = routine_prefix(&habit.routine);
    let schedule_text = format::schedule_ru(&habit.schedule);
    let schedule = if routine.is_empty() {
        schedule_text
    } else {
        format!("{routine} · {schedule_text}")
    };
    HabitRow {
        id: habit.id.to_string().into(),
        name: habit.name.to_string().into(),
        schedule: schedule.into(),
        target: target.into(),
        streak: if item.current_streak > 0 {
            format::streak_ru(item.current_streak, item.streak_unit).into()
        } else {
            slint::SharedString::new()
        },
        done: item.is_completed(),
        skipped: item.skipped,
        color: hex_color(&habit.color),
        icon: i32::try_from(habit.icon).unwrap_or(0),
        can_increment: !habit.negative
            && !item.skipped
            && (target_for > 1.0 || habit.stretch_amount.is_some()),
        level,
        can_decrement,
        can_minimum,
        minimum: habit
            .min_amount
            .map_or_else(String::new, |min| format!("мин {}", format::number_ru(min)))
            .into(),
        can_lapse: habit.negative && !item.skipped,
    }
}

impl AppController {
    pub(super) fn bind_today(self: &Rc<Self>, actions: &Actions) {
        {
            let this = Rc::clone(self);
            actions.on_toggle_habit(move |id| this.toggle_habit(id.as_str()));
        }
        {
            let this = Rc::clone(self);
            actions.on_increment_habit(move |id| this.increment_habit(id.as_str()));
        }
        {
            let this = Rc::clone(self);
            actions.on_decrement_habit(move |id| this.decrement_habit(id.as_str()));
        }
        {
            let this = Rc::clone(self);
            actions.on_mark_minimum_habit(move |id| this.mark_minimum_habit(id.as_str()));
        }
        {
            let this = Rc::clone(self);
            actions.on_log_lapse_habit(move |id| this.log_lapse_habit(id.as_str()));
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_compact_cards(move || this.toggle_compact_cards());
        }
        {
            let this = Rc::clone(self);
            actions.on_open_sleep_form(move || this.open_sleep_form());
        }
        {
            let this = Rc::clone(self);
            actions.on_save_sleep(move || this.save_sleep());
        }
        {
            let this = Rc::clone(self);
            actions.on_cancel_sleep(move || this.cancel_sleep());
        }
        {
            let this = Rc::clone(self);
            actions.on_set_sleep_quality(move |value| this.set_sleep_quality(value));
        }
        {
            let this = Rc::clone(self);
            actions.on_delete_sleep(move || this.delete_sleep());
        }
        {
            let this = Rc::clone(self);
            actions.on_open_nap_form(move || this.open_nap_form());
        }
        {
            let this = Rc::clone(self);
            actions.on_save_nap(move || this.save_nap());
        }
        {
            let this = Rc::clone(self);
            actions.on_cancel_nap(move || this.cancel_nap());
        }
        {
            let this = Rc::clone(self);
            actions.on_set_nap_quality(move |value| this.set_nap_quality(value));
        }
        {
            let this = Rc::clone(self);
            actions.on_delete_nap(move || this.delete_nap());
        }
        {
            let this = Rc::clone(self);
            actions.on_add_time(move || this.add_time());
        }
        {
            let this = Rc::clone(self);
            actions.on_delete_time(move |id| this.delete_time(id.as_str()));
        }
        {
            let this = Rc::clone(self);
            actions.on_set_time_category(move |category| this.set_time_category(category));
        }
        {
            let this = Rc::clone(self);
            actions.on_start_timer(move || this.start_timer());
        }
        {
            let this = Rc::clone(self);
            actions.on_stop_timer(move || this.stop_timer());
        }
        {
            let this = Rc::clone(self);
            actions.on_cancel_timer(move || this.cancel_timer());
        }
        {
            let this = Rc::clone(self);
            actions.on_set_time_minutes_preset(move |minutes| {
                this.set_time_minutes_preset(minutes);
            });
        }
        {
            let this = Rc::clone(self);
            actions.on_pick_recent_activity(move |activity| {
                this.pick_recent_activity(activity.as_str());
            });
        }
        {
            let this = Rc::clone(self);
            actions.on_edit_time(move |id| this.edit_time(id.as_str()));
        }
        {
            let this = Rc::clone(self);
            actions.on_cancel_time_edit(move || this.cancel_time_edit());
        }
        {
            let this = Rc::clone(self);
            actions.on_open_journal(move || this.open_journal());
        }
        {
            let this = Rc::clone(self);
            actions.on_dismiss_notification(move || this.dismiss_notification());
        }
        {
            let this = Rc::clone(self);
            actions.on_snooze_notification(move || this.snooze_notification());
        }
        {
            let this = Rc::clone(self);
            actions.on_complete_notification(move || this.complete_notification());
        }
        {
            let this = Rc::clone(self);
            actions.on_skip_notification(move || this.skip_notification());
        }
        {
            let this = Rc::clone(self);
            actions.on_complete_all_habits(move || this.complete_all_habits());
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_hide_completed(move || this.toggle_hide_completed());
        }
        {
            let this = Rc::clone(self);
            actions.on_pause_timer(move || this.pause_timer());
        }
        {
            let this = Rc::clone(self);
            actions.on_resume_timer(move || this.resume_timer());
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_pomodoro(move || this.toggle_pomodoro());
        }
        {
            let this = Rc::clone(self);
            actions.on_quick_add_note(move || this.quick_add_note());
        }
        {
            let this = Rc::clone(self);
            actions.on_open_quick_panel(move || this.open_quick_panel());
        }
        {
            let this = Rc::clone(self);
            actions.on_close_quick_panel(move || this.close_quick_panel());
        }
        {
            let this = Rc::clone(self);
            actions.on_quick_add_time(move || this.quick_add_time());
        }
        {
            let this = Rc::clone(self);
            actions.on_quick_toggle_habit(move |id| this.quick_toggle_habit(id.as_str()));
        }
        {
            let this = Rc::clone(self);
            actions.on_set_quick_time_category(move |category| {
                if let Some(ui) = this.ui() {
                    ui.global::<AppState>().set_quick_time_category(category);
                }
            });
        }
    }

    #[allow(clippy::format_push_string)]
    pub(super) fn refresh_today(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let today = self.today();
        let week_start = self.week_start();
        let settings = self.state.borrow().settings.clone();
        let features = settings.features.clone();
        self.refresh_header(&ui);
        let state = ui.global::<AppState>();

        // ---- habits -------------------------------------------------------
        let mut board: Vec<TodayHabit> = Vec::new();
        match self.services.habits.today(today, week_start) {
            Ok(items) => {
                let rows: Vec<HabitRow> = items
                    .iter()
                    .filter(|item| !(settings.hide_completed_today && item.is_completed()))
                    .map(|item| today_habit_row_on(item, today))
                    .collect();
                let done = items.iter().filter(|item| item.is_completed()).count();
                state.set_habits_summary(format!("{done} из {} отмечено", items.len()).into());
                state.set_habits_progress(format!("{done} / {}", items.len()).into());
                state.set_today_habits(ModelRc::new(VecModel::from(rows)));
                board = items;
            }
            Err(error) => fail(&ui, error.user_message()),
        }
        self.refresh_week_pulse(&ui, today);
        state.set_hide_completed(settings.hide_completed_today);
        state.set_pomodoro_enabled(settings.pomodoro && settings.features.pomodoro);
        state.set_pomodoro_label(format!("Помидор {} мин", settings.pomodoro_minutes).into());

        // ---- focus of the day --------------------------------------------
        let mut today_score: Option<f64> = None;
        if let Ok(snapshot) = self.services.insights.day(today) {
            let score = snapshot.productivity;
            today_score = Some(score.total);
            state.set_today_score(score.total.round().clamp(0.0, 100.0) as i32);
            state.set_today_score_label(format!("{:.0}", score.total).into());
            state.set_today_score_hint("0–100: привычки, время и сон вместе.".into());
            state.set_today_habit_part(score.habit_component.unwrap_or(0.0).round() as i32);
            state.set_today_time_part(score.time_component.unwrap_or(0.0).round() as i32);
            state.set_today_sleep_part(score.sleep_component.unwrap_or(0.0).round() as i32);
        }

        // ---- sleep & naps: only queried when the sleep module is on -------
        let mut sleep_history: Vec<SleepRecord> = Vec::new();
        let mut today_night: Option<SleepRecord> = None;
        if features.sleep {
            let goal = settings.sleep_goal_minutes;
            let goal_text = |minutes: Option<u32>| -> (String, bool) {
                if goal == 0 {
                    return ("Цель сна выключена".to_owned(), false);
                }
                let target = format::duration_ru(goal);
                match minutes {
                    Some(value) if value >= goal => (format!("Цель {target} · выполнено"), true),
                    Some(value) => (
                        format!(
                            "Цель {target} · осталось {}",
                            format::duration_ru(goal - value)
                        ),
                        false,
                    ),
                    None => (format!("Цель {target} · пока нет записи"), false),
                }
            };
            // History of the last 30 days covers consistency, the rolling debt
            // window (7–30 days) and charts.
            sleep_history = DateRange::new(today - chrono::Days::new(29), today)
                .ok()
                .and_then(|range| self.services.sleep.history(range).ok())
                .unwrap_or_default();
            let consistency = sleep_stats(&sleep_history).consistency_score;
            let today_actual_sleep: Option<u32> = {
                let today_nights: Vec<&SleepRecord> = sleep_history
                    .iter()
                    .filter(|record| record.date == today && record.kind == SleepKind::Night)
                    .collect();
                if today_nights.is_empty() {
                    None
                } else {
                    Some(today_nights.iter().fold(0_u32, |sum, record| {
                        sum.saturating_add(record.actual_sleep_minutes())
                    }))
                }
            };
            if goal > 0 {
                let days = settings.sleep.rolling_debt_days.clamp(7, 30);
                if let Some(report) = habits_analytics::sleep_stats::rolling_sleep_debt_report(
                    &sleep_history,
                    today,
                    days,
                    goal,
                ) {
                    let debt = report.debt_minutes;
                    let coverage = format!(" · ночей: {} из {days}", report.recorded_nights);
                    let label = if debt > 0 {
                        format!(
                            "Недосып за {} ночей: {}{coverage}",
                            report.recorded_nights,
                            format::duration_ru(u32::try_from(debt).unwrap_or(0))
                        )
                    } else {
                        format!(
                            "Запас сна за {} ночей: +{}{coverage}",
                            report.recorded_nights,
                            format::duration_ru(u32::try_from(-debt).unwrap_or(0))
                        )
                    };
                    state.set_sleep_debt_label(label.into());
                } else {
                    state.set_sleep_debt_label("".into());
                }
            } else {
                state.set_sleep_debt_label("".into());
            }
            match self.services.sleep.night(today) {
                Ok(Some(record)) => {
                    state.set_sleep_last_night(
                        format::duration_ru(
                            today_actual_sleep.unwrap_or_else(|| record.actual_sleep_minutes()),
                        )
                        .into(),
                    );
                    state.set_sleep_quality(i32::from(record.quality.value()));
                    state.set_sleep_has_record(true);
                    state.set_sleep_bedtime(
                        format::datetime_hm(&record.bedtime, settings.time_format).into(),
                    );
                    state.set_sleep_wake(
                        format::datetime_hm(&record.wake_time, settings.time_format).into(),
                    );
                    let mut window_label = format!(
                        "{} – {}",
                        format::datetime_hm(&record.bedtime, settings.time_format),
                        format::datetime_hm(&record.wake_time, settings.time_format)
                    );
                    if settings.sleep.show_latency && record.latency_minutes > 0 {
                        window_label.push_str(&format!(
                            " · засыпание {} мин · эффективность {:.0}%",
                            record.latency_minutes,
                            record.efficiency_percent()
                        ));
                    }
                    if settings.sleep.show_factors && !record.factors.is_empty() {
                        window_label
                            .push_str(&format!(" · факторы: {}", record.factors.join(", ")));
                    }
                    state.set_sleep_window_label(window_label.into());
                    state.set_sleep_consistency(
                        consistency
                            .map_or_else(
                                || "стабильность: мало данных".to_owned(),
                                |value| format!("стабильность {value:.0}/100"),
                            )
                            .into(),
                    );
                    let (label, met) = goal_text(today_actual_sleep);
                    state.set_sleep_goal_label(label.into());
                    state.set_sleep_goal_met(met);
                    today_night = Some(record);
                }
                Ok(None) => {
                    state.set_sleep_last_night("Нет записи".into());
                    state.set_sleep_quality(0);
                    state.set_sleep_has_record(false);
                    state.set_sleep_window_label("".into());
                    state.set_sleep_consistency("Запишите сон, чтобы видеть стабильность.".into());
                    let (label, met) = goal_text(today_actual_sleep);
                    state.set_sleep_goal_label(label.into());
                    state.set_sleep_goal_met(met);
                }
                Err(error) => fail(&ui, error.user_message()),
            }
            let last_wake = sleep_history
                .iter()
                .filter(|record| record.kind == SleepKind::Night)
                .max_by_key(|record| record.date)
                .map(|record| format::datetime_hm(&record.wake_time, settings.time_format))
                .unwrap_or_default();
            state.set_sleep_last_wake_label(last_wake.into());

            // Daytime naps: all periods of today (one or several).
            let naps = self.services.sleep.naps_on(today).unwrap_or_default();
            if naps.is_empty() {
                state.set_nap_exists(false);
                state.set_nap_summary("".into());
            } else {
                let total_minutes: u32 = naps
                    .iter()
                    .map(SleepRecord::actual_sleep_minutes)
                    .fold(0_u32, u32::saturating_add);
                let mut summary = format!("Дневной сон: {}", format::duration_ru(total_minutes));
                if settings.sleep.show_bedtime || settings.sleep.show_wake {
                    if naps.len() == 1 {
                        let nap = &naps[0];
                        if settings.sleep.show_bedtime && settings.sleep.show_wake {
                            summary.push_str(&format!(
                                " · {}–{}",
                                format::datetime_hm(&nap.bedtime, settings.time_format),
                                format::datetime_hm(&nap.wake_time, settings.time_format)
                            ));
                        } else if settings.sleep.show_wake {
                            summary.push_str(&format!(
                                " · до {}",
                                format::datetime_hm(&nap.wake_time, settings.time_format)
                            ));
                        } else {
                            summary.push_str(&format!(
                                " · с {}",
                                format::datetime_hm(&nap.bedtime, settings.time_format)
                            ));
                        }
                    } else {
                        summary.push_str(&format!(" · {} раза", naps.len()));
                    }
                }
                state.set_nap_exists(true);
                state.set_nap_summary(summary.into());
            }
        } else {
            // Sleep tracking is off: clear every sleep-dependent tile and
            // close any half-open sleep form. Historical data stays in the DB.
            state.set_sleep_last_night("Учёт сна выключен".into());
            state.set_sleep_quality(0);
            state.set_sleep_has_record(false);
            state.set_sleep_consistency("".into());
            state.set_sleep_goal_label("".into());
            state.set_sleep_goal_met(false);
            state.set_sleep_debt_label("".into());
            state.set_sleep_window_label("".into());
            state.set_sleep_last_wake_label("".into());
            state.set_nap_exists(false);
            state.set_nap_summary("".into());
            state.set_show_sleep_form(false);
            state.set_show_nap_form(false);
        }

        // ---- journal ------------------------------------------------------
        if features.journal {
            match self.services.journal.get(today) {
                Ok(Some(entry)) => {
                    state.set_journal_excerpt(format::journal_excerpt(&entry.content).into());
                }
                Ok(None) => state.set_journal_excerpt("Записей пока нет.".into()),
                Err(error) => fail(&ui, error.user_message()),
            }
        } else {
            state.set_journal_excerpt("Дневник отключён в настройках.".into());
        }

        // ---- overall productivity across the whole history ----------------
        let mut overall: Option<OverallProductivity> = None;
        let needs_overall = settings.home_card_shown("balance")
            || settings.home_card_shown("overall_progress")
            || settings.home_card_shown("daily_goals");
        if needs_overall {
            match self.services.insights.overall_productivity() {
                Ok(value) => {
                    apply_overall_productivity(&state, &value);
                    overall = Some(value);
                }
                Err(error) => fail(&ui, error.user_message()),
            }
        }

        // ---- time tracking: one query for today and the last 7 days --------
        let mut week_entries: Vec<TimeEntry> = Vec::new();
        if features.time_tracking {
            let week_range = DateRange::new(today - chrono::Days::new(6), today);
            week_entries = match week_range
                .map_err(|error| error.to_string())
                .and_then(|range| {
                    self.services
                        .time
                        .entries(range)
                        .map_err(|error| error.to_string())
                }) {
                Ok(entries) => entries,
                Err(message) => {
                    fail(&ui, message);
                    Vec::new()
                }
            };
            let today_entries: Vec<TimeEntry> = week_entries
                .iter()
                .filter(|entry| entry.date == today)
                .cloned()
                .collect();
            let distribution = time_distribution(&today_entries);
            let total = distribution.total_minutes;
            state.set_time_useful_label(
                format!(
                    "Полезно {}",
                    format::minutes_hhmm(distribution.useful_minutes)
                )
                .into(),
            );
            state.set_time_neutral_label(
                format!(
                    "Нейтрально {}",
                    format::minutes_hhmm(distribution.neutral_minutes)
                )
                .into(),
            );
            state.set_time_wasted_label(
                format!(
                    "Бесполезно {}",
                    format::minutes_hhmm(distribution.wasted_minutes)
                )
                .into(),
            );
            let useful = percent(distribution.useful_minutes, total);
            let neutral = percent(distribution.neutral_minutes, total).min(100 - useful);
            let wasted = if total == 0 {
                0
            } else {
                100 - useful - neutral
            };
            state.set_time_useful_pct(useful);
            state.set_time_neutral_pct(neutral);
            state.set_time_wasted_pct(wasted);

            if settings.useful_minutes_goal == 0 {
                state.set_time_goal_label("Цель полезного времени выключена".into());
                state.set_time_goal_pct(0);
                state.set_time_goal_met(false);
            } else {
                let goal = settings.useful_minutes_goal;
                state.set_time_goal_label(
                    format!(
                        "Цель полезного времени · {} из {goal} мин",
                        distribution.useful_minutes
                    )
                    .into(),
                );
                state.set_time_goal_pct(percent(distribution.useful_minutes, goal));
                state.set_time_goal_met(distribution.useful_minutes >= goal);
            }
            let week_distribution = time_distribution(&week_entries);
            state.set_time_week_summary(
                format!(
                    "За 7 дней — полезно {}, бесполезно {}",
                    format::minutes_hhmm(week_distribution.useful_minutes),
                    format::minutes_hhmm(week_distribution.wasted_minutes)
                )
                .into(),
            );
            if settings.weekly_useful_goal_minutes > 0 {
                state.set_time_weekly_goal(
                    format!(
                        "Цель недели: полезно {} из {} мин",
                        week_distribution.useful_minutes, settings.weekly_useful_goal_minutes
                    )
                    .into(),
                );
            } else {
                state.set_time_weekly_goal("".into());
            }
            if settings.wasted_limit_minutes > 0
                && distribution.wasted_minutes > settings.wasted_limit_minutes
            {
                state.set_time_limit_warning(
                    format!(
                        "Лимит бесполезного времени превышен: {} из {} мин",
                        distribution.wasted_minutes, settings.wasted_limit_minutes
                    )
                    .into(),
                );
            } else {
                state.set_time_limit_warning("".into());
            }

            let rows: Vec<TimeRow> = today_entries
                .iter()
                .map(|entry| TimeRow {
                    id: entry.id.to_string().into(),
                    activity: entry.activity.clone().into(),
                    minutes: format!("{} мин", entry.minutes.value()).into(),
                    category: match entry.category {
                        TimeCategory::Useful => 0,
                        TimeCategory::Neutral => 1,
                        TimeCategory::Wasted => 2,
                    },
                })
                .collect();
            state.set_time_entries(ModelRc::new(VecModel::from(rows)));

            // Recent activities: unique names from the last 7 days, newest first.
            let mut recent: Vec<slint::SharedString> = Vec::new();
            for entry in week_entries.iter().rev() {
                let label = format::truncate_chars(entry.activity.trim(), 14);
                if label.is_empty() || recent.iter().any(|item| item.as_str() == label) {
                    continue;
                }
                recent.push(label.into());
                if recent.len() >= 4 {
                    break;
                }
            }
            state.set_time_recent(ModelRc::new(VecModel::from(recent)));

            state.set_time_edit_mode(self.state.borrow().edit_time_id.is_some());
            if let Some(timer) = &settings.active_timer {
                let (label, _) = self.timer_label(timer);
                state.set_time_timer_running(true);
                state.set_time_timer_paused(timer.paused_at.is_some());
                state.set_time_timer_label(label.into());
            } else {
                state.set_time_timer_running(false);
                state.set_time_timer_paused(false);
                state.set_time_timer_label("".into());
            }
        } else {
            // Time tracking is off: no queries, clear the time tiles.
            state.set_time_useful_label("Полезно 0:00".into());
            state.set_time_neutral_label("Нейтрально 0:00".into());
            state.set_time_wasted_label("Бесполезно 0:00".into());
            state.set_time_useful_pct(0);
            state.set_time_neutral_pct(0);
            state.set_time_wasted_pct(0);
            state.set_time_goal_label("".into());
            state.set_time_goal_pct(0);
            state.set_time_goal_met(false);
            state.set_time_week_summary("".into());
            state.set_time_weekly_goal("".into());
            state.set_time_limit_warning("".into());
            state.set_time_entries(ModelRc::new(VecModel::from(Vec::<TimeRow>::new())));
            state.set_time_recent(ModelRc::new(VecModel::from(
                Vec::<slint::SharedString>::new(),
            )));
            state.set_time_edit_mode(false);
            state.set_time_timer_running(false);
            state.set_time_timer_paused(false);
            state.set_time_timer_label("".into());
        }

        // ---- optional home cards (only visible ones are computed) ---------
        self.refresh_home(
            &ui,
            &settings,
            today,
            &board,
            &week_entries,
            &sleep_history,
            today_night.as_ref(),
            overall.as_ref(),
            today_score,
        );

        // "Daily goals reached" notification (deduplicated per period).
        if state.get_home_daily_goals_pct() >= 100 {
            let message = "Все дневные цели на сегодня выполнены. Отличный ритм!";
            if let Ok(true) = self
                .services
                .reminders
                .notify_goal_reached(self.local_now(), message)
                && crate::android_native::has_notification_permission()
            {
                crate::android_native::show_event_notification(
                    "daily-goals",
                    "Дневные цели выполнены",
                    message,
                );
            }
        }

        // Publish today's habits to the Android home-screen widgets.
        let widget_rows: Vec<serde_json::Value> = board
            .iter()
            .map(|item| {
                serde_json::json!({
                    "id": item.habit.id.to_string(),
                    "name": item.habit.name.as_str(),
                    "done": item.is_completed(),
                })
            })
            .collect();
        let widget_json = serde_json::to_string(&widget_rows).unwrap_or_else(|_| "[]".to_owned());
        let small_text = format!(
            "{} · {}",
            state.get_habits_summary(),
            state.get_sleep_last_night()
        );
        crate::android_native::set_widget_data(&widget_json, &small_text);

        self.refresh_notifications(&ui);
    }

    pub(super) fn refresh_notifications(&self, ui: &AppWindow) {
        let settings = self.state.borrow().settings.clone();
        if settings.notifications_enabled {
            let _ = self.services.reminders.generate_due(self.local_now());
        }
        match self.services.reminders.pending(3) {
            Ok(mut items) => {
                // Disabled modules / rules never show reminders that were
                // queued earlier in the day.
                items.retain(|item| {
                    let key = item.dedupe_key.as_str();
                    if !settings.notifications_enabled {
                        return false;
                    }
                    if (key.starts_with("sleep:") || key.starts_with("wake:"))
                        && !settings.features.sleep
                    {
                        return false;
                    }
                    if key.starts_with("progress:") && !settings.features.insights {
                        return false;
                    }
                    if key.starts_with("weekly-report:") && !settings.features.review {
                        return false;
                    }
                    true
                });
                self.state
                    .borrow_mut()
                    .pending_notifications
                    .clone_from(&items);
                let state = ui.global::<AppState>();
                if let Some(first) = items.first() {
                    state.set_notification_title(first.title.clone().into());
                    state.set_notification_body(first.body.clone().into());
                    state.set_notification_can_act(notification_habit_id(first).is_some());
                } else {
                    state.set_notification_title("".into());
                    state.set_notification_body("".into());
                    state.set_notification_can_act(false);
                }
            }
            Err(error) => tracing::warn!(%error, "cannot load pending reminders"),
        }
    }

    /// Re-evaluates pending reminders after feature or rule changes.
    pub(super) fn refresh_notifications_now(&self, ui: &AppWindow) {
        self.refresh_notifications(ui);
    }

    fn toggle_habit(&self, id: &str) {
        let Some(ui) = self.ui() else {
            return;
        };
        let habit_id: HabitId = match parse_id(id, "habit") {
            Ok(value) => value,
            Err(message) => {
                fail(&ui, message);
                return;
            }
        };
        let today = self.today();
        let previous = self
            .services
            .habits
            .entry_for(habit_id, today)
            .ok()
            .flatten();
        let name = self
            .services
            .habits
            .get_habit(habit_id)
            .map_or_else(|_| "Привычка".to_owned(), |habit| habit.name.to_string());
        match self.services.habits.toggle_habit_with_offset(
            habit_id,
            today,
            Some(self.habit_offset_minutes()),
        ) {
            Ok(entry) => {
                let completed = entry.as_ref().is_some_and(|entry| entry.completed);
                let message = if completed {
                    let next = self
                        .services
                        .habits
                        .next_action_after(habit_id, today, self.week_start())
                        .ok()
                        .flatten();
                    match next {
                        Some(next) => format!("{name}: готово · далее: {}", next.name),
                        None => format!("{name}: готово"),
                    }
                } else if entry.is_some() {
                    format!("{name}: пропуск")
                } else {
                    format!("{name}: отметка снята")
                };
                self.feedback(completed, false);
                self.remember_habit_undo(habit_id, today, previous, &ui, &message);
                self.refresh_today();
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn increment_habit(&self, id: &str) {
        let Some(ui) = self.ui() else {
            return;
        };
        let habit_id: HabitId = match parse_id(id, "habit") {
            Ok(value) => value,
            Err(message) => {
                fail(&ui, message);
                return;
            }
        };
        let today = self.today();
        let previous = self
            .services
            .habits
            .entry_for(habit_id, today)
            .ok()
            .flatten();
        match self.services.habits.increment_habit_with_offset(
            habit_id,
            today,
            Some(self.habit_offset_minutes()),
        ) {
            Ok(entry) => {
                let name = self
                    .services
                    .habits
                    .get_habit(habit_id)
                    .map_or_else(|_| "Привычка".to_owned(), |habit| habit.name.to_string());
                let message = format!(
                    "{name}: {} {}",
                    format::number_ru(entry.amount),
                    if entry.completed {
                        "· готово"
                    } else {
                        ""
                    }
                );
                self.feedback(entry.completed, false);
                self.remember_habit_undo(habit_id, today, previous, &ui, message.trim());
                self.refresh_today();
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn decrement_habit(&self, id: &str) {
        let Some(ui) = self.ui() else {
            return;
        };
        let habit_id: HabitId = match parse_id(id, "habit") {
            Ok(value) => value,
            Err(message) => {
                fail(&ui, message);
                return;
            }
        };
        let today = self.today();
        let previous = self
            .services
            .habits
            .entry_for(habit_id, today)
            .ok()
            .flatten();
        match self.services.habits.decrement_habit(habit_id, today) {
            Ok(_) => {
                self.feedback(false, false);
                self.remember_habit_undo(habit_id, today, previous, &ui, "Количество уменьшено");
                self.refresh_today();
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn mark_minimum_habit(&self, id: &str) {
        let Some(ui) = self.ui() else {
            return;
        };
        let habit_id: HabitId = match parse_id(id, "habit") {
            Ok(value) => value,
            Err(message) => {
                fail(&ui, message);
                return;
            }
        };
        let today = self.today();
        let previous = self
            .services
            .habits
            .entry_for(habit_id, today)
            .ok()
            .flatten();
        match self.services.habits.log_minimum_habit_with_offset(
            habit_id,
            today,
            Some(self.habit_offset_minutes()),
        ) {
            Ok(entry) => {
                let message = format!(
                    "Минимум засчитан: {} {}",
                    format::number_ru(entry.amount),
                    self.services
                        .habits
                        .get_habit(habit_id)
                        .map_or_else(|_| String::new(), |habit| habit.unit.clone())
                );
                self.feedback(false, false);
                self.remember_habit_undo(habit_id, today, previous, &ui, message.trim());
                self.refresh_today();
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    /// Records a lapse for a habit to give up (resets the clean-day streak),
    /// with undo available in the toast.
    fn log_lapse_habit(&self, id: &str) {
        let Some(ui) = self.ui() else {
            return;
        };
        let habit_id: HabitId = match parse_id(id, "habit") {
            Ok(value) => value,
            Err(message) => {
                fail(&ui, message);
                return;
            }
        };
        let today = self.today();
        let previous = self
            .services
            .habits
            .entry_for(habit_id, today)
            .ok()
            .flatten();
        let name = self
            .services
            .habits
            .get_habit(habit_id)
            .map_or_else(|_| "Привычка".to_owned(), |habit| habit.name.to_string());
        match self.services.habits.log_habit_detailed(
            habit_id,
            today,
            Some(1.0),
            "",
            None,
            Some(self.habit_offset_minutes()),
        ) {
            Ok(_) => {
                self.feedback(false, true);
                self.remember_habit_undo(
                    habit_id,
                    today,
                    previous,
                    &ui,
                    &format!("{name}: срыв записан · серия без срыва начнётся заново"),
                );
                self.refresh_today();
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    /// Stores an undo point for a habit entry and shows the "Отменить" toast.
    pub(super) fn remember_habit_undo(
        &self,
        habit_id: HabitId,
        date: chrono::NaiveDate,
        previous: Option<habits_domain::habit_entry::HabitEntry>,
        ui: &AppWindow,
        message: &str,
    ) {
        self.state.borrow_mut().undo = Some(UndoAction::HabitEntry {
            habit_id,
            date,
            previous: previous.map(Box::new),
        });
        toast_undo(ui, message);
    }

    // ---- layout helpers & compact cards ------------------------------------

    fn toggle_compact_cards(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let next = !self.state.borrow().settings.compact_cards;
        match self.update_settings(|settings| settings.compact_cards = next) {
            Ok(settings) => {
                super::apply_appearance(&ui, &settings, self.state.borrow().system_dark);
                if ui.global::<AppState>().get_page() == 0
                    || ui.global::<AppState>().get_home_preview_open()
                {
                    self.refresh_today();
                }
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    /// Refreshes Today (and the open sleep journal) after sleep settings or
    /// sleep records changed.
    pub(super) fn refresh_today_home_only(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        self.refresh_today();
        if ui.global::<AppState>().get_show_sleep_history() {
            self.refresh_sleep_history();
        }
    }

    pub(super) fn refresh_today_after_sleep_change(&self) {
        self.refresh_today_home_only();
    }

    fn open_sleep_form(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let settings = self.state.borrow().settings.clone();
        let today = self.today();
        let weekday = today.weekday().num_days_from_monday() as u8;
        let state = ui.global::<AppState>();
        state.set_show_sleep_form(true);
        state.set_show_nap_form(false);
        if let Ok(Some(record)) = self.services.sleep.night(today) {
            state.set_sleep_bedtime(record.bedtime.format("%H:%M").to_string().into());
            state.set_sleep_wake(record.wake_time.format("%H:%M").to_string().into());
            state.set_sleep_quality_input(i32::from(record.quality.value()));
        } else {
            state.set_sleep_bedtime(
                format::time_hm(
                    settings
                        .sleep
                        .bedtime_on(weekday)
                        .unwrap_or_else(|| NaiveTime::from_hms_opt(23, 0, 0).unwrap()),
                    settings.time_format,
                )
                .into(),
            );
            state.set_sleep_wake(
                format::time_hm(
                    settings
                        .sleep
                        .wake_on(weekday)
                        .unwrap_or_else(|| NaiveTime::from_hms_opt(7, 0, 0).unwrap()),
                    settings.time_format,
                )
                .into(),
            );
            state.set_sleep_quality_input(3);
        }
    }

    fn cancel_sleep(&self) {
        if let Some(ui) = self.ui() {
            ui.global::<AppState>().set_show_sleep_form(false);
        }
    }

    fn set_sleep_quality(&self, value: i32) {
        if let Some(ui) = self.ui() {
            ui.global::<AppState>().set_sleep_quality_input(value);
        }
    }

    /// Parses a time field written either as 24-hour `HH:MM` or, when the
    /// 12-hour format is selected, `H:MM AM/PM`.
    pub(super) fn parse_time_input(&self, text: &str) -> Option<NaiveTime> {
        let trimmed = text.trim();
        let format = self.state.borrow().settings.time_format;
        if format == habits_domain::settings::TimeFormat::H12
            && let Ok(time) = NaiveTime::parse_from_str(&trimmed.to_ascii_uppercase(), "%I:%M %p")
        {
            return Some(time);
        }
        // Also accept plain 24-hour input in 12-hour mode.
        format::parse_hhmm(trimmed).ok()
    }

    fn save_sleep(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let state = ui.global::<AppState>();
        let bedtime_text = state.get_sleep_bedtime().to_string();
        let wake_text = state.get_sleep_wake().to_string();
        let (Some(bedtime), Some(wake)) = (
            self.parse_time_input(&bedtime_text),
            self.parse_time_input(&wake_text),
        ) else {
            fail(
                &ui,
                "Время должно быть в формате ЧЧ:ММ (или Ч:ММ AM/PM для 12-часового формата)",
            );
            return;
        };
        let quality = u8::try_from(state.get_sleep_quality_input().clamp(1, 5)).unwrap_or(3);

        let local = self.local_now();
        let offset = *local.offset();
        let today = self.today();
        let wake_naive = today.and_time(wake);
        let bed_date = if bedtime > wake {
            today.pred_opt().unwrap_or(today)
        } else {
            today
        };
        let bed_naive = bed_date.and_time(bedtime);
        let (Some(wake_local), Some(bed_local)) = (
            offset.from_local_datetime(&wake_naive).single(),
            offset.from_local_datetime(&bed_naive).single(),
        ) else {
            fail(
                &ui,
                "Это время неоднозначно из-за перехода часов. Выберите другое.",
            );
            return;
        };

        match self.services.sleep.log_sleep(&LogSleep::primary(
            today,
            SleepKind::Night,
            bed_local,
            wake_local,
            quality,
            "",
        )) {
            Ok(_) => {
                state.set_show_sleep_form(false);
                toast(&ui, "Сон записан", false);
                self.refresh_today();
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn delete_sleep(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        match self.services.sleep.night(self.today()) {
            Ok(Some(record)) => match self.services.sleep.delete(record.id) {
                Ok(_) => {
                    ui.global::<AppState>().set_show_sleep_form(false);
                    self.state.borrow_mut().undo = Some(UndoAction::Sleep(record));
                    toast_undo(&ui, "Запись сна удалена");
                    self.refresh_today();
                }
                Err(error) => fail(&ui, error.user_message()),
            },
            Ok(None) => {}
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn open_nap_form(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let state = ui.global::<AppState>();
        state.set_show_nap_form(true);
        state.set_show_sleep_form(false);
        let format = self.state.borrow().settings.time_format;
        state.set_nap_start(
            format::time_hm(NaiveTime::from_hms_opt(14, 0, 0).unwrap(), format).into(),
        );
        state.set_nap_end(
            format::time_hm(NaiveTime::from_hms_opt(14, 30, 0).unwrap(), format).into(),
        );
        state.set_nap_quality(3);
    }

    fn cancel_nap(&self) {
        if let Some(ui) = self.ui() {
            ui.global::<AppState>().set_show_nap_form(false);
        }
    }

    fn set_nap_quality(&self, value: i32) {
        if let Some(ui) = self.ui() {
            ui.global::<AppState>().set_nap_quality(value.clamp(1, 5));
        }
    }

    fn save_nap(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let state = ui.global::<AppState>();
        let start_text = state.get_nap_start().to_string();
        let end_text = state.get_nap_end().to_string();
        let (Some(start), Some(end)) = (
            self.parse_time_input(&start_text),
            self.parse_time_input(&end_text),
        ) else {
            fail(&ui, "Время дневного сна должно быть в формате ЧЧ:ММ");
            return;
        };
        if end <= start {
            fail(&ui, "Конец дневного сна должен быть позже начала");
            return;
        }
        let quality = u8::try_from(state.get_nap_quality().clamp(1, 5)).unwrap_or(3);
        let local = self.local_now();
        let offset = *local.offset();
        let today = self.today();
        let (Some(start_local), Some(end_local)) = (
            offset.from_local_datetime(&today.and_time(start)).single(),
            offset.from_local_datetime(&today.and_time(end)).single(),
        ) else {
            fail(
                &ui,
                "Это время неоднозначно из-за перехода часов. Выберите другое.",
            );
            return;
        };
        let multiple = self.state.borrow().settings.sleep.multiple_periods;
        let slot = self
            .services
            .sleep
            .next_nap_slot(today, multiple)
            .unwrap_or(0);
        let mut command =
            LogSleep::primary(today, SleepKind::Nap, start_local, end_local, quality, "");
        command.slot = slot;
        match self.services.sleep.log_sleep(&command) {
            Ok(_) => {
                state.set_show_nap_form(false);
                toast(&ui, "Дневной сон записан", false);
                self.refresh_today();
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn delete_nap(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        // Delete the most recent period (with several naps per day the newest
        // one is the one the user just added).
        match self.services.sleep.naps_on(self.today()) {
            Ok(naps) => {
                if let Some(record) = naps.into_iter().max_by_key(|record| record.slot) {
                    match self.services.sleep.delete(record.id) {
                        Ok(_) => {
                            self.state.borrow_mut().undo = Some(UndoAction::Sleep(record));
                            toast_undo(&ui, "Дневной сон удалён");
                            self.refresh_today();
                        }
                        Err(error) => fail(&ui, error.user_message()),
                    }
                }
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn complete_all_habits(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let today = self.today();
        let week_start = self.week_start();
        let board = match self.services.habits.today(today, week_start) {
            Ok(board) => board,
            Err(error) => {
                fail(&ui, error.user_message());
                return;
            }
        };
        let mut marked = 0_u32;
        let mut touched: Vec<(HabitId, NaiveDate, Option<HabitEntry>)> = Vec::new();
        // One transaction: either every selected habit is marked or none is.
        let batch = self.services.repos.atomically(|| {
            for item in &board {
                if !item.is_completed() && !item.skipped {
                    self.services.habits.log_habit_detailed(
                        item.habit.id,
                        today,
                        None,
                        "",
                        None,
                        Some(self.habit_offset_minutes()),
                    )?;
                    touched.push((item.habit.id, today, item.entry.clone()));
                    marked += 1;
                }
            }
            Ok(())
        });
        if let Err(error) = batch {
            fail(&ui, error.user_message());
            return;
        }
        self.refresh_today();
        if marked > 0 {
            self.state.borrow_mut().undo = Some(UndoAction::HabitEntries(touched));
            toast_undo(&ui, format!("Отмечено привычек: {marked}"));
        } else {
            toast(&ui, "Все привычки уже отмечены", false);
        }
    }

    fn toggle_hide_completed(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let next = !self.state.borrow().settings.hide_completed_today;
        match self.update_settings(|settings| settings.hide_completed_today = next) {
            Ok(_) => self.refresh_today(),
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    /// Appends a one-line note to today's diary page (creating it if needed).
    pub(super) fn quick_add_note(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        if !self.state.borrow().settings.features.journal {
            fail(&ui, "Дневник отключён в настройках");
            return;
        }
        let note = ui.global::<AppState>().get_quick_note().trim().to_string();
        if note.is_empty() {
            fail(&ui, "Введите текст заметки");
            return;
        }
        // If the journal screen is open with unsaved typing, write it first:
        // the note below is appended to the stored page and the journal screen
        // is then refreshed, so unsaved text must not be lost or overwritten.
        if ui.global::<AppState>().get_page() == 3 {
            self.flush_journal_editor();
        }
        let today = self.today();
        let existing = self.services.journal.get(today).ok().flatten();
        let (title, content, mood, energy, tags) = match existing {
            Some(entry) => {
                let content = if entry.content.trim().is_empty() {
                    note.clone()
                } else {
                    format!("{}\n{note}", entry.content.trim_end())
                };
                (
                    entry.title,
                    content,
                    entry.mood.map(habits_domain::values::Rating::value),
                    entry.energy.map(habits_domain::values::Rating::value),
                    entry.tags,
                )
            }
            None => (String::new(), note.clone(), None, None, Vec::new()),
        };
        match self
            .services
            .journal
            .save(today, &title, &content, mood, energy, &tags)
        {
            Ok(_) => {
                ui.global::<AppState>().set_quick_note("".into());
                toast(&ui, "Заметка добавлена в дневник", false);
                if ui.global::<AppState>().get_page() == 0 {
                    self.refresh_today();
                }
                if ui.global::<AppState>().get_page() == 3 {
                    self.refresh_journal();
                }
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    pub(super) fn open_quick_panel(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        if !self.state.borrow().settings.features.quick_capture {
            return;
        }
        ui.global::<AppState>().set_show_quick_panel(true);
        self.refresh_quick_panel();
    }

    fn close_quick_panel(&self) {
        if let Some(ui) = self.ui() {
            let state = ui.global::<AppState>();
            if state.get_show_quick_panel() {
                state.set_show_quick_panel(false);
                super::request_refocus(&ui);
            }
        }
    }

    fn refresh_quick_panel(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let today = self.today();
        let week_start = self.week_start();
        let rows: Vec<HabitRow> = match self.services.habits.today(today, week_start) {
            Ok(board) => board
                .iter()
                .map(|item| today_habit_row_on(item, today))
                .collect(),
            Err(_) => Vec::new(),
        };
        ui.global::<AppState>()
            .set_quick_habits(ModelRc::new(VecModel::from(rows)));
    }

    fn quick_add_time(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        if !self.state.borrow().settings.features.time_tracking {
            fail(&ui, "Учёт времени отключён в настройках");
            return;
        }
        let state = ui.global::<AppState>();
        let activity = state.get_quick_time_activity().trim().to_string();
        let Ok(minutes) = state.get_quick_time_minutes().trim().parse::<u32>() else {
            fail(&ui, "Минуты должны быть целым числом");
            return;
        };
        let category = match state.get_quick_time_category() {
            1 => TimeCategory::Neutral,
            2 => TimeCategory::Wasted,
            _ => TimeCategory::Useful,
        };
        match self
            .services
            .time
            .log_time(self.today(), category, &activity, minutes, "")
        {
            Ok(_) => {
                state.set_quick_time_activity("".into());
                state.set_quick_time_minutes("".into());
                toast(&ui, "Время записано", false);
                if ui.global::<AppState>().get_page() == 0 {
                    self.refresh_today();
                }
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn quick_toggle_habit(&self, id: &str) {
        let Some(ui) = self.ui() else {
            return;
        };
        let habit_id: HabitId = match parse_id(id, "habit") {
            Ok(value) => value,
            Err(message) => {
                fail(&ui, message);
                return;
            }
        };
        match self.services.habits.toggle_habit_with_offset(
            habit_id,
            self.today(),
            Some(self.habit_offset_minutes()),
        ) {
            Ok(_) => {
                self.refresh_quick_panel();
                if ui.global::<AppState>().get_page() == 0 {
                    self.refresh_today();
                }
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn start_timer(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let state = ui.global::<AppState>();
        let activity = state.get_new_time_activity().trim().to_string();
        if activity.is_empty() {
            fail(&ui, "Укажите, чем занимаетесь, чтобы запустить таймер");
            return;
        }
        let activity: String = activity.chars().take(120).collect();
        let category = match state.get_new_time_category() {
            1 => TimeCategory::Neutral,
            2 => TimeCategory::Wasted,
            _ => TimeCategory::Useful,
        };
        let timer = ActiveTimer {
            habit_id: None,
            phase: habits_domain::settings::TimerPhase::Work,
            cycle: 0,
            project: String::new(),
            activity,
            category,
            started_at: self.services.clock.now_utc(),
            date: self.today(),
            paused_at: None,
            pomodoro: {
                let settings = self.state.borrow().settings.clone();
                settings.pomodoro && settings.features.pomodoro
            },
        };
        match self.update_settings(|settings| settings.active_timer = Some(timer.clone())) {
            Ok(_) => {
                self.sync_native_timer(Some(&timer));
                self.feedback(false, false);
                toast(&ui, "Таймер запущен", false);
                self.refresh_today();
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn pause_timer(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let now = self.services.clock.now_utc();
        match self.update_settings(|settings| {
            if let Some(timer) = settings.active_timer.as_mut()
                && timer.paused_at.is_none()
            {
                timer.paused_at = Some(now);
            }
        }) {
            Ok(_) => {
                let timer = self.state.borrow().settings.active_timer.clone();
                self.sync_native_timer(timer.as_ref());
                self.refresh_today();
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn resume_timer(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let now = self.services.clock.now_utc();
        match self.update_settings(|settings| {
            if let Some(timer) = settings.active_timer.as_mut()
                && let Some(paused_at) = timer.paused_at.take()
            {
                let pause = now - paused_at;
                timer.started_at += pause;
            }
        }) {
            Ok(_) => {
                let timer = self.state.borrow().settings.active_timer.clone();
                self.sync_native_timer(timer.as_ref());
                self.refresh_today();
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn toggle_pomodoro(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        if !self.state.borrow().settings.features.pomodoro {
            return;
        }
        let next = !self.state.borrow().settings.pomodoro;
        match self.update_settings(|settings| settings.pomodoro = next) {
            Ok(settings) => {
                ui.global::<AppState>()
                    .set_pomodoro_enabled(settings.pomodoro && settings.features.pomodoro);
                if !settings.pomodoro {
                    // Leaving pomodoro mode does not affect a running timer.
                }
                if ui.global::<AppState>().get_time_timer_running() {
                    toast(
                        &ui,
                        "Режим помидора изменится при следующем запуске таймера",
                        false,
                    );
                }
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    pub(super) fn stop_timer(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let Some(timer) = self.state.borrow().settings.active_timer.clone() else {
            return;
        };
        let end = timer
            .paused_at
            .unwrap_or_else(|| self.services.clock.now_utc());
        let elapsed = (end - timer.started_at).num_seconds().max(0);
        let minutes = u32::try_from((elapsed + 59) / 60)
            .unwrap_or(1)
            .clamp(1, 1440);
        let logged = self.services.time.log_timer_session(
            timer.date,
            timer.category,
            &timer.activity,
            minutes,
            timer.started_at,
            end,
            timer.habit_id,
            &timer.project,
        );
        match logged {
            Ok(entry) => {
                if let Some(habit_id) = timer.habit_id
                    && timer.phase == habits_domain::settings::TimerPhase::Work
                {
                    // Auto-complete the linked habit for the session's date.
                    let _ = self.services.habits.log_habit_detailed(
                        habit_id,
                        timer.date,
                        None,
                        "",
                        None,
                        Some(self.habit_offset_minutes()),
                    );
                }
                if let Err(error) = self.update_settings(|settings| settings.active_timer = None) {
                    fail(&ui, error.user_message());
                    return;
                }
                self.sync_native_timer(None);
                self.feedback(true, false);
                toast(
                    &ui,
                    format!(
                        "Записано: {} · {} мин",
                        entry.activity,
                        entry.minutes.value()
                    ),
                    false,
                );
                self.refresh_today();
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn cancel_timer(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        match self.update_settings(|settings| settings.active_timer = None) {
            Ok(_) => {
                self.sync_native_timer(None);
                self.refresh_today();
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn set_time_minutes_preset(&self, minutes: i32) {
        if let Some(ui) = self.ui() {
            ui.global::<AppState>()
                .set_new_time_minutes(minutes.max(1).to_string().into());
        }
    }

    fn pick_recent_activity(&self, activity: &str) {
        if let Some(ui) = self.ui() {
            ui.global::<AppState>()
                .set_new_time_activity(activity.to_owned().into());
        }
    }

    fn edit_time(&self, id: &str) {
        let Some(ui) = self.ui() else {
            return;
        };
        let entry_id: TimeEntryId = match parse_id(id, "time entry") {
            Ok(value) => value,
            Err(message) => {
                fail(&ui, message);
                return;
            }
        };
        let today = self.today();
        let range = DateRange::single(today);
        let entries = match self.services.time.entries(range) {
            Ok(entries) => entries,
            Err(error) => {
                fail(&ui, error.user_message());
                return;
            }
        };
        let Some(entry) = entries.into_iter().find(|entry| entry.id == entry_id) else {
            fail(&ui, "Запись не найдена — возможно, она уже удалена");
            return;
        };
        self.state.borrow_mut().edit_time_id = Some(entry_id);
        {
            let state = ui.global::<AppState>();
            state.set_new_time_activity(entry.activity.into());
            state.set_new_time_minutes(entry.minutes.value().to_string().into());
            state.set_new_time_category(match entry.category {
                TimeCategory::Useful => 0,
                TimeCategory::Neutral => 1,
                TimeCategory::Wasted => 2,
            });
            state.set_time_edit_mode(true);
        }
    }

    fn cancel_time_edit(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        self.state.borrow_mut().edit_time_id = None;
        let state = ui.global::<AppState>();
        state.set_time_edit_mode(false);
        state.set_new_time_activity("".into());
        state.set_new_time_minutes("".into());
        state.set_new_time_category(0);
    }

    fn add_time(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let state = ui.global::<AppState>();
        let activity = state.get_new_time_activity().to_string();
        let minutes_text = state.get_new_time_minutes().to_string();
        let Ok(minutes) = minutes_text.trim().parse::<u32>() else {
            fail(&ui, "Минуты должны быть целым числом");
            return;
        };
        let category = match state.get_new_time_category() {
            1 => TimeCategory::Neutral,
            2 => TimeCategory::Wasted,
            _ => TimeCategory::Useful,
        };
        let editing = self.state.borrow().edit_time_id;
        if let Some(entry_id) = editing {
            match self.services.time.update_time(
                entry_id,
                self.today(),
                category,
                &activity,
                minutes,
                "",
            ) {
                Ok(_) => {
                    self.state.borrow_mut().edit_time_id = None;
                    state.set_time_edit_mode(false);
                    state.set_new_time_activity("".into());
                    state.set_new_time_minutes("".into());
                    toast(&ui, "Запись обновлена", false);
                    self.refresh_today();
                }
                Err(error) => fail(&ui, error.user_message()),
            }
            return;
        }
        match self
            .services
            .time
            .log_time(self.today(), category, &activity, minutes, "")
        {
            Ok(_) => {
                state.set_new_time_activity("".into());
                state.set_new_time_minutes("".into());
                self.refresh_today();
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn delete_time(&self, id: &str) {
        let Some(ui) = self.ui() else {
            return;
        };
        let entry_id: TimeEntryId = match parse_id(id, "time entry") {
            Ok(value) => value,
            Err(message) => {
                fail(&ui, message);
                return;
            }
        };
        let removed = self
            .services
            .time
            .entries(DateRange::single(self.today()))
            .ok()
            .and_then(|entries| entries.into_iter().find(|entry| entry.id == entry_id));
        match self.services.time.delete(entry_id) {
            Ok(true) => {
                {
                    let mut internal = self.state.borrow_mut();
                    if internal.edit_time_id == Some(entry_id) {
                        internal.edit_time_id = None;
                    }
                    if let Some(entry) = removed {
                        internal.undo = Some(UndoAction::Time(entry));
                    }
                }
                toast_undo(&ui, "Запись времени удалена");
                self.refresh_today();
            }
            Ok(false) => self.refresh_today(),
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn set_time_category(&self, category: i32) {
        if let Some(ui) = self.ui() {
            ui.global::<AppState>().set_new_time_category(category);
        }
    }

    fn open_journal(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        if !self.state.borrow().settings.features.journal {
            fail(&ui, "Дневник отключён в настройках");
            return;
        }
        let today = self.today();
        self.state.borrow_mut().journal_date = today;
        self.navigate(3);
    }

    fn dismiss_notification(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let first = self.state.borrow().pending_notifications.first().cloned();
        if let Some(notification) = first
            && let Err(error) = self.services.reminders.mark_shown(notification.id)
        {
            fail(&ui, error.user_message());
        }
        self.refresh_notifications(&ui);
    }

    fn snooze_notification(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let first = self.state.borrow().pending_notifications.first().cloned();
        let Some(notification) = first else {
            return;
        };
        if let Err(error) = self.services.reminders.mark_shown(notification.id) {
            fail(&ui, error.user_message());
            return;
        }
        match self.services.reminders.snooze(&notification, 30) {
            Ok(_) => {
                toast(&ui, "Напомним через 30 минут", false);
                self.refresh_notifications(&ui);
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    /// "Выполнить" on a habit reminder banner: marks the habit for today,
    /// dismisses the reminder and offers undo in the toast.
    fn complete_notification(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let first = self.state.borrow().pending_notifications.first().cloned();
        let Some(notification) = first else {
            return;
        };
        let Some(habit_id) = notification_habit_id(&notification) else {
            return;
        };
        if let Err(error) = self.services.reminders.mark_shown(notification.id) {
            fail(&ui, error.user_message());
            return;
        }
        let today = self.today();
        let previous = self
            .services
            .habits
            .entry_for(habit_id, today)
            .ok()
            .flatten();
        let name = self
            .services
            .habits
            .get_habit(habit_id)
            .map_or_else(|_| "Привычка".to_owned(), |habit| habit.name.to_string());
        match self.services.habits.log_habit_detailed(
            habit_id,
            today,
            None,
            "",
            None,
            Some(self.habit_offset_minutes()),
        ) {
            Ok(_) => {
                self.remember_habit_undo(
                    habit_id,
                    today,
                    previous,
                    &ui,
                    &format!("{name}: готово"),
                );
                self.refresh_notifications(&ui);
                self.refresh_today();
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    /// "Пропустить" on a habit reminder banner: records an excused skip for
    /// today so the streak is not broken, with undo available.
    fn skip_notification(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let first = self.state.borrow().pending_notifications.first().cloned();
        let Some(notification) = first else {
            return;
        };
        let Some(habit_id) = notification_habit_id(&notification) else {
            return;
        };
        if let Err(error) = self.services.reminders.mark_shown(notification.id) {
            fail(&ui, error.user_message());
            return;
        }
        let today = self.today();
        let previous = self
            .services
            .habits
            .entry_for(habit_id, today)
            .ok()
            .flatten();
        match self
            .services
            .habits
            .skip_habit(habit_id, today, "Пропущено из напоминания")
        {
            Ok(_) => {
                self.remember_habit_undo(
                    habit_id,
                    today,
                    previous,
                    &ui,
                    "Пропуск по уважительной причине сохранён",
                );
                self.refresh_notifications(&ui);
                self.refresh_today();
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }
}

/// Extracts the habit id from a habit reminder's dedupe key
/// (`habit:{uuid}:{date}`). Other notifications return `None`.
fn notification_habit_id(notification: &Notification) -> Option<HabitId> {
    if notification.kind != habits_domain::notification::NotificationKind::HabitReminder {
        return None;
    }
    let rest = notification.dedupe_key.strip_prefix("habit:")?;
    let id = rest.split(':').next()?;
    id.parse::<HabitId>().ok()
}

/// Publishes the all-time productivity average (0..=100), its qualitative
/// band, the three component averages and the coverage hint. This is the
/// overall figure for the whole history, not today's score.
fn apply_overall_productivity(state: &AppState, overall: &OverallProductivity) {
    let (value, band, percent) = match overall.average {
        Some(average) => {
            let clamped = average.clamp(0.0, 100.0);
            let label = match ProductivityBand::from_value(clamped) {
                ProductivityBand::Low => "низко",
                ProductivityBand::BelowNorm => "ниже нормы",
                ProductivityBand::Norm => "норма",
                ProductivityBand::Good => "хорошо",
                ProductivityBand::Ideal => "отлично",
            };
            (
                format!("{clamped:.0}"),
                crate::i18n::tr(label),
                clamped.round() as i32,
            )
        }
        None => ("—".to_owned(), crate::i18n::tr("нет данных"), 0),
    };
    state.set_overall_value(value.into());
    state.set_overall_band(band.into());
    state.set_overall_percent(percent);
    state.set_overall_min_label(format!("0 — {}", crate::i18n::tr("низко")).into());
    state.set_overall_norm_label(format!("60 — {}", crate::i18n::tr("норма")).into());
    state.set_overall_max_label(format!("100 — {}", crate::i18n::tr("отлично")).into());
    let part = |component: Option<f64>| -> (String, i32) {
        component.map_or_else(
            || ("—".to_owned(), 0),
            |raw| {
                let clamped = raw.clamp(0.0, 100.0);
                (format!("{clamped:.0}"), clamped.round() as i32)
            },
        )
    };
    let (habit_value, habit_bar) = part(overall.habit_component_average);
    let (time_value, time_bar) = part(overall.time_component_average);
    let (sleep_value, sleep_bar) = part(overall.sleep_component_average);
    state.set_overall_habit_value(habit_value.into());
    state.set_overall_habit_bar(habit_bar);
    state.set_overall_time_value(time_value.into());
    state.set_overall_time_bar(time_bar);
    state.set_overall_sleep_value(sleep_value.into());
    state.set_overall_sleep_bar(sleep_bar);
    let hint = match (overall.days_with_data, overall.first_day, overall.last_day) {
        (0, _, _) | (_, None, _) | (_, _, None) => {
            "Пока нет данных: отметьте привычку, сон, время или дневник.".to_owned()
        }
        (days, Some(first), Some(last)) => {
            if first == last {
                format!(
                    "Среднее за {days} дн. с данными · {}",
                    format::short_date_ru(first)
                )
            } else {
                format!(
                    "Среднее за {days} дн. с данными · {} — {}",
                    format::short_date_ru(first),
                    format::short_date_ru(last)
                )
            }
        }
    };
    state.set_overall_hint(hint.into());
}
