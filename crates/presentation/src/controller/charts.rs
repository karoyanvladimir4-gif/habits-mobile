//! Configurable progression charts for the Insights screen.
//!
//! Every series is derived from the already computed [`InsightsOverview`], so
//! opening or re-configuring the charts never runs additional database queries.
//! The catalog contains 52 parameters grouped into six sections; the user picks
//! which ones to show (persisted in `AppSettings::chart_metrics`) and how many
//! charts to display at most (`AppSettings::chart_count`, 1..=50).

use std::collections::BTreeMap;

use chrono::{Datelike as _, NaiveDate};
use habits_application::{DailyProductivity, InsightsOverview};
use habits_domain::settings::{DEFAULT_CHART_METRICS, MAX_CHARTS};
use slint::{Color, ComponentHandle as _, ModelRc, SharedString, VecModel};

use crate::i18n::tr;
use crate::{
    AppState, AppWindow, ChartBar, ChartOption, ChartOptionRow, ChartRow, ChartView, Theme,
};

const MAX_POINTS: usize = 36;

/// One selectable chart parameter.
pub struct MetricDef {
    pub id: &'static str,
    /// Russian group heading (translated through `i18n::tr`).
    pub group: &'static str,
    /// Russian chart title (translated through `i18n::tr`).
    pub title: &'static str,
}

/// Every chart parameter available in the picker, grouped and ordered.
pub const METRICS: [MetricDef; 52] = [
    // ---- Focus ------------------------------------------------------------
    MetricDef {
        id: "focus_day",
        group: "Фокус",
        title: "Фокус по дням",
    },
    MetricDef {
        id: "focus_rolling",
        group: "Фокус",
        title: "Фокус: среднее за 7 дней",
    },
    MetricDef {
        id: "focus_cum",
        group: "Фокус",
        title: "Накопленный фокус",
    },
    MetricDef {
        id: "focus_week",
        group: "Фокус",
        title: "Фокус по неделям",
    },
    MetricDef {
        id: "focus_month",
        group: "Фокус",
        title: "Фокус по месяцам",
    },
    MetricDef {
        id: "focus_weekday",
        group: "Фокус",
        title: "Фокус по дням недели",
    },
    MetricDef {
        id: "focus_habit_comp",
        group: "Фокус",
        title: "Фокус: компонент привычек",
    },
    MetricDef {
        id: "focus_time_comp",
        group: "Фокус",
        title: "Фокус: компонент времени",
    },
    MetricDef {
        id: "focus_sleep_comp",
        group: "Фокус",
        title: "Фокус: компонент сна",
    },
    MetricDef {
        id: "focus_components",
        group: "Фокус",
        title: "Компоненты фокуса",
    },
    // ---- Habits -----------------------------------------------------------
    MetricDef {
        id: "habits_day",
        group: "Привычки",
        title: "Привычки по дням",
    },
    MetricDef {
        id: "habits_cum",
        group: "Привычки",
        title: "Накопленные привычки",
    },
    MetricDef {
        id: "habits_completed",
        group: "Привычки",
        title: "Выполнено привычек по дням",
    },
    MetricDef {
        id: "habits_due",
        group: "Привычки",
        title: "Плановых привычек по дням",
    },
    MetricDef {
        id: "habits_week",
        group: "Привычки",
        title: "Привычки по неделям",
    },
    MetricDef {
        id: "habits_month",
        group: "Привычки",
        title: "Привычки по месяцам",
    },
    MetricDef {
        id: "habits_weekday",
        group: "Привычки",
        title: "Привычки по дням недели",
    },
    MetricDef {
        id: "habit_rate",
        group: "Привычки",
        title: "Рейтинг привычек",
    },
    MetricDef {
        id: "habit_raw",
        group: "Привычки",
        title: "Сырой процент выполнения",
    },
    MetricDef {
        id: "habit_streak_current",
        group: "Привычки",
        title: "Серии привычек",
    },
    MetricDef {
        id: "habit_streak_longest",
        group: "Привычки",
        title: "Лучшие серии привычек",
    },
    MetricDef {
        id: "habit_completed_total",
        group: "Привычки",
        title: "Выполнений по привычкам",
    },
    MetricDef {
        id: "habit_amount",
        group: "Привычки",
        title: "Суммарное количество по привычкам",
    },
    MetricDef {
        id: "habit_expected",
        group: "Привычки",
        title: "Ожидаемые выполнения по привычкам",
    },
    // ---- Sleep ------------------------------------------------------------
    MetricDef {
        id: "sleep_day",
        group: "Сон",
        title: "Сон по дням",
    },
    MetricDef {
        id: "sleep_goal",
        group: "Сон",
        title: "Сон и цель",
    },
    MetricDef {
        id: "sleep_rolling",
        group: "Сон",
        title: "Сон: среднее за 7 дней",
    },
    MetricDef {
        id: "sleep_week",
        group: "Сон",
        title: "Сон по неделям",
    },
    MetricDef {
        id: "sleep_weekday",
        group: "Сон",
        title: "Сон по дням недели",
    },
    MetricDef {
        id: "sleep_debt",
        group: "Сон",
        title: "Недосып к цели",
    },
    MetricDef {
        id: "sleep_surplus",
        group: "Сон",
        title: "Запас сна над целью",
    },
    MetricDef {
        id: "sleep_cum",
        group: "Сон",
        title: "Накопленный сон",
    },
    // ---- Time -------------------------------------------------------------
    MetricDef {
        id: "time_useful",
        group: "Время",
        title: "Полезное время по дням",
    },
    MetricDef {
        id: "time_wasted",
        group: "Время",
        title: "Бесполезное время по дням",
    },
    MetricDef {
        id: "time_neutral",
        group: "Время",
        title: "Нейтральное время по дням",
    },
    MetricDef {
        id: "time_tracked",
        group: "Время",
        title: "Учтённое время по дням",
    },
    MetricDef {
        id: "time_useful_share",
        group: "Время",
        title: "Доля полезного времени",
    },
    MetricDef {
        id: "time_wasted_share",
        group: "Время",
        title: "Доля бесполезного времени",
    },
    MetricDef {
        id: "time_useful_cum",
        group: "Время",
        title: "Накопленное полезное время",
    },
    MetricDef {
        id: "time_useful_week",
        group: "Время",
        title: "Полезное время по неделям",
    },
    MetricDef {
        id: "time_useful_weekday",
        group: "Время",
        title: "Полезное время по дням недели",
    },
    MetricDef {
        id: "time_tracked_weekday",
        group: "Время",
        title: "Учтённое время по дням недели",
    },
    // ---- Journal ----------------------------------------------------------
    MetricDef {
        id: "journal_day",
        group: "Дневник",
        title: "Дневник по дням",
    },
    MetricDef {
        id: "journal_week",
        group: "Дневник",
        title: "Дневник по неделям",
    },
    MetricDef {
        id: "journal_weekday",
        group: "Дневник",
        title: "Дневник по дням недели",
    },
    MetricDef {
        id: "mood_day",
        group: "Дневник",
        title: "Настроение по дням",
    },
    MetricDef {
        id: "mood_rolling",
        group: "Дневник",
        title: "Настроение: среднее за 7 дней",
    },
    MetricDef {
        id: "mood_weekday",
        group: "Дневник",
        title: "Настроение по дням недели",
    },
    MetricDef {
        id: "energy_day",
        group: "Дневник",
        title: "Энергия по дням",
    },
    MetricDef {
        id: "energy_rolling",
        group: "Дневник",
        title: "Энергия: среднее за 7 дней",
    },
    MetricDef {
        id: "energy_weekday",
        group: "Дневник",
        title: "Энергия по дням недели",
    },
    // ---- Achievements -----------------------------------------------------
    MetricDef {
        id: "achievements",
        group: "Достижения",
        title: "Прогресс достижений",
    },
];

