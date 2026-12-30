//! Calendar screen: a month map of completions, a per-habit filter and the
//! list of habits done or missed on the selected day.

use std::collections::BTreeMap;
use std::rc::Rc;

use chrono::{Datelike as _, Days, NaiveDate};
use habits_application::{CalendarDay, CalendarMonth, DayHabitStatus};
use habits_domain::days::DayOfWeek;
use habits_domain::ids::HabitId;
use habits_domain::range::DateRange;
use slint::{ComponentHandle as _, ModelRc, VecModel};

use super::{AppController, fail, parse_date, parse_id, week_start_date};
use crate::format;
use crate::{Actions, AppState, CalendarHabitRow, DayCell, DayHabitRow, WeekDayRow};

impl AppController {
    pub(super) fn bind_calendar(self: &Rc<Self>, actions: &Actions) {
        {
            let this = Rc::clone(self);
            actions.on_calendar_prev(move || this.shift_month(-1));
        }
        {
            let this = Rc::clone(self);
            actions.on_calendar_next(move || this.shift_month(1));
        }
        {
            let this = Rc::clone(self);
            actions.on_calendar_today(move || this.calendar_today());
        }
        {
            let this = Rc::clone(self);
            actions.on_select_day(move |date| this.select_day(date.as_str()));
        }
        {
            let this = Rc::clone(self);
            actions.on_select_calendar_habit(move |id| this.select_calendar_habit(id.as_str()));
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_day_habit(move |id| this.toggle_day_habit(id.as_str()));
        }
        {
            let this = Rc::clone(self);
            actions.on_open_journal_for_selected(move || this.open_journal_for_selected());
        }
        {
            let this = Rc::clone(self);
            actions.on_set_calendar_mode(move |mode| this.set_calendar_mode(mode));
        }
        {
            let this = Rc::clone(self);
            actions.on_calendar_goto_date(move || this.calendar_goto_date());
        }
    }

    /// Loads (or reloads) the displayed month or week and renders it.
    pub(super) fn refresh_calendar(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let (year, month, mode, selected) = {
            let state = self.state.borrow();
            (
                state.calendar_year,
                state.calendar_month,
                state.calendar_mode,
                state.selected_day,
            )
        };
        let week_start = self.week_start();
        let loaded = if mode == 1 {
            let start = week_start_date(selected, week_start);
            let end = start + Days::new(6);
            DateRange::new(start, end)
                .map_err(habits_application::AppError::from)
                .and_then(|range| self.services.calendar.range(range))
        } else {
            self.services.calendar.month(year, month)
        };
        match loaded {
            Ok(data) => {
                {
                    let mut state = self.state.borrow_mut();
                    if let Some(filter) = state.calendar_filter
                        && !data.habits.iter().any(|habit| habit.id == filter)
                    {
                        state.calendar_filter = None;
                    }
                    state.calendar_data = Some(data);
                }
                self.render_calendar();
            }
            Err(error) => {
                self.state.borrow_mut().calendar_data = None;
                self.render_calendar();
                fail(&ui, error.user_message());
            }
        }
    }

