//! Insights screen: analysis runs on a worker thread and is delivered back to
//! the UI thread, ignoring stale results after a period switch.

use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use chrono::{Datelike as _, Days};
use habits_analytics::achievements::AchievementCode;
use habits_analytics::stats::format_minutes;
use habits_application::{DailyProductivity, InsightsOverview, ReportFormat};
use habits_domain::range::DateRange;
use habits_domain::settings::{AppSettings, FeatureSettings};
use habits_domain::settings::{DEFAULT_CHART_COUNT, MAX_CHARTS};
use habits_domain::sleep::SleepKind;
use slint::{ComponentHandle as _, ModelRc, VecModel};

use super::charts::{METRICS, default_chart_metrics, populate_charts};
use super::{AppController, SeenAchievements, toast};
use crate::format;
use crate::{
    AchievementRow, Actions, AppState, AppWindow, ChartBar, HabitStatRow, HeatCell, InsightMetric,
    RecommendationRow, Theme,
};

const PERIODS: [i64; 4] = [7, 30, 90, 365];

impl AppController {
    pub(super) fn bind_insights(self: &Rc<Self>, actions: &Actions) {
        {
            let this = Rc::clone(self);
            actions.on_set_insights_period(move |period| this.set_insights_period(period));
        }
        {
            let this = Rc::clone(self);
            actions.on_export_report(move |kind| this.export_report(kind));
        }
        {
            let this = Rc::clone(self);
            actions.on_set_insight_category(move |category| {
                this.set_insight_category(category.as_str());
            });
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_charts_config(move || this.toggle_charts_config());
        }
        {
            let this = Rc::clone(self);
            actions.on_step_charts_count(move |delta| this.step_charts_count(delta));
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_chart_metric(move |index| this.toggle_chart_metric(index));
        }
        {
            let this = Rc::clone(self);
            actions.on_reset_charts(move || this.reset_charts());
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_analytics_config(move || this.toggle_analytics_config());
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_analytics_block(move |index| this.toggle_analytics_block(index));
        }
        {
            let this = Rc::clone(self);
            actions.on_move_analytics_block(move |from, to| this.move_analytics_block(from, to));
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_analytics_block_compact(move |index| {
                this.toggle_analytics_block_compact(index);
            });
        }
        {
            let this = Rc::clone(self);
            actions.on_reset_analytics_blocks(move || this.reset_analytics_blocks());
        }
        {
            let this = Rc::clone(self);
            actions.on_refresh_insights(move || this.refresh_insights_force());
        }
    }

    fn toggle_analytics_config(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let state = ui.global::<AppState>();
        state.set_analytics_config_open(!state.get_analytics_config_open());
    }

    /// Toggles one analytics block (catalog index). Blocks whose module is
    /// disabled, or whose sleep parameter is hidden, stay locked.
    fn toggle_analytics_block(&self, index: i32) {
        let Ok(index) = usize::try_from(index) else {
            return;
        };
        let Some(id) = habits_domain::settings::ANALYTICS_BLOCKS
            .get(index)
            .copied()
        else {
            return;
        };
        {
            let settings = self.state.borrow().settings.clone();
            if !analytics_block_configured(id, &settings) {
                return;
            }
        }
        self.mutate_analytics_blocks(|blocks| {
            if let Some(block) = blocks.iter_mut().find(|block| block.id == id) {
                block.visible = !block.visible;
            }
        });
    }

    fn move_analytics_block(&self, from: i32, to: i32) {
        let (Ok(from), Ok(to)) = (usize::try_from(from), usize::try_from(to)) else {
            return;
        };
        self.mutate_analytics_blocks(|blocks| {
            if from < blocks.len() && to < blocks.len() && from != to {
                let block = blocks.remove(from);
                blocks.insert(to, block);
            }
        });
    }

    fn toggle_analytics_block_compact(&self, index: i32) {
        let Ok(index) = usize::try_from(index) else {
            return;
        };
        let Some(id) = habits_domain::settings::ANALYTICS_BLOCKS
            .get(index)
            .copied()
        else {
            return;
        };
        self.mutate_analytics_blocks(|blocks| {
            if let Some(block) = blocks.iter_mut().find(|block| block.id == id) {
                block.compact = !block.compact;
            }
        });
    }

    fn reset_analytics_blocks(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let defaults = AppSettings::default().analytics_blocks;
        let result = self.update_settings(|settings| {
            settings.analytics_blocks = defaults;
            settings.insights_period = AppSettings::default().insights_period;
        });
        match result {
            Ok(settings) => {
                self.state.borrow_mut().insights_period = settings.insights_period;
                super::apply_analytics_layout(&ui, &settings);
                self.refresh_insights_force();
                toast(&ui, "Блоки анализа настроены по умолчанию", false);
            }
            Err(error) => super::fail(&ui, error.user_message()),
        }
    }

    pub(super) fn refresh_insights(&self) {
        self.refresh_insights_inner(false);
    }

    /// Explicit user refresh ("Обновить") ignoring the cache.
    fn refresh_insights_force(&self) {
        self.refresh_insights_inner(true);
    }