/// Palette snapshot taken from the active theme.
#[derive(Clone, Copy)]
struct Palette {
    accent: Color,
    indigo: Color,
    green: Color,
    good: Color,
    warning: Color,
}

fn clamp_pct(value: f64) -> i32 {
    if value.is_finite() {
        #[allow(clippy::cast_possible_truncation)]
        {
            value.round().clamp(0.0, 100.0) as i32
        }
    } else {
        0
    }
}

fn buckets(values: &[f64], max_points: usize) -> Vec<f64> {
    if values.len() <= max_points || max_points == 0 {
        return values.to_vec();
    }
    let size = values.len().div_ceil(max_points);
    values
        .chunks(size)
        .map(|chunk| chunk.iter().sum::<f64>() / chunk.len() as f64)
        .collect()
}

/// Bucket an optional series; a bucket with no observations stays `None`
/// (a gap), while a real zero remains `Some(0.0)`.
fn buckets_opt(values: &[Option<f64>], max_points: usize) -> Vec<Option<f64>> {
    if values.len() <= max_points || max_points == 0 {
        return values.to_vec();
    }
    let size = values.len().div_ceil(max_points);
    values
        .chunks(size)
        .map(|chunk| {
            let present: Vec<f64> = chunk
                .iter()
                .flatten()
                .copied()
                .filter(|value| value.is_finite())
                .collect();
            if present.is_empty() {
                None
            } else {
                Some(avg(&present))
            }
        })
        .collect()
}

fn to_model(values: &[(f64, Color)]) -> ModelRc<ChartBar> {
    let bars: Vec<ChartBar> = values
        .iter()
        .map(|(value, color)| ChartBar {
            label: SharedString::new(),
            value: clamp_pct(*value),
            color: *color,
            missing: false,
        })
        .collect();
    ModelRc::new(VecModel::from(bars))
}

fn to_model_opt(values: &[(Option<f64>, Color)]) -> ModelRc<ChartBar> {
    let bars: Vec<ChartBar> = values
        .iter()
        .map(|(value, color)| ChartBar {
            label: SharedString::new(),
            value: value.map_or(0, clamp_pct),
            color: *color,
            missing: value.is_none(),
        })
        .collect();
    ModelRc::new(VecModel::from(bars))
}

fn series(values: &[f64], color: Color) -> ModelRc<ChartBar> {
    let pairs: Vec<(f64, Color)> = buckets(values, MAX_POINTS)
        .into_iter()
        .map(|value| (value, color))
        .collect();
    to_model(&pairs)
}

fn series_opt(values: &[Option<f64>], color: Color) -> ModelRc<ChartBar> {
    let pairs: Vec<(Option<f64>, Color)> = buckets_opt(values, MAX_POINTS)
        .into_iter()
        .map(|value| (value, color))
        .collect();
    to_model_opt(&pairs)
}