    /// Pure UI step: rebuilds cells, filter list and selected-day details from
    /// the cached month. Never touches the database.
    fn render_calendar(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let today = self.today();
        let internal = self.state.borrow();
        let year = internal.calendar_year;
        let month = internal.calendar_month;
        let mode = internal.calendar_mode;
        let selected = internal.selected_day;
        let filter = internal.calendar_filter;
        let data = internal.calendar_data.as_ref();

        let cells = if mode == 0 {
            build_cells(
                data,
                year,
                month,
                selected,
                today,
                self.week_start(),
                filter,
            )
        } else {
            Vec::new()
        };
        let week_days: Vec<WeekDayRow> = if mode == 1 {
            data.map(|data| {
                data.days
                    .iter()
                    .map(|day| WeekDayRow {
                        date: day.date.to_string().into(),
                        title: format::weekday_short_date_ru(day.date).into(),
                        summary: day_summary_text(day).into(),
                        journal: if day.summary.has_journal {
                            day_journal_text(day).into()
                        } else {
                            slint::SharedString::new()
                        },
                        selected: day.date == selected,
                        is_today: day.date == today,
                    })
                    .collect()
            })
            .unwrap_or_default()
        } else {
            Vec::new()
        };
        let mut filters = vec![CalendarHabitRow {
            id: "".into(),
            name: "Все привычки".into(),
            selected: filter.is_none(),
        }];
        if let Some(data) = data {
            for habit in &data.habits {
                filters.push(CalendarHabitRow {
                    id: habit.id.to_string().into(),
                    name: habit.name.clone().into(),
                    selected: filter == Some(habit.id),
                });
            }
        }

        // Two compact columns keep the filter list short so the selected-day
        // details stay close to the fold on small screens.
        let mut left_filters = Vec::new();
        let mut right_filters = Vec::new();
        for (index, row) in filters.into_iter().enumerate() {
            if index % 2 == 0 {
                left_filters.push(row);
            } else {
                right_filters.push(row);
            }
        }

        let state = ui.global::<AppState>();
        state.set_calendar_mode(mode);
        state.set_calendar_title(
            if mode == 1 {
                data.map(|data| format::week_range_ru(data.range.start(), data.range.end()))
                    .unwrap_or_default()
            } else {
                format::month_title_ru(year, month)
            }
            .into(),
        );
        state.set_calendar_days(ModelRc::new(VecModel::from(cells)));
        state.set_calendar_habits_left(ModelRc::new(VecModel::from(left_filters)));
        state.set_calendar_habits_right(ModelRc::new(VecModel::from(right_filters)));
        state.set_calendar_week_days(ModelRc::new(VecModel::from(week_days)));
        state.set_calendar_month_summary(
            if mode == 1 {
                range_summary_text(data, "За неделю")
            } else {
                range_summary_text(data, "За месяц")
            }
            .into(),
        );
        state.set_selected_day_title(format::long_date_ru(selected).into());

        let day = data.and_then(|data| data.days.iter().find(|day| day.date == selected));
        let Some(day) = day else {
            state.set_calendar_day_habits(ModelRc::new(VecModel::from(Vec::<DayHabitRow>::new())));
            state.set_selected_day_summary("Данных за этот день пока нет.".into());
            state.set_selected_day_journal("Записи в дневнике нет.".into());
            state.set_calendar_week_summary("".into());
            state.set_calendar_day_times("".into());
            return;
        };
        state
            .set_calendar_week_summary(week_summary_text(data, selected, self.week_start()).into());
        state.set_calendar_day_times(day.time_summary.clone().into());

        let due_rows: Vec<DayHabitRow> = day
            .habits
            .iter()
            .filter(|status| status.due)
            .map(|status| DayHabitRow {
                id: status.habit_id.to_string().into(),
                name: status.name.clone().into(),
                detail: habit_detail(status).into(),
                state: status_state(status),
            })
            .collect();
        state.set_calendar_day_habits(ModelRc::new(VecModel::from(due_rows)));
        state.set_selected_day_summary(day_summary_text(day).into());
        state.set_selected_day_journal(day_journal_text(day).into());
    }

    fn calendar_today(&self) {
        let today = self.today();
        {
            let mut state = self.state.borrow_mut();
            state.calendar_year = today.year();
            state.calendar_month = today.month();
            state.selected_day = today;
            state.calendar_data = None;
        }
        self.refresh_calendar();
    }