    fn refresh_insights_inner(&self, force: bool) {
        let Some(ui) = self.ui() else {
            return;
        };
        let period = self.state.borrow().insights_period;
        let settings = self.state.borrow().settings.clone();
        let today = self.today();
        let start = today - Days::new((period - 1) as u64);
        let Ok(range) = DateRange::new(start, today) else {
            return;
        };
        let state = ui.global::<AppState>();
        state.set_insights_period(i32::try_from(period).unwrap_or(30));

        // With automatic statistics refresh turned off, reuse the last
        // computed overview until the user taps "Обновить" or changes period.
        if !force && !settings.auto_refresh_stats {
            let cached = self
                .last_overview
                .lock()
                .ok()
                .and_then(|guard| guard.clone())
                .filter(|overview| {
                    overview.range.start() == range.start() && overview.range.end() == range.end()
                });
            if let Some(overview) = cached {
                state.set_analytics_loading(false);
                state.set_insights_stale(true);
                populate_insights(&ui, &overview, period, &settings);
                self.refresh_insight_extras(&ui, period);
                return;
            }
        }
        state.set_insights_stale(false);
        let week_start = self.week_start();
        let generation = self.analytics_generation.fetch_add(1, Ordering::SeqCst) + 1;
        state.set_analytics_loading(true);
        // Optional statistics that do not need the overview worker.
        self.refresh_insight_extras(&ui, period);

        let job = AnalyticsJob {
            generation,
            range,
            week_start,
            period,
            settings,
            ui: ui.as_weak(),
            counter: Arc::clone(&self.analytics_generation),
            seen: Arc::clone(&self.achievements_seen),
            last_overview: Arc::clone(&self.last_overview),
        };
        let mut worker = self.analytics_worker.borrow_mut();
        if worker.is_none() {
            match AnalyticsWorker::new(self.services.insights.clone()) {
                Ok(created) => *worker = Some(created),
                Err(error) => {
                    tracing::warn!(%error, "cannot start analytics worker thread");
                    ui.global::<AppState>().set_analytics_loading(false);
                    toast(&ui, "Не удалось запустить расчёт аналитики", true);
                    return;
                }
            }
        }
        if let Some(worker) = worker.as_ref() {
            worker.submit(job);
        }
    }

    /// Re-renders every analytics block from the cached overview after a
    /// layout or settings change (no recomputation).
    pub(super) fn repopulate_analytics_from_cache(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let settings = self.state.borrow().settings.clone();
        let period = self.state.borrow().insights_period;
        let cached = self
            .last_overview
            .lock()
            .ok()
            .and_then(|guard| guard.clone());
        if let Some(overview) = cached {
            populate_insights(&ui, &overview, period, &settings);
            self.refresh_insight_extras(&ui, period);
        }
    }

    /// All-time progress and nap statistics for the optional sleep blocks.
    fn refresh_insight_extras(&self, ui: &AppWindow, period: i64) {
        let state = ui.global::<AppState>();
        let settings = self.state.borrow().settings.clone();
        if settings.features.insights
            && let Ok(overall) = self.services.insights.overall_productivity()
        {
            let value = overall
                .average
                .map_or_else(|| "—".to_owned(), |average| format!("{average:.0}/100"));
            state.set_insight_overall_progress(value.into());
            state.set_insight_overall_hint(
                format!(
                    "Средняя продуктивность за всё время · дней с данными: {}",
                    overall.days_with_data
                )
                .into(),
            );
        }
        if settings.features.sleep && settings.features.naps {
            let today = self.today();
            let start = today - Days::new((period - 1) as u64);
            let naps: Vec<_> = DateRange::new(start, today)
                .ok()
                .and_then(|range| self.services.sleep.history(range).ok())
                .unwrap_or_default()
                .into_iter()
                .filter(|record| record.kind == SleepKind::Nap)
                .collect();
            if naps.is_empty() {
                state.set_insight_nap_stats("Нет записей дневного сна за период.".into());
                state.set_insight_nap_hint("".into());
            } else {
                let total: u32 = naps
                    .iter()
                    .map(habits_domain::sleep::SleepRecord::actual_sleep_minutes)
                    .fold(0_u32, u32::saturating_add);
                let count = u32::try_from(naps.len()).unwrap_or(1).max(1);
                state.set_insight_nap_stats(
                    format!("{count} раз · в среднем {}", format_minutes(total / count)).into(),
                );
                state.set_insight_nap_hint(
                    format!(
                        "Дневной сон за {period} дн. · всего {}",
                        format_minutes(total)
                    )
                    .into(),
                );
            }
        } else {
            state.set_insight_nap_stats("".into());
            state.set_insight_nap_hint("".into());
        }
    }

    fn set_insights_period(&self, period: i32) {
        let period = i64::from(period);
        if !PERIODS.contains(&period) {
            return;
        }
        self.state.borrow_mut().insights_period = period;
        if let Some(ui) = self.ui() {
            ui.global::<AppState>()
                .set_insights_period(i32::try_from(period).unwrap_or(30));
        }
        // Remember the chosen period for the next launch.
        if let Err(error) = self.update_settings(|settings| settings.insights_period = period) {
            tracing::warn!(%error, "cannot persist insights period");
        }
        // Changing the period is an explicit request: bypass the cache.
        self.refresh_insights_inner(true);
    }

    fn set_insight_category(&self, category: &str) {
        category.clone_into(&mut self.state.borrow_mut().insight_category_filter);
        self.refresh_insights();
    }

    /// Expands or collapses the chart picker in the Insights card.
    fn toggle_charts_config(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let state = ui.global::<AppState>();
        state.set_charts_config_open(!state.get_charts_config_open());
    }

    /// Changes how many charts are shown at most (1..=50) and persists it.
    fn step_charts_count(&self, delta: i32) {
        let max = i32::try_from(MAX_CHARTS).unwrap_or(50);
        if let Err(error) = self.update_settings(|settings| {
            let current = i32::try_from(settings.chart_count).unwrap_or(20);
            let next = current.saturating_add(delta).clamp(1, max);
            settings.chart_count = u32::try_from(next).unwrap_or(20);
        }) {
            tracing::warn!(%error, "cannot persist chart count");
            return;
        }
        self.repopulate_charts();
    }