fn observed_avg(values: &[Option<f64>]) -> Option<f64> {
    let present: Vec<f64> = values
        .iter()
        .flatten()
        .copied()
        .filter(|value| value.is_finite())
        .collect();
    if present.is_empty() {
        None
    } else {
        Some(avg(&present))
    }
}

fn observed_max(values: &[Option<f64>]) -> Option<f64> {
    values
        .iter()
        .flatten()
        .copied()
        .filter(|value| value.is_finite())
        .fold(None, |best: Option<f64>, value| {
            Some(best.map_or(value, |current| current.max(value)))
        })
}

fn cumulative(values: &[f64]) -> Vec<f64> {
    let mut sum = 0.0;
    let mut out = Vec::with_capacity(values.len());
    for value in values {
        sum += value.max(0.0);
        out.push(sum);
    }
    let max = out.last().copied().unwrap_or(0.0);
    if max > 0.0 {
        for value in &mut out {
            *value = *value / max * 100.0;
        }
    }
    out
}

fn avg(values: &[f64]) -> f64 {
    if values.is_empty() {
        0.0
    } else {
        values.iter().sum::<f64>() / values.len() as f64
    }
}

fn max_of(values: &[f64]) -> f64 {
    values.iter().copied().fold(0.0, f64::max)
}

fn sum_of(values: &[f64]) -> f64 {
    values.iter().copied().sum()
}

/// `Option` series helpers: missing days stay gaps, not zeros.
fn plain(values: &[Option<f64>]) -> Vec<f64> {
    values.iter().map(|value| value.unwrap_or(0.0)).collect()
}

/// Rolling mean over the trailing `window` days. Returns a gap until enough
/// observations (at least `min_observations`) are present in the window, so a
/// single day of data cannot masquerade as a stable 7-day average.
fn rolling_avg_opt(
    values: &[Option<f64>],
    window: usize,
    min_observations: usize,
) -> Vec<Option<f64>> {
    let window = window.max(1);
    let minimum = min_observations.clamp(1, window);
    let mut out = Vec::with_capacity(values.len());
    for index in 0..values.len() {
        let start = index.saturating_sub(window - 1);
        let slice: Vec<f64> = values[start..=index]
            .iter()
            .flatten()
            .copied()
            .filter(|value| value.is_finite())
            .collect();
        if slice.len() < minimum {
            out.push(None);
        } else {
            out.push(Some(avg(&slice)));
        }
    }
    out
}

fn week_key(date: NaiveDate) -> i64 {
    let week = date.iso_week();
    i64::from(week.year()) * 100 + i64::from(week.week())
}

/// Mean per ISO week over the days that have a value.
fn by_week(daily: &[DailyProductivity], values: &[Option<f64>]) -> Vec<f64> {
    let mut weeks: BTreeMap<i64, (f64, u32)> = BTreeMap::new();
    for (day, value) in daily.iter().zip(values) {
        if let Some(value) = value {
            let entry = weeks.entry(week_key(day.date)).or_insert((0.0, 0));
            entry.0 += value;
            entry.1 += 1;
        }
    }
    weeks
        .values()
        .map(|(sum, count)| {
            if *count > 0 {
                sum / f64::from(*count)
            } else {
                0.0
            }
        })
        .collect()
}

/// Mean per calendar month over the days that have a value.
fn by_month(daily: &[DailyProductivity], values: &[Option<f64>]) -> Vec<f64> {
    let mut months: BTreeMap<i32, (f64, u32)> = BTreeMap::new();
    for (day, value) in daily.iter().zip(values) {
        if let Some(value) = value {
            let key = day.date.year() * 12 + i32::try_from(day.date.month0()).unwrap_or(0);
            let entry = months.entry(key).or_insert((0.0, 0));
            entry.0 += value;
            entry.1 += 1;
        }
    }
    months
        .values()
        .map(|(sum, count)| {
            if *count > 0 {
                sum / f64::from(*count)
            } else {
                0.0
            }
        })
        .collect()
}

/// Mean per weekday (Monday first) with weekdays without observations as gaps.
fn by_weekday_opt(daily: &[DailyProductivity], values: &[Option<f64>]) -> Vec<Option<f64>> {
    let mut buckets: [Vec<f64>; 7] = std::array::from_fn(|_| Vec::new());
    for (day, value) in daily.iter().zip(values) {
        if let Some(value) = value
            && value.is_finite()
        {
            buckets[day.date.weekday().num_days_from_monday() as usize].push(*value);
        }
    }
    buckets
        .iter()
        .map(|values| {
            if values.is_empty() {
                None
            } else {
                Some(avg(values))
            }
        })
        .collect()
}

fn scaled_opt_chart(raw: &[Option<f64>], color: Color) -> (ModelRc<ChartBar>, String) {
    let max = observed_max(raw).unwrap_or(0.0).max(1.0);
    let scaled: Vec<Option<f64>> = raw
        .iter()
        .map(|value| value.map(|value| value / max * 100.0))
        .collect();
    let shown = buckets_opt(raw, MAX_POINTS);
    let caption = match (observed_avg(&shown), observed_max(&shown)) {
        (Some(average), Some(maximum)) => format!("avg {average:.0} / max {maximum:.0}"),
        _ => "нет данных".to_owned(),
    };
    (series_opt(&scaled, color), caption)
}

