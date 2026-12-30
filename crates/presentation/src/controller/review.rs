//! Weekly review screen: rhythm of the week, habit breakdown and a saved note.

use std::rc::Rc;

use chrono::{Datelike as _, Days};
use habits_application::InsightsOverview;
use habits_domain::range::DateRange;
use slint::{ComponentHandle as _, ModelRc, VecModel};

use super::{AppController, fail, toast, week_start_date};
use crate::format;
use crate::{Actions, AppState, ChartBar, HabitStatRow, InsightMetric, Theme};

impl AppController {
    pub(super) fn bind_review(self: &Rc<Self>, actions: &Actions) {
        {
            let this = Rc::clone(self);
            actions.on_review_prev(move || this.shift_review(-1));
        }
        {
            let this = Rc::clone(self);
            actions.on_review_next(move || this.shift_review(1));
        }
        {
            let this = Rc::clone(self);
            actions.on_review_current(move || this.review_current());
        }
        {
            let this = Rc::clone(self);
            actions.on_save_review_note(move || this.save_review_note());
        }
        {
            let this = Rc::clone(self);
            actions.on_review_note_edited(move || {
                if let Some(ui) = this.ui() {
                    ui.global::<AppState>().set_review_note_status("".into());
                }
            });
        }
    }

    pub(super) fn refresh_review(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let week_start = self.state.borrow().review_week_start;
        let Some(end) = week_start.checked_add_days(Days::new(6)) else {
            return;
        };
        let Ok(range) = DateRange::new(week_start, end) else {
            return;
        };
        let week_start_day = self.week_start();
        let overview = match self.services.insights.overview(range, week_start_day) {
            Ok(overview) => overview,
            Err(error) => {
                fail(&ui, error.user_message());
                return;
            }
        };
        let previous = DateRange::new(week_start - Days::new(7), week_start - Days::new(1))
            .ok()
            .and_then(|prev| self.services.insights.overview(prev, week_start_day).ok());

        let state = ui.global::<AppState>();
        let accent = ui.global::<Theme>().get_accent();
        state.set_review_title(
            format!(
                "Обзор · {} — {}",
                format::short_date_ru(week_start),
                format::short_date_ru(end)
            )
            .into(),
        );

        let average = overview.productivity_average;
        let sleep_value = overview.sleep.average_duration_minutes.map_or_else(
            || "—".to_owned(),
            |minutes| format_minutes(minutes.round() as u32),
        );
        let sleep_hint = overview.sleep.average_quality.map_or_else(
            || "качество —".to_owned(),
            |quality| format!("качество {quality:.1}/5"),
        );
        let correlation = overview
            .sleep_productivity_correlation
            .map_or_else(|| "мало данных".to_owned(), |r| format!("r = {r:.2}"));
        let rate = if overview.expected_entries > 0.0 {
            (f64::from(overview.completed_entries) / overview.expected_entries * 100.0)
                .round()
                .clamp(0.0, 999.0)
        } else {
            0.0
        };
        let metrics = vec![
            InsightMetric {
                label: "Продуктивность".into(),
                value: average
                    .map_or_else(|| "—".to_owned(), |value| format!("{value:.0}/100"))
                    .into(),
                hint: format::trend_ru(overview.productivity_trend.as_ref()).into(),
            },
            InsightMetric {
                label: "Привычки".into(),
                value: format!(
                    "{} из {}",
                    overview.completed_entries,
                    format::expected_value(overview.expected_entries)
                )
                .into(),
                hint: format!("{rate:.0}% выполнения").into(),
            },
            InsightMetric {
                label: "Сон".into(),
                value: sleep_value.into(),
                hint: sleep_hint.into(),
            },
            InsightMetric {
                label: "Полезное время".into(),
                value: format_minutes(overview.time.useful_minutes).into(),
                hint: format!(
                    "бесполезно {}",
                    format_minutes(overview.time.wasted_minutes)
                )
                .into(),
            },
            InsightMetric {
                label: "Дневник".into(),
                value: format!("{} дн.", overview.journal_days).into(),
                hint: "записей за неделю".into(),
            },
            InsightMetric {
                label: "Сон и фокус".into(),
                value: correlation.into(),
                hint: "корреляция".into(),
            },
        ];
        state.set_review_metrics(ModelRc::new(VecModel::from(metrics)));

        let labels = ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"];
        let bars: Vec<ChartBar> = overview
            .productivity_by_day
            .iter()
            .map(|day| ChartBar {
                label: labels[day.date.weekday().num_days_from_monday() as usize].into(),
                value: if day.has_data {
                    day.score.round().clamp(0.0, 100.0) as i32
                } else {
                    0
                },
                color: accent,
                missing: !day.has_data,
            })
            .collect();
        state.set_review_bars(ModelRc::new(VecModel::from(bars)));

        let habit_rows: Vec<HabitStatRow> = overview
            .habit_stats
            .iter()
            .map(|stat| HabitStatRow {
                name: stat.habit_name.clone().into(),
                done: stat.completed.cast_signed(),
                expected: format::expected_value(stat.expected_completions).into(),
                rate: (stat.completion_rate * 100.0).round() as i32,
                streak: if stat.current_streak > 0 {
                    format::streak_ru(stat.current_streak, stat.streak_unit)
                } else {
                    String::new()
                }
                .into(),
            })
            .collect();
        state.set_review_habits(ModelRc::new(VecModel::from(habit_rows)));

        let compare = match previous {
            Some(prev) => compare_weeks(&overview, &prev),
            None => String::new(),
        };
        state.set_review_compare(compare.into());

        let note = self
            .state
            .borrow()
            .settings
            .weekly_reviews
            .get(&week_start.to_string())
            .cloned()
            .unwrap_or_default();
        state.set_review_note(note.into());
        state.set_review_note_status("".into());
    }