    /// Selects or deselects one chart parameter by its catalog index.
    fn toggle_chart_metric(&self, index: i32) {
        let Ok(index) = usize::try_from(index) else {
            return;
        };
        let Some(metric) = METRICS.get(index) else {
            return;
        };
        let id = metric.id.to_owned();
        let max = MAX_CHARTS as usize;
        let result = self.update_settings(|settings| {
            if let Some(position) = settings.chart_metrics.iter().position(|value| *value == id) {
                settings.chart_metrics.remove(position);
            } else if settings.chart_metrics.len() < max {
                settings.chart_metrics.push(id.clone());
                // Show the freshly added chart even if the limit was reached.
                let selected = u32::try_from(settings.chart_metrics.len()).unwrap_or(MAX_CHARTS);
                if settings.chart_count < selected {
                    settings.chart_count = selected.min(MAX_CHARTS);
                }
            }
        });
        if let Err(error) = result {
            tracing::warn!(%error, "cannot persist chart metrics");
            return;
        }
        self.repopulate_charts();
    }

    /// Restores the classic set of twenty charts.
    fn reset_charts(&self) {
        let result = self.update_settings(|settings| {
            settings.chart_count = DEFAULT_CHART_COUNT;
            settings.chart_metrics = default_chart_metrics();
        });
        if let Err(error) = result {
            tracing::warn!(%error, "cannot reset chart metrics");
            return;
        }
        self.repopulate_charts();
    }

    /// Re-renders the charts from the cached overview after a settings change.
    fn repopulate_charts(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let Some(overview) = self
            .last_overview
            .lock()
            .ok()
            .and_then(|guard| guard.clone())
        else {
            // The first overview is still being computed: recompute now so the
            // fresh chart settings are applied when it arrives.
            self.refresh_insights();
            return;
        };
        let settings = self.state.borrow().settings.clone();
        populate_charts(
            &ui,
            &overview,
            settings.sleep_goal_minutes,
            settings.chart_count,
            &settings.chart_metrics,
            &settings.features,
        );
    }

    fn export_report(&self, kind: i32) {
        let Some(ui) = self.ui() else {
            return;
        };
        let format = match kind {
            1 => ReportFormat::Json,
            2 => ReportFormat::Csv,
            3 => ReportFormat::Html,
            _ => ReportFormat::Markdown,
        };
        let period = self.state.borrow().insights_period;
        let today = self.today();
        let start = today - Days::new((period - 1) as u64);
        let Ok(range) = DateRange::new(start, today) else {
            return;
        };
        let week_start = self.week_start();
        let reports = self.services.reports.clone();
        let directory = self.services.exports_dir.join("reports");
        let weak = ui.as_weak();

        std::thread::spawn(move || {
            let result = reports.export(range, week_start, format, &directory);
            let _ = slint::invoke_from_event_loop(move || {
                let Some(ui) = weak.upgrade() else {
                    return;
                };
                let state = ui.global::<AppState>();
                match result {
                    Ok(path) => {
                        toast(&ui, format!("Отчёт сохранён: {}", path.display()), false);
                    }
                    Err(error) => {
                        state.set_toast_text(error.user_message().into());
                        state.set_toast_error(true);
                        state.set_toast_action("".into());
                    }
                }
            });
        });
    }
}

/// One analytics computation request. Owns everything the worker needs, so
/// the worker thread never borrows controller state.
pub(super) struct AnalyticsJob {
    generation: u64,
    range: DateRange,
    week_start: habits_domain::days::DayOfWeek,
    period: i64,
    /// Snapshot of the settings that control which blocks and metrics show.
    settings: AppSettings,
    ui: slint::Weak<AppWindow>,
    counter: Arc<std::sync::atomic::AtomicU64>,
    seen: SeenAchievements,
    last_overview: Arc<std::sync::Mutex<Option<InsightsOverview>>>,
}

struct WorkerState {
    pending: Option<AnalyticsJob>,
    closed: bool,
}

/// One long-lived worker thread for the Insights screen. Requests submitted
/// while a computation is running collapse into a single pending slot (the
/// newest range wins), so switching 7 → 30 → 90 days spawns no extra threads
/// and stale results are dropped by the generation counter.
pub(super) struct AnalyticsWorker {
    state: Arc<(std::sync::Mutex<WorkerState>, std::sync::Condvar)>,
}

impl AnalyticsWorker {
    pub(super) fn new(insights: habits_application::InsightsService) -> std::io::Result<Self> {
        let state = Arc::new((
            std::sync::Mutex::new(WorkerState {
                pending: None,
                closed: false,
            }),
            std::sync::Condvar::new(),
        ));
        let thread_state = Arc::clone(&state);
        std::thread::Builder::new()
            .name("insights-worker".to_owned())
            .spawn(move || {
                let (lock, wake) = &*thread_state;
                loop {
                    let job = {
                        let mut guard = lock
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        loop {
                            if let Some(job) = guard.pending.take() {
                                break Some(job);
                            }
                            if guard.closed {
                                break None;
                            }
                            guard = wake
                                .wait(guard)
                                .unwrap_or_else(std::sync::PoisonError::into_inner);
                        }
                    };
                    let Some(job) = job else {
                        break;
                    };
                    let result = insights.overview(job.range, job.week_start);
                    deliver_analytics(job, result);
                }
            })?;
        Ok(Self { state })
    }

    pub(super) fn submit(&self, job: AnalyticsJob) {
        let (lock, wake) = &*self.state;
        let mut guard = lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if guard.closed {
            return;
        }
        guard.pending = Some(job);
        wake.notify_one();
    }
}

impl Drop for AnalyticsWorker {
    fn drop(&mut self) {
        let (lock, wake) = &*self.state;
        let mut guard = lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.closed = true;
        wake.notify_all();
    }
}