/// Bars normalised to the maximum value; caption shows raw average and maximum.
fn scaled_chart(raw: &[f64], color: Color) -> (ModelRc<ChartBar>, String) {
    let max = max_of(raw).max(1.0);
    let scaled: Vec<f64> = raw.iter().map(|value| value / max * 100.0).collect();
    let shown = buckets(raw, MAX_POINTS);
    (
        series(&scaled, color),
        format!("avg {:.0} / max {:.0}", avg(&shown), max_of(&shown)),
    )
}

/// Percentage series: raw values are already 0..100.
fn percent_chart(values: &[f64], color: Color) -> (ModelRc<ChartBar>, String) {
    let shown = buckets(values, MAX_POINTS);
    (
        series(values, color),
        format!("avg {:.0}% / max {:.0}%", avg(&shown), max_of(&shown)),
    )
}

fn percent_opt_chart(values: &[Option<f64>], color: Color) -> (ModelRc<ChartBar>, String) {
    let shown = buckets_opt(values, MAX_POINTS);
    let caption = match (observed_avg(&shown), observed_max(&shown)) {
        (Some(average), Some(max)) => {
            let count = shown.iter().flatten().count();
            format!("avg {average:.0}% / max {max:.0}% · точек: {count}")
        }
        _ => "нет данных".to_owned(),
    };
    (series_opt(values, color), caption)
}

/// 0..100 score series (focus-like): no percent sign in the caption.
fn score_chart(values: &[f64], color: Color) -> (ModelRc<ChartBar>, String) {
    let shown = buckets(values, MAX_POINTS);
    (
        series(values, color),
        format!("avg {:.0} / max {:.0}", avg(&shown), max_of(&shown)),
    )
}

fn score_opt_chart(values: &[Option<f64>], color: Color) -> (ModelRc<ChartBar>, String) {
    let shown = buckets_opt(values, MAX_POINTS);
    let caption = match (observed_avg(&shown), observed_max(&shown)) {
        (Some(average), Some(max)) => {
            let count = shown.iter().flatten().count();
            format!("avg {average:.0} / max {max:.0} · точек: {count}")
        }
        _ => "нет данных".to_owned(),
    };
    (series_opt(values, color), caption)
}

fn rolling_opt_chart(
    values: &[Option<f64>],
    color: Color,
    percent: bool,
) -> (ModelRc<ChartBar>, String) {
    let shown = buckets_opt(values, MAX_POINTS);
    let suffix = if percent { "%" } else { "" };
    let caption = observed_avg(&shown).map_or_else(
        || "нет данных".to_owned(),
        |average| format!("avg {average:.0}{suffix}"),
    );
    (series_opt(values, color), caption)
}

/// Five-point diary rating (mood/energy) mapped to 0..100.
fn rating_opt_chart(values: &[Option<f64>], color: Color) -> (ModelRc<ChartBar>, String) {
    let shown = buckets_opt(values, MAX_POINTS);
    let caption = match observed_avg(&shown) {
        Some(average) => format!("avg {:.1} / 5", average / 20.0),
        None => "avg — / 5".to_owned(),
    };
    (series_opt(values, color), caption)
}