    fn shift_review(&self, delta: i64) {
        let step = Days::new(delta.unsigned_abs() * 7);
        {
            let mut state = self.state.borrow_mut();
            state.review_week_start = if delta >= 0 {
                state.review_week_start + step
            } else {
                state.review_week_start - step
            };
        }
        self.refresh_review();
    }

    fn review_current(&self) {
        let week_start = self.week_start();
        let today = self.today();
        self.state.borrow_mut().review_week_start = week_start_date(today, week_start);
        self.refresh_review();
    }

    fn save_review_note(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let note = ui.global::<AppState>().get_review_note().to_string();
        let key = self.state.borrow().review_week_start.to_string();
        let result = self.update_settings(|settings| {
            if note.trim().is_empty() {
                settings.weekly_reviews.remove(&key);
            } else {
                settings.weekly_reviews.insert(key.clone(), note.clone());
            }
        });
        match result {
            Ok(_) => {
                ui.global::<AppState>().set_review_note_status(
                    format!("Сохранено · {}", chrono::Local::now().format("%H:%M")).into(),
                );
                toast(&ui, "Итог недели сохранён", false);
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }
}

fn compare_weeks(current: &InsightsOverview, previous: &InsightsOverview) -> String {
    let mut parts = Vec::new();
    if let (Some(cur), Some(prev)) = (current.productivity_average, previous.productivity_average) {
        if prev > 0.0 {
            let delta = (cur - prev) / prev * 100.0;
            let sign = if delta >= 0.0 { "+" } else { "−" };
            parts.push(format!(
                "продуктивность {cur:.0} против {prev:.0} ({sign}{:.0}%)",
                delta.abs()
            ));
        } else {
            parts.push(format!("продуктивность {cur:.0} против {prev:.0}"));
        }
    }
    parts.push(format!(
        "привычки {} из {} против {} из {}",
        current.completed_entries,
        format::expected_value(current.expected_entries),
        previous.completed_entries,
        format::expected_value(previous.expected_entries)
    ));
    format!("К прошлой неделе: {}.", parts.join(" · "))
}

fn format_minutes(minutes: u32) -> String {
    habits_analytics::stats::format_minutes(minutes)
}