/// Hands a finished computation back to the UI thread, ignoring results that
/// were superseded by a newer request.
fn deliver_analytics(job: AnalyticsJob, result: habits_application::AppResult<InsightsOverview>) {
    let AnalyticsJob {
        generation,
        period,
        settings,
        ui,
        counter,
        seen,
        last_overview,
        ..
    } = job;
    let counter_for_event = Arc::clone(&counter);
    let delivered = slint::invoke_from_event_loop(move || {
        if counter_for_event.load(Ordering::SeqCst) != generation {
            return;
        }
        let Some(ui) = ui.upgrade() else {
            return;
        };
        ui.global::<AppState>().set_analytics_loading(false);
        match result {
            Ok(overview) => {
                if let Ok(mut guard) = last_overview.lock() {
                    *guard = Some(overview.clone());
                }
                populate_insights(&ui, &overview, period, &settings);
                if settings.features.achievements {
                    notify_new_achievements(&ui, &overview, &seen);
                }
            }
            Err(error) => {
                let state = ui.global::<AppState>();
                state.set_toast_text(error.user_message().into());
                state.set_toast_error(true);
                state.set_toast_action("".into());
                state.set_insights_summary("Не удалось посчитать статистику.".into());
            }
        }
    });
    if let Err(error) = delivered {
        tracing::warn!(%error, "cannot deliver analytics result to the UI thread");
    }
}

/// Toasts when an achievement unlocks after the first overview was seen.
fn notify_new_achievements(ui: &AppWindow, overview: &InsightsOverview, seen: &SeenAchievements) {
    let codes: Vec<(String, AchievementCode, bool)> = overview
        .achievements
        .iter()
        .map(|item| (format!("{:?}", item.code), item.code, item.unlocked))
        .collect();
    let Ok(mut guard) = seen.lock() else {
        return;
    };
    let current: std::collections::BTreeSet<String> = codes
        .iter()
        .filter(|(_, _, unlocked)| *unlocked)
        .map(|(code, _, _)| code.clone())
        .collect();
    if let Some(previous) = guard.as_ref() {
        let titles: Vec<&str> = codes
            .iter()
            .filter(|(code, _, unlocked)| *unlocked && !previous.contains(code))
            .map(|(_, code, _)| habits_application::copy::achievement_title(*code))
            .collect();
        if !titles.is_empty() {
            toast(
                ui,
                format!("Новое достижение: {}", titles.join(", ")),
                false,
            );
        }
    }
    *guard = Some(current);
}

/// Configuration check for an analytics block: the module must be enabled and
/// the referenced sleep parameter must be visible.
fn analytics_block_configured(id: &str, settings: &AppSettings) -> bool {
    if !habits_domain::settings::analytics_block_available(id, &settings.features) {
        return false;
    }
    match id {
        "wake_regularity" => settings.sleep.show_wake,
        "bedtime_regularity" => settings.sleep.show_bedtime,
        _ => true,
    }
}

fn window_stats(
    daily: &[DailyProductivity],
    days: usize,
    period: i64,
    features: &FeatureSettings,
) -> (String, String, String) {
    if period < i64::try_from(days).unwrap_or(i64::MAX) {
        return (
            "—".to_owned(),
            format!("Выберите период от {days} дней, чтобы увидеть эти итоги"),
            String::new(),
        );
    }
    let window = &daily[daily.len().saturating_sub(days)..];
    let mut due_total = 0_u32;
    let mut done_total = 0_u32;
    let mut planned_days = 0_u32;
    let mut score_sum = 0.0_f64;
    let mut score_days = 0_u32;
    let mut useful_total = 0_u32;
    for day in window {
        if day.due_habits > 0 {
            due_total += day.due_habits;
            done_total += day.completed_habits.min(day.due_habits);
            planned_days += 1;
        }
        if day.has_data {
            score_sum += day.score;
            score_days += 1;
        }
        useful_total += day.useful_minutes;
    }
    let value = if score_days > 0 {
        format!("{:.0}/100", score_sum / f64::from(score_days))
    } else {
        "—".to_owned()
    };
    let mut parts = vec![format!("средний фокус за {days} дн.")];
    if due_total > 0 {
        let pct = f64::from(done_total) / f64::from(due_total) * 100.0;
        parts.push(format!("привычки {pct:.0}%"));
    }
    if features.time_tracking && useful_total > 0 {
        parts.push(format!("полезно {}", format_minutes(useful_total)));
    }
    let detail = if due_total > 0 {
        format!("Выполнено {done_total} из {due_total} · дней с планом {planned_days}")
    } else if score_days > 0 {
        format!("Дней с данными: {score_days}")
    } else {
        "Пока нет данных за этот отрезок.".to_owned()
    };
    (value, parts.join(" · "), detail)
}