    fn toggle_day_habit(&self, id: &str) {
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
        let selected = self.state.borrow().selected_day;
        match self.services.habits.toggle_habit_with_offset(
            habit_id,
            selected,
            Some(self.habit_offset_minutes()),
        ) {
            Ok(_) => {
                self.state.borrow_mut().calendar_data = None;
                self.refresh_calendar();
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn shift_month(&self, delta: i32) {
        let today = self.today();
        {
            let mut state = self.state.borrow_mut();
            if state.calendar_mode == 1 {
                let step = Days::new(7 * u64::from(delta.unsigned_abs()));
                state.selected_day = if delta >= 0 {
                    state.selected_day + step
                } else {
                    state.selected_day - step
                };
                state.calendar_year = state.selected_day.year();
                state.calendar_month = state.selected_day.month();
                state.calendar_data = None;
            } else {
                let total =
                    state.calendar_year * 12 + (state.calendar_month.cast_signed() - 1) + delta;
                state.calendar_year = total.div_euclid(12);
                state.calendar_month = (total.rem_euclid(12) + 1) as u32;
                state.calendar_data = None;
                let same_month =
                    today.year() == state.calendar_year && today.month() == state.calendar_month;
                state.selected_day = if same_month {
                    today
                } else {
                    first_of_month(state.calendar_year, state.calendar_month, today)
                };
            }
        }
        self.refresh_calendar();
    }

    fn set_calendar_mode(&self, mode: i32) {
        {
            let mut state = self.state.borrow_mut();
            state.calendar_mode = mode.clamp(0, 1);
            state.calendar_data = None;
        }
        self.refresh_calendar();
    }

    fn calendar_goto_date(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let text = ui.global::<AppState>().get_calendar_goto_date().to_string();
        match parse_date(text.trim()) {
            Ok(date) => {
                {
                    let mut state = self.state.borrow_mut();
                    state.selected_day = date;
                    state.calendar_year = date.year();
                    state.calendar_month = date.month();
                    state.calendar_data = None;
                }
                self.refresh_calendar();
            }
            Err(_) => fail(&ui, "Введите дату в формате ГГГГ-ММ-ДД"),
        }
    }

    fn select_day(&self, date: &str) {
        let Some(ui) = self.ui() else {
            return;
        };
        let parsed = match parse_date(date) {
            Ok(date) => date,
            Err(message) => {
                fail(&ui, message);
                return;
            }
        };
        let week_start = self.week_start();
        let needs_load = {
            let mut state = self.state.borrow_mut();
            let previous = state.selected_day;
            state.selected_day = parsed;
            state.calendar_year = parsed.year();
            state.calendar_month = parsed.month();
            if state.calendar_mode == 1 {
                let start = week_start_date(parsed, week_start);
                let same_week = state
                    .calendar_data
                    .as_ref()
                    .is_some_and(|data| data.range.start() == start);
                if !same_week {
                    state.calendar_data = None;
                }
                !same_week
            } else {
                let same_month =
                    previous.year() == parsed.year() && previous.month() == parsed.month();
                let loaded_same = state.calendar_data.as_ref().is_some_and(|data| {
                    let first = data.range.start();
                    first.year() == parsed.year() && first.month() == parsed.month()
                });
                if !same_month && !loaded_same {
                    state.calendar_data = None;
                }
                state.calendar_data.is_none()
            }
        };
        if needs_load {
            self.refresh_calendar();
        } else {
            self.render_calendar();
        }
    }

    fn select_calendar_habit(&self, id: &str) {
        if id.is_empty() {
            self.state.borrow_mut().calendar_filter = None;
        } else {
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
            let mut state = self.state.borrow_mut();
            // Clicking the active habit again returns to "all habits".
            state.calendar_filter = if state.calendar_filter == Some(habit_id) {
                None
            } else {
                Some(habit_id)
            };
        }
        if self.state.borrow().calendar_data.is_some() {
            self.render_calendar();
        } else {
            self.refresh_calendar();
        }
    }

    fn open_journal_for_selected(&self) {
        let selected = self.state.borrow().selected_day;
        self.state.borrow_mut().journal_date = selected;
        self.navigate(3);
    }
}

fn first_of_month(year: i32, month: u32, fallback: NaiveDate) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, 1).unwrap_or(fallback)
}

fn build_cells(
    projection: Option<&CalendarMonth>,
    year: i32,
    month: u32,
    selected: NaiveDate,
    today: NaiveDate,
    week_start: DayOfWeek,
    filter: Option<HabitId>,
) -> Vec<DayCell> {
    let Some(first) = NaiveDate::from_ymd_opt(year, month, 1) else {
        return Vec::new();
    };
    let offset = (i64::from(first.weekday().num_days_from_monday())
        - i64::try_from(week_start.index()).unwrap_or(i64::MAX))
    .rem_euclid(7);
    let grid_start = first - Days::new(offset as u64);
    let by_date: BTreeMap<NaiveDate, &CalendarDay> = projection
        .map(|month| month.days.iter().map(|day| (day.date, day)).collect())
        .unwrap_or_default();

    (0..42)
        .map(|index| {
            let date = grid_start + Days::new(index);
            let in_month = date.year() == year && date.month() == month;
            let day = if in_month {
                by_date.get(&date).copied()
            } else {
                None
            };
            let (intensity, label) = match day {
                Some(day) => day_marker(day, filter),
                None => (0, String::new()),
            };
            DayCell {
                day: date.day().cast_signed(),
                in_month,
                date: date.to_string().into(),
                intensity,
                has_journal: day.is_some_and(|day| day.summary.has_journal),
                sleep_minutes: day
                    .and_then(|day| day.summary.sleep_minutes)
                    .map_or(0, u32::cast_signed),
                is_today: date == today,
                is_selected: date == selected,
                label: label.into(),
            }
        })
        .collect()
}

/// Returns `(intensity, label)` for a calendar cell.
///
/// * all habits: 0 no due habits, 1 nothing done, 2 partial, 3 all done.
/// * one habit: 0 not scheduled (or not created yet), 1 missed, 4 completed.
fn day_marker(day: &CalendarDay, filter: Option<HabitId>) -> (i32, String) {
    if let Some(habit_id) = filter {
        let Some(status) = day.status_for(habit_id) else {
            return (0, String::new());
        };
        if !status.due {
            return (0, String::new());
        }
        if status.skipped {
            return (0, "–".to_owned());
        }
        return if status.completed {
            (4, "✓".to_owned())
        } else {
            (1, "×".to_owned())
        };
    }

    let due: Vec<&DayHabitStatus> = day.habits.iter().filter(|status| status.due).collect();
    if due.is_empty() {
        return (0, String::new());
    }
    let done = due.iter().filter(|status| status.completed).count();
    let intensity = if done == 0 {
        1
    } else if done == due.len() {
        3
    } else {
        2
    };
    (intensity, format!("{done}/{}", due.len()))
}

fn status_state(status: &DayHabitStatus) -> i32 {
    if status.completed {
        0
    } else if status.skipped {
        3
    } else if status.has_entry && status.amount > 0.0 {
        1
    } else {
        2
    }
}

fn habit_detail(status: &DayHabitStatus) -> String {
    let goal = format::target_ru(status.target, &status.unit);
    if status.skipped {
        return format!("пропуск по уважительной причине · цель {goal}");
    }
    if status.completed {
        if status.has_entry && status.amount > status.target {
            format!(
                "{} из {goal} · перевыполнено",
                format::number_ru(status.amount)
            )
        } else {
            format!("{goal} · выполнено")
        }
    } else if status.has_entry && status.amount > 0.0 {
        format!("{} из {goal}", format::number_ru(status.amount))
    } else {
        format!("не отмечено · цель {goal}")
    }
}

fn day_summary_text(day: &CalendarDay) -> String {
    let summary = day.summary;
    let mut parts = Vec::new();
    if summary.due_habits > 0 {
        parts.push(format!(
            "Привычки: {} из {}",
            summary.completed_habits, summary.due_habits
        ));
    } else {
        parts.push("Привычек по графику нет".to_owned());
    }
    if let Some(minutes) = summary.sleep_minutes {
        let quality = summary
            .sleep_quality
            .map_or_else(String::new, |value| format!(" · качество {value}/5"));
        parts.push(format!("Сон: {}{quality}", format::duration_ru(minutes)));
    }
    if summary.tracked_minutes > 0 {
        parts.push(format!(
            "Полезно {} из {}",
            format::minutes_hhmm(summary.useful_minutes),
            format::minutes_hhmm(summary.tracked_minutes)
        ));
    }
    parts.push(format!("Фокус {:.0}/100", day.productivity));
    parts.join(" · ")
}

fn range_summary_text(month: Option<&CalendarMonth>, label: &str) -> String {
    let Some(month) = month else {
        return String::new();
    };
    let mut due = 0_u32;
    let mut done = 0_u32;
    let mut journal_days = 0_u32;
    let mut sleep_total = 0_u32;
    let mut sleep_nights = 0_u32;
    let mut focus_sum = 0.0_f64;
    let mut focus_days = 0_u32;
    for day in &month.days {
        let summary = day.summary;
        due += summary.due_habits;
        done += summary.completed_habits;
        if summary.has_journal {
            journal_days += 1;
        }
        if let Some(minutes) = summary.sleep_minutes {
            sleep_total += minutes;
            sleep_nights += 1;
        }
        let has_data = summary.due_habits > 0
            || summary.tracked_minutes > 0
            || summary.sleep_minutes.is_some()
            || summary.has_journal;
        if has_data {
            focus_sum += day.productivity;
            focus_days += 1;
        }
    }
    if focus_days == 0 {
        return format!("{label}: пока нет данных.");
    }
    let mut parts = Vec::new();
    parts.push(format!("привычки {done} из {due}"));
    if let Some(average) = sleep_total.checked_div(sleep_nights) {
        parts.push(format!("сон {}", format::duration_ru(average)));
    }
    parts.push(format!("дневник {journal_days} дн."));
    parts.push(format!(
        "фокус {:.0}/100",
        focus_sum / f64::from(focus_days)
    ));
    format!("{label}: {}", parts.join(" · "))
}

fn week_summary_text(
    month: Option<&CalendarMonth>,
    selected: NaiveDate,
    week_start: DayOfWeek,
) -> String {
    let Some(month) = month else {
        return String::new();
    };
    let offset = (i64::from(selected.weekday().num_days_from_monday())
        - i64::try_from(week_start.index()).unwrap_or(i64::MAX))
    .rem_euclid(7);
    let start = selected - Days::new(offset as u64);
    let end = start + Days::new(6);
    let mut due = 0_u32;
    let mut done = 0_u32;
    let mut focus_sum = 0.0_f64;
    let mut focus_days = 0_u32;
    for day in &month.days {
        if day.date < start || day.date > end {
            continue;
        }
        due += day.summary.due_habits;
        done += day.summary.completed_habits;
        let has_data = day.summary.due_habits > 0
            || day.summary.tracked_minutes > 0
            || day.summary.sleep_minutes.is_some()
            || day.summary.has_journal;
        if has_data {
            focus_sum += day.productivity;
            focus_days += 1;
        }
    }
    if due == 0 && focus_days == 0 {
        return String::new();
    }
    let mut parts = Vec::new();
    if due > 0 {
        parts.push(format!("привычки {done} из {due}"));
    }
    if focus_days > 0 {
        parts.push(format!(
            "фокус {:.0}/100",
            focus_sum / f64::from(focus_days)
        ));
    }
    format!(
        "Неделя {}: {}",
        selected.iso_week().week(),
        parts.join(" · ")
    )
}

fn day_journal_text(day: &CalendarDay) -> String {
    if !day.summary.has_journal {
        return "Записи в дневнике нет.".to_owned();
    }
    if day.journal_title.is_empty() {
        format!("Дневник: {}", day.journal_excerpt)
    } else {
        format!("Дневник «{}»: {}", day.journal_title, day.journal_excerpt)
    }
}