/// Empty or tiny series are still valid; an unknown id falls back to zeros.
fn build_series(
    id: &str,
    overview: &InsightsOverview,
    palette: &Palette,
    sleep_goal_minutes: u32,
) -> (ModelRc<ChartBar>, String) {
    let daily = &overview.productivity_by_day;
    let goal = f64::from(sleep_goal_minutes.max(1));

    // Per-day building blocks, computed lazily per metric through closures.
    let focus_opt: Vec<Option<f64>> = daily
        .iter()
        .map(|day| day.has_data.then_some(day.score))
        .collect();
    let focus = plain(&focus_opt);
    let habits_opt: Vec<Option<f64>> = daily
        .iter()
        .map(|day| {
            (day.due_habits > 0)
                .then(|| f64::from(day.completed_habits) / f64::from(day.due_habits) * 100.0)
        })
        .collect();
    let completed: Vec<f64> = daily
        .iter()
        .map(|day| f64::from(day.completed_habits))
        .collect();
    let due: Vec<f64> = daily.iter().map(|day| f64::from(day.due_habits)).collect();
    let sleep_opt: Vec<Option<f64>> = daily
        .iter()
        .map(|day| {
            day.sleep_minutes
                .map(|minutes| f64::from(minutes) / 720.0 * 100.0)
        })
        .collect();
    let useful: Vec<f64> = daily
        .iter()
        .map(|day| f64::from(day.useful_minutes))
        .collect();
    let wasted: Vec<f64> = daily
        .iter()
        .map(|day| f64::from(day.wasted_minutes))
        .collect();
    let tracked: Vec<f64> = daily
        .iter()
        .map(|day| f64::from(day.tracked_minutes))
        .collect();
    let neutral: Vec<f64> = daily
        .iter()
        .map(|day| {
            f64::from(
                day.tracked_minutes
                    .saturating_sub(day.useful_minutes + day.wasted_minutes),
            )
        })
        .collect();
    let tracked_opt: Vec<Option<f64>> = daily
        .iter()
        .map(|day| (day.tracked_minutes > 0).then_some(f64::from(day.tracked_minutes)))
        .collect();
    let useful_opt: Vec<Option<f64>> = daily
        .iter()
        .map(|day| (day.tracked_minutes > 0).then_some(f64::from(day.useful_minutes)))
        .collect();
    let journal: Vec<f64> = daily
        .iter()
        .map(|day| if day.has_journal { 100.0 } else { 0.0 })
        .collect();
    let mood_opt: Vec<Option<f64>> = daily
        .iter()
        .map(|day| day.mood.map(|mood| f64::from(mood) / 5.0 * 100.0))
        .collect();
    let energy_opt: Vec<Option<f64>> = daily
        .iter()
        .map(|day| day.energy.map(|energy| f64::from(energy) / 5.0 * 100.0))
        .collect();
    let habit_comp_opt: Vec<Option<f64>> = daily.iter().map(|day| day.habit_component).collect();
    let time_comp_opt: Vec<Option<f64>> = daily.iter().map(|day| day.time_component).collect();
    let sleep_comp_opt: Vec<Option<f64>> = daily.iter().map(|day| day.sleep_component).collect();

    match id {
        // ---- Focus --------------------------------------------------------
        "focus_day" => score_opt_chart(&focus_opt, palette.accent),
        "focus_rolling" => {
            rolling_opt_chart(&rolling_avg_opt(&focus_opt, 7, 3), palette.accent, false)
        }
        "focus_cum" => (
            series(&cumulative(&focus), palette.indigo),
            format!("sum {:.0}", sum_of(&focus)),
        ),
        "focus_week" => score_chart(&by_week(daily, &focus_opt), palette.accent),
        "focus_month" => score_chart(&by_month(daily, &focus_opt), palette.accent),
        "focus_weekday" => score_opt_chart(&by_weekday_opt(daily, &focus_opt), palette.accent),
        "focus_habit_comp" => percent_opt_chart(&habit_comp_opt, palette.accent),
        "focus_time_comp" => percent_opt_chart(&time_comp_opt, palette.warning),
        "focus_sleep_comp" => percent_opt_chart(&sleep_comp_opt, palette.indigo),
        "focus_components" => {
            let components: Vec<(Option<f64>, Color)> = vec![
                (overview.habit_component_average, palette.accent),
                (overview.time_component_average, palette.warning),
                (overview.sleep_component_average, palette.indigo),
            ];
            let label =
                |value: Option<f64>| value.map_or_else(|| "—".to_owned(), |v| format!("{v:.0}%"));
            (
                to_model_opt(&components),
                format!(
                    "{} / {} / {}",
                    label(overview.habit_component_average),
                    label(overview.time_component_average),
                    label(overview.sleep_component_average)
                ),
            )
        }

        // ---- Habits -------------------------------------------------------
        "habits_day" => percent_opt_chart(&habits_opt, palette.green),
        "habits_cum" => (
            series(&cumulative(&completed), palette.good),
            format!("sum {:.0}", sum_of(&completed)),
        ),
        "habits_completed" => scaled_chart(&completed, palette.green),
        "habits_due" => scaled_chart(&due, palette.indigo),
        "habits_week" => percent_chart(&by_week(daily, &habits_opt), palette.green),
        "habits_month" => percent_chart(&by_month(daily, &habits_opt), palette.green),
        "habits_weekday" => percent_opt_chart(&by_weekday_opt(daily, &habits_opt), palette.green),
        "habit_rate" => {
            let rates: Vec<f64> = overview
                .habit_stats
                .iter()
                .map(|stat| stat.completion_rate * 100.0)
                .collect();
            (
                series(&rates, palette.accent),
                format!("avg {:.0}%", avg(&rates)),
            )
        }
        "habit_raw" => {
            let rates: Vec<f64> = overview
                .habit_stats
                .iter()
                .map(|stat| stat.raw_completion_ratio * 100.0)
                .collect();
            (
                series(&rates, palette.accent),
                format!("avg {:.0}%", avg(&rates)),
            )
        }
        "habit_streak_current" => {
            let raw: Vec<f64> = overview
                .habit_stats
                .iter()
                .map(|stat| f64::from(stat.current_streak))
                .collect();
            let max = max_of(&raw).max(1.0);
            let scaled: Vec<f64> = raw.iter().map(|value| value / max * 100.0).collect();
            (
                series(&scaled, palette.green),
                format!("max {:.0}", max_of(&raw)),
            )
        }
        "habit_streak_longest" => {
            let raw: Vec<f64> = overview
                .habit_stats
                .iter()
                .map(|stat| f64::from(stat.longest_streak))
                .collect();
            let max = max_of(&raw).max(1.0);
            let scaled: Vec<f64> = raw.iter().map(|value| value / max * 100.0).collect();
            (
                series(&scaled, palette.good),
                format!("max {:.0}", max_of(&raw)),
            )
        }
        "habit_completed_total" => {
            let raw: Vec<f64> = overview
                .habit_stats
                .iter()
                .map(|stat| f64::from(stat.completed))
                .collect();
            let max = max_of(&raw).max(1.0);
            let scaled: Vec<f64> = raw.iter().map(|value| value / max * 100.0).collect();
            (
                series(&scaled, palette.accent),
                format!("sum {:.0}", sum_of(&raw)),
            )
        }
        "habit_amount" => {
            let raw: Vec<f64> = overview
                .habit_stats
                .iter()
                .map(|stat| stat.total_amount)
                .collect();
            let max = max_of(&raw).max(1.0);
            let scaled: Vec<f64> = raw.iter().map(|value| value / max * 100.0).collect();
            (
                series(&scaled, palette.green),
                format!("sum {:.0}", sum_of(&raw)),
            )
        }
        "habit_expected" => {
            let raw: Vec<f64> = overview
                .habit_stats
                .iter()
                .map(|stat| stat.expected_completions)
                .collect();
            let max = max_of(&raw).max(1.0);
            let scaled: Vec<f64> = raw.iter().map(|value| value / max * 100.0).collect();
            (
                series(&scaled, palette.indigo),
                format!("sum {:.0}", sum_of(&raw)),
            )
        }

        // ---- Sleep --------------------------------------------------------
        "sleep_day" => percent_opt_chart(&sleep_opt, palette.indigo),
        "sleep_goal" => {
            let deviation: Vec<(Option<f64>, Color)> = daily
                .iter()
                .map(|day| match day.sleep_minutes {
                    Some(minutes) => {
                        let value = f64::from(minutes);
                        let diff = (value - goal).abs() / goal * 100.0;
                        let color = if value >= goal {
                            palette.good
                        } else {
                            palette.warning
                        };
                        (Some(diff.min(100.0)), color)
                    }
                    None => (None, palette.warning),
                })
                .collect();
            let in_goal = daily
                .iter()
                .filter(|day| {
                    day.sleep_minutes
                        .is_some_and(|minutes| f64::from(minutes) >= goal)
                })
                .count();
            let with_sleep = daily
                .iter()
                .filter(|day| day.sleep_minutes.is_some())
                .count();
            (
                to_model_opt(&deviation),
                format!("{in_goal} / {with_sleep}"),
            )
        }
        "sleep_rolling" => {
            rolling_opt_chart(&rolling_avg_opt(&sleep_opt, 7, 3), palette.indigo, true)
        }
        "sleep_week" => percent_chart(&by_week(daily, &sleep_opt), palette.indigo),
        "sleep_weekday" => percent_opt_chart(&by_weekday_opt(daily, &sleep_opt), palette.indigo),
        "sleep_debt" => {
            let debt: Vec<Option<f64>> = daily
                .iter()
                .map(|day| {
                    day.sleep_minutes.map(|minutes| {
                        if f64::from(minutes) < goal {
                            ((goal - f64::from(minutes)) / goal * 100.0).min(100.0)
                        } else {
                            0.0
                        }
                    })
                })
                .collect();
            percent_opt_chart(&debt, palette.warning)
        }
        "sleep_surplus" => {
            let surplus: Vec<Option<f64>> = daily
                .iter()
                .map(|day| {
                    day.sleep_minutes.map(|minutes| {
                        if f64::from(minutes) > goal {
                            ((f64::from(minutes) - goal) / goal * 100.0).min(100.0)
                        } else {
                            0.0
                        }
                    })
                })
                .collect();
            percent_opt_chart(&surplus, palette.good)
        }
        "sleep_cum" => {
            let raw: Vec<f64> = daily
                .iter()
                .map(|day| f64::from(day.sleep_minutes.unwrap_or(0)) / 60.0)
                .collect();
            (
                series(&cumulative(&raw), palette.indigo),
                format!("sum {:.1} h", sum_of(&raw)),
            )
        }

        // ---- Time ---------------------------------------------------------
        "time_useful" => scaled_chart(&useful, palette.accent),
        "time_wasted" => scaled_chart(&wasted, palette.warning),
        "time_neutral" => scaled_chart(&neutral, palette.indigo),
        "time_tracked" => scaled_chart(&tracked, palette.accent),
        "time_useful_share" => {
            let share: Vec<Option<f64>> = daily
                .iter()
                .map(|day| {
                    (day.tracked_minutes > 0).then(|| {
                        f64::from(day.useful_minutes) / f64::from(day.tracked_minutes) * 100.0
                    })
                })
                .collect();
            percent_opt_chart(&share, palette.accent)
        }
        "time_wasted_share" => {
            let share: Vec<Option<f64>> = daily
                .iter()
                .map(|day| {
                    (day.tracked_minutes > 0).then(|| {
                        f64::from(day.wasted_minutes) / f64::from(day.tracked_minutes) * 100.0
                    })
                })
                .collect();
            percent_opt_chart(&share, palette.warning)
        }
        "time_useful_cum" => (
            series(&cumulative(&useful), palette.accent),
            format!("sum {:.0} min", sum_of(&useful)),
        ),
        "time_useful_week" => scaled_chart(&by_week(daily, &useful_opt), palette.accent),
        "time_useful_weekday" => {
            scaled_opt_chart(&by_weekday_opt(daily, &useful_opt), palette.accent)
        }
        "time_tracked_weekday" => {
            scaled_opt_chart(&by_weekday_opt(daily, &tracked_opt), palette.indigo)
        }

        // ---- Journal ------------------------------------------------------
        "journal_day" => {
            let journal_days = daily.iter().filter(|day| day.has_journal).count();
            (
                series(&journal, palette.indigo),
                format!("{journal_days} / {}", daily.len()),
            )
        }
        "journal_week" => {
            let mut counts: BTreeMap<i64, f64> = BTreeMap::new();
            for day in daily.iter().filter(|day| day.has_journal) {
                *counts.entry(week_key(day.date)).or_insert(0.0) += 1.0;
            }
            let weekly: Vec<f64> = counts.into_values().collect();
            scaled_chart(&weekly, palette.indigo)
        }
        "journal_weekday" => {
            let flag: Vec<Option<f64>> = daily
                .iter()
                .map(|day| Some(if day.has_journal { 100.0 } else { 0.0 }))
                .collect();
            percent_opt_chart(&by_weekday_opt(daily, &flag), palette.indigo)
        }
        "mood_day" => rating_opt_chart(&mood_opt, palette.accent),
        "mood_rolling" => rating_opt_chart(&rolling_avg_opt(&mood_opt, 7, 3), palette.accent),
        "mood_weekday" => rating_opt_chart(&by_weekday_opt(daily, &mood_opt), palette.accent),
        "energy_day" => rating_opt_chart(&energy_opt, palette.indigo),
        "energy_rolling" => rating_opt_chart(&rolling_avg_opt(&energy_opt, 7, 3), palette.indigo),
        "energy_weekday" => rating_opt_chart(&by_weekday_opt(daily, &energy_opt), palette.indigo),

        // ---- Achievements -------------------------------------------------
        "achievements" => {
            let achievements: Vec<(f64, Color)> = overview
                .achievements
                .iter()
                .map(|achievement| {
                    let target = f64::from(achievement.target.max(1));
                    let pct = f64::from(achievement.current) / target * 100.0;
                    (
                        pct,
                        if achievement.unlocked {
                            palette.good
                        } else {
                            palette.accent
                        },
                    )
                })
                .collect();
            let unlocked = overview
                .achievements
                .iter()
                .filter(|achievement| achievement.unlocked)
                .count();
            (
                to_model(&achievements),
                format!("{unlocked} / {}", overview.achievements.len()),
            )
        }

        _ => (series(&[], palette.accent), String::new()),
    }
}