#[allow(clippy::too_many_lines)]
fn populate_insights(
    ui: &AppWindow,
    overview: &InsightsOverview,
    period: i64,
    settings: &AppSettings,
) {
    let state = ui.global::<AppState>();
    let accent = ui.global::<Theme>().get_accent();
    let indigo = ui.global::<Theme>().get_indigo();
    let features = &settings.features;
    let sleep_settings = &settings.sleep;
    let average = overview.productivity_average;
    let sleep_value = overview.sleep.average_duration_minutes.map_or_else(
        || "—".to_owned(),
        |minutes| format_minutes(minutes.round().max(0.0) as u32),
    );
    let sleep_hint = if sleep_settings.show_quality {
        overview.sleep.average_quality.map_or_else(
            || "качество: —".to_owned(),
            |quality| format!("качество {quality:.1}/5"),
        )
    } else {
        format!("ночей: {}", overview.sleep.nights)
    };
    let correlation = if overview.sleep_productivity_pairs
        < u32::try_from(habits_analytics::correlation::MIN_CORRELATION_PAIRS).unwrap_or(14)
    {
        format!("мало данных (дней: {})", overview.sleep_productivity_pairs)
    } else {
        overview.sleep_productivity_correlation.map_or_else(
            || "мало данных".to_owned(),
            |r| {
                format!(
                    "r = {r:.2} · дней: {} · {}",
                    overview.sleep_productivity_pairs, overview.sleep_correlation_confidence
                )
            },
        )
    };

    // ---- key metrics: only for enabled modules ---------------------------
    let habit_pct = if overview.expected_entries > 0.0 {
        (f64::from(overview.completed_entries) / overview.expected_entries * 100.0)
            .clamp(0.0, 100.0)
    } else {
        0.0
    };
    let mut metrics: Vec<InsightMetric> = vec![
        InsightMetric {
            label: "Продуктивность".into(),
            value: average
                .map_or_else(|| "—".to_owned(), |value| format!("{value:.0}/100"))
                .into(),
            hint: format::trend_ru(overview.productivity_trend.as_ref()).into(),
        },
        InsightMetric {
            label: "Привычки".into(),
            value: format!("{habit_pct:.0}%").into(),
            hint: format!(
                "{} из {} отметок",
                overview.completed_entries,
                format::expected_value(overview.expected_entries)
            )
            .into(),
        },
    ];
    if features.time_tracking {
        metrics.push(InsightMetric {
            label: "Полезное время".into(),
            value: format_minutes(overview.time.useful_minutes).into(),
            hint: format!("{:.0}% учтённого", overview.time.useful_ratio() * 100.0).into(),
        });
        metrics.push(InsightMetric {
            label: "Бесполезное".into(),
            value: format_minutes(overview.time.wasted_minutes).into(),
            hint: format!("{:.0}% учтённого", overview.time.wasted_ratio() * 100.0).into(),
        });
    }
    if features.sleep {
        metrics.push(InsightMetric {
            label: "Сон".into(),
            value: sleep_value.clone().into(),
            hint: sleep_hint.clone().into(),
        });
        metrics.push(InsightMetric {
            label: "Сон и фокус".into(),
            value: correlation.clone().into(),
            hint: "корреляция Пирсона".into(),
        });
    }
    if features.journal {
        metrics.push(InsightMetric {
            label: "Дневник".into(),
            value: format!("{} дн.", overview.journal_days).into(),
            hint: format!("из {period}").into(),
        });
    }
    state.set_insight_metrics(ModelRc::new(VecModel::from(metrics)));
    state.set_insight_metrics_more(ModelRc::new(VecModel::from(Vec::<InsightMetric>::new())));
    let mut summary = format!(
        "{} – {} · привычек: {}",
        format::short_date_ru(overview.range.start()),
        format::short_date_ru(overview.range.end()),
        overview.active_habits
    );
    for finding in &overview.key_findings {
        summary.push('\n');
        summary.push_str("• ");
        summary.push_str(finding);
    }
    state.set_insights_summary(summary.into());

    // ---- best time & misses ------------------------------------------------
    let best_time_text = match &overview.best_time_of_day {
        Some(item) => {
            let label = match item.slot.as_str() {
                "morning" => "утро (6–12)",
                "day" => "день (12–17)",
                "evening" => "вечер (17–23)",
                _ => "ночь (23–6)",
            };
            format!(
                "Лучшее время суток: {label} — {} из {} выполненных отметок.",
                item.completions, item.total
            )
        }
        None => "Лучшее время суток: пока мало выполненных отметок за период.".to_owned(),
    };
    state.set_insight_best_time(best_time_text.into());
    let missed_text = if overview.missed_habits.is_empty() {
        "Регулярных пропусков не найдено — ритм ровный.".to_owned()
    } else {
        let parts: Vec<String> = overview
            .missed_habits
            .iter()
            .map(|item| {
                format!(
                    "{} (пропущено ~{}, выполнено {} из {})",
                    item.name,
                    item.missed,
                    item.completed,
                    format::expected_value(item.expected)
                )
            })
            .collect();
        format!("Чаще всего пропускаются: {}", parts.join(" · "))
    };
    state.set_insight_missed(missed_text.into());

    // ---- statistic blocks --------------------------------------------------
    let (day_value, day_hint, day_detail) =
        window_stats(&overview.productivity_by_day, 1, period, features);
    let (week_value, week_hint, week_detail) =
        window_stats(&overview.productivity_by_day, 7, period, features);
    let (month_value, month_hint, month_detail) =
        window_stats(&overview.productivity_by_day, 30, period, features);
    let (year_value, year_hint, year_detail) =
        window_stats(&overview.productivity_by_day, 365, period, features);
    state.set_insight_daily_text(
        if day_detail.is_empty() {
            format!("{day_value} · {day_hint}")
        } else {
            format!("{day_value} · {day_detail}")
        }
        .into(),
    );
    state.set_insight_weekly_text(format!("{week_value} · {week_detail}").into());
    state.set_insight_monthly_text(format!("{month_value} · {month_detail}").into());
    state.set_insight_yearly_text(format!("{year_value} · {year_detail}").into());
    let _ = (day_hint, week_hint, month_hint, year_hint);
    state.set_insight_habit_completion(if overview.expected_entries > 0.0 {
        format!("{habit_pct:.0}%").into()
    } else {
        "—".into()
    });
    state.set_insight_habit_completion_hint(
        format!(
            "Выполнено {} из {} плановых отметок",
            overview.completed_entries,
            format::expected_value(overview.expected_entries)
        )
        .into(),
    );

    // Progress dynamics: current period against the previous one.
    let dynamics = match (average, overview.previous_productivity_average) {
        (Some(current), Some(previous)) if previous > 0.0 => {
            let delta = (current - previous) / previous * 100.0;
            let sign = if delta >= 0.0 { "+" } else { "−" };
            (
                format!("{sign}{:.0}%", delta.abs()),
                format!("Продуктивность {current:.0} против {previous:.0} за прошлый период"),
            )
        }
        (Some(current), Some(previous)) => (
            format!("{current:.0} против {previous:.0}"),
            "Предыдущий период без продуктивности".to_owned(),
        ),
        _ => ("—".to_owned(), "Нужны данные за два периода".to_owned()),
    };
    state.set_insight_dynamics(dynamics.0.clone().into());
    state.set_insight_dynamics_hint(dynamics.1.clone().into());

    // Streaks across habits.
    let best_current = overview
        .habit_stats
        .iter()
        .max_by_key(|stat| stat.current_streak);
    let best_longest = overview
        .habit_stats
        .iter()
        .max_by_key(|stat| stat.longest_streak);
    match best_current {
        Some(stat)
            if stat.current_streak > 0 || best_longest.is_some_and(|b| b.longest_streak > 0) =>
        {
            let longest = best_longest.map_or(0, |item| item.longest_streak);
            state.set_insight_streaks(
                format::streak_ru(stat.current_streak, stat.streak_unit).into(),
            );
            state.set_insight_streaks_hint(
                format!(
                    "Лучшая текущая серия · рекорд: {}",
                    format::streak_ru(longest, stat.streak_unit)
                )
                .into(),
            );
        }
        _ => {
            state.set_insight_streaks("0".into());
            state.set_insight_streaks_hint("Серий пока нет — отметьте привычку сегодня.".into());
        }
    }

    // Day-based habit statistics.
    let planned: Vec<&DailyProductivity> = overview
        .productivity_by_day
        .iter()
        .filter(|day| day.due_habits > 0)
        .collect();
    let planned_days = u32::try_from(planned.len()).unwrap_or(0);
    let missed_days = planned
        .iter()
        .filter(|day| day.completed_habits == 0)
        .count();
    let success_days = planned
        .iter()
        .filter(|day| day.completed_habits >= day.due_habits)
        .count();
    let avg_completed = if planned.is_empty() {
        0.0
    } else {
        let total: u32 = planned.iter().map(|day| day.completed_habits).sum();
        f64::from(total) / f64::from(planned_days.max(1))
    };
    state.set_insight_missed_days(format!("{missed_days}").into());
    state.set_insight_missed_days_hint(
        format!("Дней без выполненных привычек из {planned_days} с планом").into(),
    );
    state.set_insight_successful_days(format!("{success_days}").into());
    state.set_insight_successful_days_hint(
        format!("Дней, когда выполнены все плановые привычки, из {planned_days}").into(),
    );
    state.set_insight_avg_completed(if planned.is_empty() {
        "—".into()
    } else {
        format!("{avg_completed:.1}").into()
    });
    state.set_insight_avg_completed_hint(if planned.is_empty() {
        "Пока нет дней с плановыми привычками".into()
    } else {
        format!("Привычек в среднем за день · по {planned_days} дням с планом").into()
    });

    let compare = match (
        overview.productivity_average,
        overview.previous_productivity_average,
    ) {
        (Some(current), Some(previous)) if previous > 0.0 => {
            let delta = (current - previous) / previous * 100.0;
            let sign = if delta >= 0.0 { "+" } else { "−" };
            format!(
                "Сравнение с прошлым периодом: продуктивность {current:.0} против {previous:.0} ({sign}{:.0}%) · привычки {} из {} против {} из {}.",
                delta.abs(),
                overview.completed_entries,
                format::expected_value(overview.expected_entries),
                overview.previous_completed_entries,
                format::expected_value(overview.previous_expected_entries)
            )
        }
        (Some(current), Some(previous)) => format!(
            "Сравнение с прошлым периодом: продуктивность {current:.0} против {previous:.0}."
        ),
        _ => String::new(),
    };
    state.set_insight_compare(compare.into());

    // ---- sleep blocks (respecting parameters hidden in sleep settings) ----
    if features.sleep {
        let mut sleep_parts: Vec<String> = vec![format!(
            "Средний ночной сон: {} (ночей: {})",
            sleep_value, overview.sleep.nights
        )];
        if sleep_settings.show_quality
            && let Some(quality) = overview.sleep.average_quality
        {
            sleep_parts.push(format!("качество {quality:.1}/5"));
        }
        if sleep_settings.show_consistency
            && let Some(score) = overview.sleep.consistency_score
        {
            sleep_parts.push(format!("стабильность {score:.0}/100"));
        }
        if let Some(actual) = overview.sleep.average_actual_duration_minutes
            && sleep_settings.show_latency
            && actual.is_finite()
        {
            sleep_parts.push(format!(
                "фактически во сне {}",
                format_minutes(actual.round().max(0.0) as u32)
            ));
        }
        if overview.sleep_productivity_pairs
            >= u32::try_from(habits_analytics::correlation::MIN_CORRELATION_PAIRS).unwrap_or(14)
            && let Some(r) = overview.sleep_productivity_correlation
        {
            sleep_parts.push(format!(
                "связано в ваших данных: сон и фокус r = {r:.2} (дней: {}, {})",
                overview.sleep_productivity_pairs, overview.sleep_correlation_confidence
            ));
        }
        state.set_insight_sleep_stats(sleep_parts.join(" · ").into());
        state.set_insight_sleep_average(sleep_value.clone().into());
        state.set_insight_sleep_average_hint(
            format!(
                "Средний ночной сон за {period} дн. · ночей: {}",
                overview.sleep.nights
            )
            .into(),
        );
        let regularity = |stddev: Option<f64>| -> (String, String) {
            match stddev {
                Some(value) => (
                    habits_analytics::sleep_stats::regularity_phrase(value),
                    format!("Отклонение от среднего · σ = {:.0} мин", value.max(0.0)),
                ),
                None => ("—".to_owned(), "Пока мало данных о ночном сне.".to_owned()),
            }
        };
        let (wake_value, wake_hint) = if sleep_settings.show_wake {
            regularity(overview.sleep.wake_stddev_minutes)
        } else {
            ("Скрыто в настройках сна".to_owned(), String::new())
        };
        let (bed_value, bed_hint) = if sleep_settings.show_bedtime {
            regularity(overview.sleep.bedtime_stddev_minutes)
        } else {
            ("Скрыто в настройках сна".to_owned(), String::new())
        };
        state.set_insight_wake_regularity(wake_value.into());
        state.set_insight_wake_regularity_hint(wake_hint.into());
        state.set_insight_bedtime_regularity(bed_value.into());
        state.set_insight_bedtime_regularity_hint(bed_hint.into());
    } else {
        state.set_insight_sleep_stats("".into());
        state.set_insight_sleep_average("".into());
        state.set_insight_sleep_average_hint("".into());
        state.set_insight_wake_regularity("".into());
        state.set_insight_wake_regularity_hint("".into());
        state.set_insight_bedtime_regularity("".into());
        state.set_insight_bedtime_regularity_hint("".into());
    }

    populate_rhythm(&state, overview, accent, indigo, settings);
    populate_year(&state, overview, accent, settings);
    populate_charts(
        ui,
        overview,
        settings.sleep_goal_minutes,
        settings.chart_count,
        &settings.chart_metrics,
        features,
    );
    if features.achievements {
        populate_achievements(&state, overview);
    } else {
        state.set_achievements_first(ModelRc::new(VecModel::from(Vec::<AchievementRow>::new())));
        state.set_achievements_second(ModelRc::new(VecModel::from(Vec::<AchievementRow>::new())));
        state.set_achievements_third(ModelRc::new(VecModel::from(Vec::<AchievementRow>::new())));
        state.set_achievements_summary("".into());
    }

    // ---- habit breakdown ---------------------------------------------------
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for stat in &overview.habit_stats {
        if !stat.category.is_empty() {
            *counts.entry(stat.category.clone()).or_default() += 1;
        }
    }
    let mut ranked: Vec<(String, usize)> = counts.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let mut categories = vec!["Все".to_owned()];
    categories.extend(ranked.into_iter().take(3).map(|(name, _)| name));
    let mut filter = state.get_insight_category_filter().to_string();
    if !categories.contains(&filter) {
        "Все".clone_into(&mut filter);
        state.set_insight_category_filter(filter.clone().into());
    }
    let category_model: Vec<slint::SharedString> = categories.into_iter().map(Into::into).collect();
    state.set_insight_categories(ModelRc::new(VecModel::from(category_model)));

    let habit_rows: Vec<HabitStatRow> = overview
        .habit_stats
        .iter()
        .filter(|stat| filter == "Все" || stat.category == filter)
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
    state.set_habit_stats(ModelRc::new(VecModel::from(habit_rows)));

    let recommendations: Vec<RecommendationRow> = overview
        .recommendations
        .iter()
        .map(|recommendation| RecommendationRow {
            title: habits_application::copy::recommendation_title(recommendation.code).into(),
            body: habits_application::copy::recommendation_message(recommendation).into(),
            severity: i32::from(recommendation.priority),
        })
        .collect();
    state.set_recommendations(ModelRc::new(VecModel::from(recommendations)));
}

/// Last-14-days focus and sleep bar charts plus one-line highlights.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_arguments
)]
fn populate_rhythm(
    state: &AppState,
    overview: &InsightsOverview,
    accent: slint::Color,
    indigo: slint::Color,
    settings: &AppSettings,
) {
    let features = &settings.features;
    let tail =
        &overview.productivity_by_day[overview.productivity_by_day.len().saturating_sub(14)..];
    let focus: Vec<ChartBar> = tail
        .iter()
        .map(|day| ChartBar {
            label: format!("{}", day.date.day()).into(),
            value: if day.has_data {
                day.score.round().clamp(0.0, 100.0) as i32
            } else {
                0
            },
            color: accent,
            missing: !day.has_data,
        })
        .collect();
    let sleep: Vec<ChartBar> = if features.sleep {
        tail.iter()
            .map(|day| ChartBar {
                label: slint::SharedString::new(),
                value: day.sleep_minutes.map_or(0, |minutes| {
                    ((f64::from(minutes) / 720.0) * 100.0)
                        .round()
                        .clamp(0.0, 100.0) as i32
                }),
                color: indigo,
                missing: day.sleep_minutes.is_none(),
            })
            .collect()
    } else {
        Vec::new()
    };
    state.set_insight_focus_bars(ModelRc::new(VecModel::from(focus)));
    state.set_insight_sleep_bars(ModelRc::new(VecModel::from(sleep)));

    let with_data: Vec<_> = overview
        .productivity_by_day
        .iter()
        .filter(|day| day.has_data)
        .collect();
    let caption = match with_data.as_slice() {
        [] => "Пока нет данных за период.".to_owned(),
        [only] => format!(
            "Пока один день с данными: {} — {:.0}.",
            format::short_date_ru(only.date),
            only.score
        ),
        days => {
            let best = days
                .iter()
                .max_by(|a, b| a.score.total_cmp(&b.score))
                .copied();
            let worst = days
                .iter()
                .min_by(|a, b| a.score.total_cmp(&b.score))
                .copied();
            match (best, worst) {
                (Some(best), Some(worst)) => format!(
                    "Лучший день: {} — {:.0} · слабее всего: {} — {:.0}",
                    format::short_date_ru(best.date),
                    best.score,
                    format::short_date_ru(worst.date),
                    worst.score
                ),
                _ => "Пока нет данных за период.".to_owned(),
            }
        }
    };
    state.set_insight_chart_caption(caption.into());

    let mut highlights = Vec::new();
    if let (Some(day), Some(average)) = (overview.best_weekday, overview.best_weekday_average) {
        highlights.push(format!(
            "Лучший день недели: {} · {:.0}/100",
            format::weekday_name_ru(day),
            average
        ));
    }
    if features.journal {
        if overview.mood_productivity_pairs
            < u32::try_from(habits_analytics::correlation::MIN_CORRELATION_PAIRS).unwrap_or(14)
        {
            highlights.push(format!(
                "Настроение и фокус: мало данных (дней с оценкой: {}) — связь показывается от {} дней.",
                overview.mood_productivity_pairs,
                habits_analytics::correlation::MIN_CORRELATION_PAIRS
            ));
        } else {
            highlights.push(match overview.mood_productivity_correlation {
                Some(r) => format!(
                    "Связано в ваших данных: настроение и фокус r = {r:.2} (дней: {})",
                    overview.mood_productivity_pairs
                ),
                None => "Настроение и фокус: связь не выражена.".to_owned(),
            });
        }
    }
    state.set_insight_highlights(highlights.join("  ·  ").into());
}