fn empty_view() -> ChartView {
    ChartView {
        title: SharedString::new(),
        caption: SharedString::new(),
        bars: ModelRc::new(VecModel::from(Vec::<ChartBar>::new())),
    }
}

/// Selected metric indices in display order (first `chart_count` of them).
fn visible_indices(chart_count: u32, chart_metrics: &[String]) -> Vec<usize> {
    let limit = usize::try_from(chart_count.clamp(1, MAX_CHARTS)).unwrap_or(20);
    let mut indices: Vec<usize> = Vec::new();
    for id in chart_metrics {
        if let Some(index) = METRICS.iter().position(|metric| metric.id == id.as_str())
            && !indices.contains(&index)
        {
            indices.push(index);
        }
    }
    indices.truncate(limit);
    indices
}

/// Publishes the configurable progression charts and the picker model.
/// Whether a chart metric belongs to a module that is currently enabled.
pub(super) fn metric_allowed(
    id: &str,
    features: &habits_domain::settings::FeatureSettings,
) -> bool {
    if id.starts_with("sleep_") || id == "focus_sleep_comp" {
        features.sleep
    } else if id.starts_with("time_") || id == "focus_time_comp" {
        features.time_tracking
    } else if id.starts_with("journal_") || id.starts_with("mood_") || id.starts_with("energy_") {
        features.journal
    } else if id == "achievements" {
        features.achievements
    } else {
        true
    }
}