/// Year heatmap, weekday rhythm and score components (only for enabled modules).
fn populate_year(
    state: &AppState,
    overview: &InsightsOverview,
    accent: slint::Color,
    settings: &AppSettings,
) {
    let features = &settings.features;
    let today = overview.today;
    let levels: BTreeMap<chrono::NaiveDate, i32> = overview
        .year_activity
        .iter()
        .map(|day| (day.date, day.level))
        .collect();
    let start = today - Days::new(370);
    let cells: Vec<HeatCell> = (0..371)
        .map(|offset| {
            let date = start + Days::new(offset);
            HeatCell {
                level: levels.get(&date).copied().unwrap_or(0),
            }
        })
        .collect();
    state.set_insight_heatmap(ModelRc::new(VecModel::from(cells)));

    let mut buckets: [Vec<f64>; 7] = std::array::from_fn(|_| Vec::new());
    for day in overview
        .productivity_by_day
        .iter()
        .filter(|day| day.has_data)
    {
        buckets[day.date.weekday().num_days_from_monday() as usize].push(day.score);
    }
    let labels = ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"];
    let weekday_bars: Vec<ChartBar> = (0..7)
        .map(|index| {
            let value = if buckets[index].is_empty() {
                0
            } else {
                let sum: f64 = buckets[index].iter().sum();
                (sum / buckets[index].len() as f64)
                    .round()
                    .clamp(0.0, 100.0) as i32
            };
            ChartBar {
                label: labels[index].into(),
                value,
                color: accent,
                missing: buckets[index].is_empty(),
            }
        })
        .collect();
    state.set_insight_weekday_bars(ModelRc::new(VecModel::from(weekday_bars)));

    let component =
        |value: Option<f64>| -> i32 { value.map_or(0, |v| v.round().clamp(0.0, 100.0) as i32) };
    let habit_avg = component(overview.habit_component_average);
    let time_avg = if features.time_tracking {
        component(overview.time_component_average)
    } else {
        0
    };
    let sleep_avg = if features.sleep {
        component(overview.sleep_component_average)
    } else {
        0
    };
    state.set_insight_habit_avg(habit_avg);
    state.set_insight_time_avg(time_avg);
    state.set_insight_sleep_avg(sleep_avg);
    let mut caption_parts = vec![format!("привычки {habit_avg}%")];
    if features.time_tracking {
        caption_parts.push(format!("время {time_avg}%"));
    }
    if features.sleep {
        caption_parts.push(format!("сон {sleep_avg}%"));
    }
    state.set_insight_components_caption(
        if overview.habit_component_average.is_none()
            && (!features.time_tracking || overview.time_component_average.is_none())
            && (!features.sleep || overview.sleep_component_average.is_none())
        {
            String::new()
        } else {
            format!("Средние за период: {}.", caption_parts.join(" · "))
        }
        .into(),
    );
}