pub(super) fn populate_charts(
    ui: &AppWindow,
    overview: &InsightsOverview,
    sleep_goal_minutes: u32,
    chart_count: u32,
    chart_metrics: &[String],
    features: &habits_domain::settings::FeatureSettings,
) {
    let state = ui.global::<AppState>();
    let theme = ui.global::<Theme>();
    let palette = Palette {
        accent: theme.get_accent(),
        indigo: theme.get_indigo(),
        green: theme.get_green(),
        good: theme.get_good(),
        warning: theme.get_warning(),
    };

    let selected: Vec<bool> = METRICS
        .iter()
        .map(|metric| {
            metric_allowed(metric.id, features)
                && chart_metrics.iter().any(|id| id.as_str() == metric.id)
        })
        .collect();
    let selected_total = selected.iter().filter(|value| **value).count();
    let count = chart_count.clamp(1, MAX_CHARTS);
    let shown: Vec<usize> = visible_indices(count, chart_metrics)
        .into_iter()
        .filter(|index| metric_allowed(METRICS[*index].id, features))
        .collect();
    let available_total = METRICS
        .iter()
        .filter(|metric| metric_allowed(metric.id, features))
        .count();

    // Charts, two per row. The last row may carry a single chart.
    let views: Vec<ChartView> = shown
        .iter()
        .map(|index| {
            let metric = &METRICS[*index];
            let (bars, caption) = build_series(metric.id, overview, &palette, sleep_goal_minutes);
            ChartView {
                title: tr(metric.title).into(),
                caption: caption.into(),
                bars,
            }
        })
        .collect();
    let rows: Vec<ChartRow> = views
        .chunks(2)
        .map(|pair| ChartRow {
            left: pair[0].clone(),
            right: pair.get(1).cloned().unwrap_or_else(empty_view),
            has_right: pair.len() > 1,
        })
        .collect();
    state.set_chart_rows(ModelRc::new(VecModel::from(rows)));

    // Picker: options grouped by section, two chips per row; a new section
    // starts on a fresh row so headings never split.
    let option = |index: usize| ChartOption {
        index: i32::try_from(index).unwrap_or(0),
        title: tr(METRICS[index].title).into(),
        selected: selected[index],
    };
    let mut option_rows: Vec<ChartOptionRow> = Vec::new();
    let mut start = 0;
    while start < METRICS.len() {
        let group = METRICS[start].group;
        let end = METRICS[start..]
            .iter()
            .position(|metric| metric.group != group)
            .map_or(METRICS.len(), |offset| start + offset);
        let members: Vec<usize> = (start..end)
            .filter(|index| metric_allowed(METRICS[*index].id, features))
            .collect();
        if members.is_empty() {
            start = end;
            continue;
        }
        for (row_index, pair) in members.chunks(2).enumerate() {
            option_rows.push(ChartOptionRow {
                left: option(pair[0]),
                right: pair.get(1).map_or_else(
                    || ChartOption {
                        index: -1,
                        title: SharedString::new(),
                        selected: false,
                    },
                    |index| option(*index),
                ),
                has_right: pair.len() > 1,
                group: if row_index == 0 {
                    tr(group).into()
                } else {
                    SharedString::new()
                },
                starts_group: row_index == 0,
            });
        }
        start = end;
    }
    state.set_chart_option_rows(ModelRc::new(VecModel::from(option_rows)));

    // Texts.
    let shown_total = shown.len();
    state.set_charts_title(format!("{}: {shown_total}", tr("Графики прогресса")).into());
    state.set_charts_summary(
        format!(
            "{}: {selected_total} / {} · {}: {shown_total}",
            tr("выбрано"),
            available_total,
            tr("показано")
        )
        .into(),
    );
    state.set_charts_count(i32::try_from(count).unwrap_or(20));
    state.set_charts_count_label(count.to_string().into());
}