fn populate_achievements(state: &AppState, overview: &InsightsOverview) {
    let rows: Vec<AchievementRow> = overview
        .achievements
        .iter()
        .map(|achievement| {
            let hint = if achievement.unlocked {
                "получено".to_owned()
            } else if achievement.code == AchievementCode::Useful10Hours {
                format!("{} из 600 мин", achievement.current.min(achievement.target))
            } else {
                format!(
                    "{} из {}",
                    achievement.current.min(achievement.target),
                    achievement.target
                )
            };
            AchievementRow {
                title: habits_application::copy::achievement_title(achievement.code).into(),
                hint: hint.into(),
                unlocked: achievement.unlocked,
            }
        })
        .collect();
    let unlocked = overview
        .achievements
        .iter()
        .filter(|achievement| achievement.unlocked)
        .count();
    state.set_achievements_summary(
        format!("Открыто {unlocked} из {}", overview.achievements.len()).into(),
    );
    let third = rows
        .get(8..)
        .map_or_else(Vec::new, <[AchievementRow]>::to_vec);
    let second = rows
        .get(4..8)
        .map_or_else(Vec::new, <[AchievementRow]>::to_vec);
    let first = rows
        .get(..4)
        .map_or_else(Vec::new, <[AchievementRow]>::to_vec);
    state.set_achievements_first(ModelRc::new(VecModel::from(first)));
    state.set_achievements_second(ModelRc::new(VecModel::from(second)));
    state.set_achievements_third(ModelRc::new(VecModel::from(third)));
}