/// Resets the classic twenty charts (used by «Сбросить» in the picker).
pub(super) fn default_chart_metrics() -> Vec<String> {
    DEFAULT_CHART_METRICS
        .iter()
        .map(|id| (*id).to_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_has_unique_ids_and_sections() {
        let mut ids: Vec<&str> = METRICS.iter().map(|metric| metric.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), METRICS.len(), "metric ids must be unique");
        assert_eq!(METRICS.len(), 52);
        // Groups are contiguous in the catalog.
        let mut seen: Vec<&str> = Vec::new();
        for metric in &METRICS {
            if seen.last() != Some(&metric.group) {
                assert!(
                    !seen.contains(&metric.group),
                    "group {} is not contiguous",
                    metric.group
                );
                seen.push(metric.group);
            }
        }
        assert_eq!(seen.len(), 6);
    }

    #[test]
    fn defaults_reference_known_metrics() {
        for id in DEFAULT_CHART_METRICS {
            assert!(
                METRICS.iter().any(|metric| metric.id == id),
                "default metric {id} is missing from the catalog"
            );
        }
        assert_eq!(DEFAULT_CHART_METRICS.len(), 20);
    }

    #[test]
    fn visible_indices_keep_order_skip_unknown_and_limit_count() {
        let metrics = vec![
            "sleep_day".to_owned(),
            "unknown_metric".to_owned(),
            "focus_day".to_owned(),
            "sleep_day".to_owned(),
        ];
        let visible = visible_indices(20, &metrics);
        assert_eq!(visible.len(), 2);
        assert_eq!(METRICS[visible[0]].id, "sleep_day");
        assert_eq!(METRICS[visible[1]].id, "focus_day");
        assert_eq!(visible_indices(1, &metrics).len(), 1);
        assert_eq!(
            visible_indices(0, &metrics).len(),
            1,
            "count is clamped to 1"
        );
        assert_eq!(visible_indices(20, &[]).len(), 0);
    }

    fn day(date: NaiveDate, score: f64) -> DailyProductivity {
        DailyProductivity {
            date,
            score,
            has_data: true,
            sleep_minutes: None,
            completed_habits: 0,
            due_habits: 0,
            tracked_minutes: 0,
            useful_minutes: 0,
            wasted_minutes: 0,
            mood: None,
            energy: None,
            has_journal: false,
            habit_component: None,
            time_component: None,
            sleep_component: None,
        }
    }

    #[test]
    fn optional_buckets_and_rolling_average_keep_gaps_as_none() {
        let mut values = vec![None; 10];
        values[2] = Some(100.0);
        let rolling = rolling_avg_opt(&values, 7, 3);
        assert!(rolling.iter().all(Option::is_none));
        values[3] = Some(40.0);
        values[4] = Some(70.0);
        let rolling = rolling_avg_opt(&values, 7, 3);
        assert_eq!(rolling[4], Some(70.0));
        assert!(rolling[1].is_none());

        let mut long = vec![None; 100];
        long[10] = Some(80.0);
        long[60] = Some(20.0);
        let bucketed = buckets_opt(&long, 10);
        assert_eq!(bucketed.iter().filter(|value| value.is_some()).count(), 2);
        assert_eq!(bucketed[1], Some(80.0));
        assert!(bucketed.iter().any(Option::is_none));
    }

    #[test]
    fn weekday_average_marks_weekdays_without_data_as_gaps() {
        let monday = NaiveDate::from_ymd_opt(2026, 2, 2).unwrap();
        let days = vec![day(monday, 100.0)];
        let values = vec![Some(100.0)];
        let weekdays = by_weekday_opt(&days, &values);
        assert_eq!(weekdays[0], Some(100.0));
        assert!(weekdays[1..].iter().all(Option::is_none));
    }
}
