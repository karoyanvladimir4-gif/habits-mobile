//! Read-only insight projections: averages, correlations and recommendations.

use std::collections::BTreeSet;
use std::sync::Arc;

use chrono::{Datelike as _, FixedOffset, NaiveDate, Timelike as _};
use habits_analytics::achievements::{
    Achievement, AchievementInputs, achievements, longest_day_streak,
};
use habits_analytics::correlation::{
    MIN_CORRELATION_PAIRS, correlation_confidence, pearson_pairs_reliable,
};
use habits_analytics::habit_stats::{HabitStats, habit_stats_with as compute_habit_stats};
use habits_analytics::productivity::{ProductivityScore, ProductivityWeights};
use habits_analytics::recommendations::{Recommendation, RecommendationContext, recommendations};
use habits_analytics::sleep_stats::{SleepStats, sleep_stats};
use habits_analytics::stats::mean;
use habits_analytics::summary::DaySummary;
use habits_analytics::time_distribution::{TimeDistribution, time_distribution};
use habits_analytics::trend::{Trend, compare_periods};
use habits_domain::days::DayOfWeek;
use habits_domain::habit_entry::HabitEntry;
use habits_domain::ports::Clock;
use habits_domain::range::DateRange;
use habits_domain::streak::StreakUnit;
use serde::{Deserialize, Serialize};

use crate::aggregate::RangeAggregate;
use crate::error::AppResult;
use crate::repositories::ReadRepositories;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DailyProductivity {
    pub date: NaiveDate,
    pub score: f64,
    pub has_data: bool,
    pub sleep_minutes: Option<u32>,
    pub completed_habits: u32,
    pub due_habits: u32,
    pub tracked_minutes: u32,
    pub useful_minutes: u32,
    pub wasted_minutes: u32,
    /// Diary mood for the day, when a page was written with a rating.
    pub mood: Option<u8>,
    /// Diary energy rating (1..5) for the day, when set.
    #[serde(default)]
    pub energy: Option<u8>,
    pub has_journal: bool,
    /// Productivity components (0..100 each), when present.
    #[serde(default)]
    pub habit_component: Option<f64>,
    #[serde(default)]
    pub time_component: Option<f64>,
    #[serde(default)]
    pub sleep_component: Option<f64>,
}

/// One day of the year heatmap: 0 no habits due, 1 missed, 2 partial, 3 all done.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityDay {
    pub date: NaiveDate,
    pub level: i32,
}

/// Most productive time of day based on when completed habits were logged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeOfDayInsight {
    /// `morning`, `day`, `evening` or `night`.
    pub slot: String,
    pub completions: u32,
    pub total: u32,
}

/// A habit that is regularly missed in the selected period.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MissedHabit {
    pub habit_id: habits_domain::ids::HabitId,
    pub name: String,
    pub missed: u32,
    pub completed: u32,
    pub expected: f64,
    pub completion_rate: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InsightsOverview {
    pub range: DateRange,
    pub today: NaiveDate,
    pub active_habits: u32,
    pub habit_stats: Vec<HabitStats>,
    pub sleep: SleepStats,
    pub time: TimeDistribution,
    pub productivity_average: Option<f64>,
    pub productivity_by_day: Vec<DailyProductivity>,
    pub productivity_trend: Option<Trend>,
    pub sleep_productivity_correlation: Option<f64>,
    /// Correlation between diary mood (1..5) and the same day's productivity.
    pub mood_productivity_correlation: Option<f64>,
    /// Weekday with the highest average productivity and that average.
    pub best_weekday: Option<DayOfWeek>,
    pub best_weekday_average: Option<f64>,
    pub journal_days: u32,
    pub recommendations: Vec<Recommendation>,
    pub achievements: Vec<Achievement>,
    pub completed_entries: u32,
    pub expected_entries: f64,
    /// Same metrics for the equal-length period right before `range`.
    #[serde(default)]
    pub previous_productivity_average: Option<f64>,
    #[serde(default)]
    pub previous_completed_entries: u32,
    #[serde(default)]
    pub previous_expected_entries: f64,
    /// Average habit/time/sleep components of the score (0..100).
    #[serde(default)]
    pub habit_component_average: Option<f64>,
    #[serde(default)]
    pub time_component_average: Option<f64>,
    #[serde(default)]
    pub sleep_component_average: Option<f64>,
    /// Habit completion level for each of the last 365 days (year heatmap).
    #[serde(default)]
    pub year_activity: Vec<ActivityDay>,
    /// Time of day when habits are completed most often.
    #[serde(default)]
    pub best_time_of_day: Option<TimeOfDayInsight>,
    /// Habits missed most regularly in the period (completion rate below 70%).
    #[serde(default)]
    pub missed_habits: Vec<MissedHabit>,
    /// Number of paired days behind the sleep/productivity correlation.
    #[serde(default)]
    pub sleep_productivity_pairs: u32,
    /// Number of paired days behind the mood/productivity correlation.
    #[serde(default)]
    pub mood_productivity_pairs: u32,
    /// Confidence wording for the sleep correlation sample.
    #[serde(default)]
    pub sleep_correlation_confidence: String,
    /// Three short plain-language answers at the top of the analytics screen:
    /// what got better, what got worse, what to do next.
    #[serde(default)]
    pub key_findings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DaySnapshot {
    pub date: NaiveDate,
    pub summary: DaySummary,
    pub productivity: ProductivityScore,
}

/// All-time average of the daily productivity score (`0..=100`), independent
/// of any selected period or of a single day.
///
/// Only days that actually have data (a habit mark, a night sleep record,
/// tracked time or a diary page) are averaged, exactly like the period average
/// on the Insights screen. Component averages are `0..=100` as well and `None`
/// when no counted day had that component.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct OverallProductivity {
    /// Mean daily productivity score over every day with data.
    pub average: Option<f64>,
    pub habit_component_average: Option<f64>,
    pub time_component_average: Option<f64>,
    pub sleep_component_average: Option<f64>,
    /// Number of days that contributed to the averages.
    pub days_with_data: u32,
    /// First and last calendar day with data (both `None` when there is none).
    pub first_day: Option<NaiveDate>,
    pub last_day: Option<NaiveDate>,
}

#[derive(Clone)]
pub struct InsightsService {
    reads: ReadRepositories,
    clock: Arc<dyn Clock>,
}

impl InsightsService {
    #[must_use]
    pub fn new(reads: ReadRepositories, clock: Arc<dyn Clock>) -> Self {
        Self { reads, clock }
    }

    pub fn overview(&self, range: DateRange, week_start: DayOfWeek) -> AppResult<InsightsOverview> {
        let today = self.clock.today();
        let aggregate = RangeAggregate::load_at(&self.reads, range, today)?;

        let mut stats = Vec::new();
        for habit in aggregate
            .habits
            .iter()
            .filter(|habit| range.iter_dates().any(|date| habit.is_active_on(date)))
        {
            let history = self.reads.habit_entries.list_for_habit(habit.id)?;
            stats.push(compute_habit_stats(
                habit,
                &history,
                range,
                today,
                week_start,
                aggregate.versions(habit.id),
                aggregate.global_pause(),
            ));
        }

        let sleeps = self.reads.sleep.list_between(range)?;
        let times = self.reads.time_entries.list_between(range)?;
        let sleep = sleep_stats(&sleeps);
        let time = time_distribution(&times);

        // Time-of-day analysis: each completed habit entry counts once at the
        // local hour it was logged. Night is 23..6, morning 6..12, day 12..17,
        // evening 17..23.
        let mut slot_counts = [0_u32; 4]; // morning, day, evening, night
        let mut slot_total = 0_u32;
        for entry in self.reads.habit_entries.list_between(range)? {
            if !entry.completed || entry.skipped {
                continue;
            }
            // Backdated marks would distort "best time of day": only count
            // entries logged on the same local calendar day they belong to.
            // Use the stored UTC offset at logging time (not the device's
            // current timezone), so travelling does not move old entries.
            let (local_date, hour) = entry_local_date_hour(&entry);
            if local_date != entry.date {
                continue;
            }
            let slot = match hour {
                6..=11 => 0,
                12..=16 => 1,
                17..=22 => 2,
                _ => 3,
            };
            slot_counts[slot] = slot_counts[slot].saturating_add(1);
            slot_total = slot_total.saturating_add(1);
        }
        let best_time_of_day = if slot_total == 0 {
            None
        } else {
            let mut best_slot = 0_usize;
            for slot in 1..4 {
                if slot_counts[slot] > slot_counts[best_slot] {
                    best_slot = slot;
                }
            }
            let slot_name = ["morning", "day", "evening", "night"][best_slot];
            Some(TimeOfDayInsight {
                slot: slot_name.to_owned(),
                completions: slot_counts[best_slot],
                total: slot_total,
            })
        };
        let mut missed_habits: Vec<MissedHabit> = stats
            .iter()
            .filter(|item| item.expected_completions >= 3.0 && item.completion_rate < 0.7)
            .map(|item| MissedHabit {
                habit_id: item.habit_id,
                name: item.habit_name.clone(),
                missed: (item.expected_completions - f64::from(item.completed))
                    .round()
                    .max(0.0) as u32,
                completed: item.completed,
                expected: item.expected_completions,
                completion_rate: item.completion_rate,
            })
            .collect();
        missed_habits.sort_by(|left, right| {
            right
                .missed
                .cmp(&left.missed)
                .then_with(|| left.completion_rate.total_cmp(&right.completion_rate))
                .then_with(|| left.name.cmp(&right.name))
        });
        missed_habits.truncate(5);

        let daily: Vec<DailyProductivity> = range
            .iter_dates()
            .map(|date| {
                let summary = aggregate.summary(date);
                let score = aggregate.productivity(date, ProductivityWeights::default());
                let mood = aggregate
                    .journal(date)
                    .and_then(|entry| entry.mood.map(habits_domain::values::Rating::value));
                let energy = aggregate
                    .journal(date)
                    .and_then(|entry| entry.energy.map(habits_domain::values::Rating::value));
                DailyProductivity {
                    date,
                    score: score.total,
                    has_data: score.has_data(),
                    sleep_minutes: summary.sleep_minutes,
                    completed_habits: summary.completed_habits,
                    due_habits: summary.due_habits,
                    tracked_minutes: summary.tracked_minutes,
                    useful_minutes: summary.useful_minutes,
                    wasted_minutes: summary.wasted_minutes,
                    mood,
                    energy,
                    has_journal: summary.has_journal,
                    habit_component: score.habit_component,
                    time_component: score.time_component,
                    sleep_component: score.sleep_component,
                }
            })
            .collect();

        // An in-progress today is shown in the daily list but never biases
        // period averages, trends or correlations.
        let complete_day =
            |day: &DailyProductivity| day.has_data && !(range.end() == today && day.date == today);
        let component_average = |pick: fn(&DailyProductivity) -> Option<f64>| -> Option<f64> {
            let values: Vec<f64> = daily
                .iter()
                .filter(|day| complete_day(day))
                .filter_map(pick)
                .collect();
            mean(&values)
        };
        let habit_component_average = component_average(|day| day.habit_component);
        let time_component_average = component_average(|day| day.time_component);
        let sleep_component_average = component_average(|day| day.sleep_component);

        // Previous period of the same length for an explicit comparison.
        let mut previous_productivity_average = None;
        let mut previous_completed_entries = 0_u32;
        let mut previous_expected_entries = 0.0_f64;
        if let (Some(start), Some(end)) = (
            range
                .start()
                .checked_sub_days(chrono::Days::new(u64::try_from(range.days()).unwrap_or(0))),
            range.start().checked_sub_days(chrono::Days::new(1)),
        ) && let Ok(previous_range) = DateRange::new(start, end)
        {
            let previous = RangeAggregate::load_at(&self.reads, previous_range, today)?;
            let scores: Vec<f64> = previous_range
                .iter_dates()
                .map(|date| previous.productivity(date, ProductivityWeights::default()))
                .filter(ProductivityScore::has_data)
                .map(|score| score.total)
                .collect();
            previous_productivity_average = mean(&scores);
            for habit in previous.habits.iter().filter(|habit| {
                previous_range
                    .iter_dates()
                    .any(|date| habit.is_active_on(date))
            }) {
                let history = self.reads.habit_entries.list_for_habit(habit.id)?;
                let stat = compute_habit_stats(
                    habit,
                    &history,
                    previous_range,
                    today,
                    week_start,
                    previous.versions(habit.id),
                    previous.global_pause(),
                );
                previous_completed_entries =
                    previous_completed_entries.saturating_add(stat.completed);
                previous_expected_entries += stat.expected_completions;
            }
        }

        let scored: Vec<f64> = daily
            .iter()
            .filter(|day| complete_day(day))
            .map(|day| day.score)
            .collect();
        let productivity_average = mean(&scored);

        let complete_daily: Vec<&DailyProductivity> =
            daily.iter().filter(|day| complete_day(day)).collect();
        let half = complete_daily.len() / 2;
        let (previous_scores, current_scores) = if half >= 3 {
            let tail_start = complete_daily.len() - half;
            (
                complete_daily[..half]
                    .iter()
                    .map(|day| day.score)
                    .collect::<Vec<_>>(),
                complete_daily[tail_start..]
                    .iter()
                    .map(|day| day.score)
                    .collect::<Vec<_>>(),
            )
        } else {
            (Vec::new(), Vec::new())
        };
        let productivity_trend = compare_periods(&current_scores, &previous_scores);

        // Sleep correlation uses productivity WITHOUT the sleep component so
        // the predictor is not embedded in the outcome by construction.
        let sleep_productivity_pairs: Vec<(f64, f64)> = daily
            .iter()
            .filter(|day| complete_day(day))
            .filter_map(|day| {
                let minutes = day.sleep_minutes?;
                let score =
                    aggregate.productivity_without_sleep(day.date, ProductivityWeights::default());
                score
                    .has_data()
                    .then_some((f64::from(minutes), score.total))
            })
            .collect();
        let sleep_productivity_correlation = pearson_pairs_reliable(&sleep_productivity_pairs);
        let sleep_productivity_pairs_count =
            u32::try_from(sleep_productivity_pairs.len()).unwrap_or(u32::MAX);
        let sleep_correlation_confidence = correlation_confidence(sleep_productivity_pairs.len())
            .label_ru()
            .to_owned();

        let mood_pairs: Vec<(f64, f64)> = daily
            .iter()
            .filter(|day| complete_day(day))
            .filter_map(|day| day.mood.map(|mood| (f64::from(mood), day.score)))
            .collect();
        let mood_productivity_pairs_count = u32::try_from(mood_pairs.len()).unwrap_or(u32::MAX);
        let mood_productivity_correlation = pearson_pairs_reliable(&mood_pairs);

        let mut weekday_scores: [Vec<f64>; 7] = std::array::from_fn(|_| Vec::new());
        for day in daily.iter().filter(|day| complete_day(day)) {
            let index = DayOfWeek::from_chrono(day.date.weekday()).index();
            weekday_scores[index].push(day.score);
        }
        let mut best_weekday: Option<DayOfWeek> = None;
        let mut best_weekday_average: Option<f64> = None;
        for day in DayOfWeek::ALL {
            if let Some(average) = mean(&weekday_scores[day.index()])
                && best_weekday_average.is_none_or(|best| average > best)
            {
                best_weekday = Some(day);
                best_weekday_average = Some(average);
            }
        }

        let achievements = self.achievements(today, week_start)?;

        let mut year_activity = Vec::new();
        if let Ok(year_range) = DateRange::new(today - chrono::Days::new(364), today) {
            let year = RangeAggregate::load_at(&self.reads, year_range, today)?;
            for date in year_range.iter_dates() {
                let summary = year.summary(date);
                let level = if summary.due_habits == 0 {
                    0
                } else if summary.completed_habits == 0 {
                    1
                } else if summary.completed_habits >= summary.due_habits {
                    3
                } else {
                    2
                };
                year_activity.push(ActivityDay { date, level });
            }
        }

        let journal_days = aggregate.journal_days();
        let active_habits = u32::try_from(
            aggregate
                .habits
                .iter()
                .filter(|habit| habit.is_active())
                .count(),
        )
        .unwrap_or(u32::MAX);
        let completed_entries = stats.iter().map(|stat| stat.completed).sum();
        let expected_entries = stats.iter().map(|stat| stat.expected_completions).sum();

        // Three plain-language answers for the top of the analytics screen.
        let mut key_findings: Vec<String> = Vec::new();
        let mut by_rate = stats.clone();
        by_rate.sort_by(|a, b| b.completion_rate.total_cmp(&a.completion_rate));
        if let Some(best) = by_rate
            .first()
            .filter(|item| item.completed > 0 && item.completion_rate >= 0.7)
        {
            key_findings.push(format!(
                "Лучше всего идёт «{}»: {}% выполнения.",
                best.habit_name,
                (best.completion_rate * 100.0).round()
            ));
        }
        if let Some(missed) = missed_habits.first() {
            key_findings.push(format!(
                "Хуже всего с «{}»: пропущено примерно {} раз за период.",
                missed.name, missed.missed
            ));
        } else if let Some(worst) = by_rate
            .last()
            .filter(|item| item.expected_completions > 0.0 && item.completion_rate < 0.7)
        {
            key_findings.push(format!(
                "Обратите внимание на «{}»: {}% выполнения.",
                worst.habit_name,
                (worst.completion_rate * 100.0).round()
            ));
        }
        // Correlation wording is intentionally cautious and gated by sample size.
        if sleep_productivity_pairs.len() >= MIN_CORRELATION_PAIRS
            && let Some(r) = sleep_productivity_correlation
        {
            let direction = if r >= 0.0 { "выше" } else { "ниже" };
            key_findings.push(format!(
                "Связано в ваших данных: при более длинном сне продуктивность {direction} (r={r:.2}, дней: {}, {}).",
                sleep_productivity_pairs.len(),
                correlation_confidence(sleep_productivity_pairs.len()).label_ru()
            ));
        }
        let insights = recommendations(&RecommendationContext {
            active_habits,
            habit_stats: stats.clone(),
            sleep,
            time,
            average_productivity: productivity_average,
            sleep_productivity_correlation,
            sleep_productivity_pairs: sleep_productivity_pairs.len(),
            journal_days,
            period_days: u32::try_from(range.days()).unwrap_or(u32::MAX),
        });
        if key_findings.len() < 3
            && let Some(recommendation) = insights.first()
        {
            let text = match recommendation.code {
                habits_analytics::recommendations::RecommendationCode::NoHabits => {
                    "Создайте первую привычку и отметьте её сегодня."
                }
                habits_analytics::recommendations::RecommendationCode::ShortSleep => {
                    "Попробуйте ложиться на 15–20 минут раньше."
                }
                habits_analytics::recommendations::RecommendationCode::Oversleeping => {
                    "Проверьте, не слишком ли длинный сон для вашего режима."
                }
                habits_analytics::recommendations::RecommendationCode::IrregularSleep => {
                    "Выберите постоянное время подъёма на неделю."
                }
                habits_analytics::recommendations::RecommendationCode::SleepProductivityLink => {
                    "Берегите сон: в ваших данных он связан с продуктивностью."
                }
                habits_analytics::recommendations::RecommendationCode::LowHabitCompletion => {
                    "Уменьшите цель одной привычки или включите минимальную версию."
                }
                habits_analytics::recommendations::RecommendationCode::HighWastedTime => {
                    "Добавьте один короткий перерыв без ленты и уведомлений."
                }
                habits_analytics::recommendations::RecommendationCode::LowJournaling => {
                    "Напишите одну строку в дневнике вечером."
                }
                habits_analytics::recommendations::RecommendationCode::KeepItUp => {
                    "Продолжайте в том же темпе и отметьте выполненное."
                }
            };
            key_findings.push(format!("Что сделать: {text}"));
        }
        key_findings.truncate(3);

        Ok(InsightsOverview {
            range,
            today,
            active_habits,
            habit_stats: stats,
            sleep,
            time,
            productivity_average,
            productivity_by_day: daily,
            productivity_trend,
            sleep_productivity_correlation,
            mood_productivity_correlation,
            best_weekday,
            best_weekday_average,
            journal_days,
            recommendations: insights,
            achievements,
            completed_entries,
            expected_entries,
            previous_productivity_average,
            previous_completed_entries,
            previous_expected_entries,
            habit_component_average,
            time_component_average,
            sleep_component_average,
            year_activity,
            best_time_of_day,
            missed_habits,
            sleep_productivity_pairs: sleep_productivity_pairs_count,
            mood_productivity_pairs: mood_productivity_pairs_count,
            sleep_correlation_confidence,
            key_findings,
        })
    }

    /// Cautious wording for a correlation: correlation is not causation and
    /// small samples are not shown as findings.
    #[must_use]
    pub fn describe_correlation(r: f64, pairs: usize) -> String {
        format!(
            "Связано в ваших данных (r={r:.2}, дней: {pairs}, {}). Это не диагноз и не доказательство причины.",
            correlation_confidence(pairs).label_ru()
        )
    }

    /// All-time milestone counters, independent of the selected period.
    fn achievements(&self, today: NaiveDate, week_start: DayOfWeek) -> AppResult<Vec<Achievement>> {
        let habits = self.reads.habits.list(true)?;
        let earliest = habits
            .iter()
            .map(|habit| habit.created_at.date_naive())
            .min()
            .unwrap_or(today);
        let all_range = |start: NaiveDate| {
            if start <= today {
                DateRange::new(start, today).ok()
            } else {
                None
            }
        };

        let mut completed_entries = 0_u32;
        let mut best_streak = 0_u32;
        let global_pause = global_pause_from_reads(&self.reads);
        if let Some(range) = all_range(earliest) {
            for habit in &habits {
                let history = self.reads.habit_entries.list_for_habit(habit.id)?;
                let versions = self.reads.habits.schedule_versions(habit.id)?;
                let stats = compute_habit_stats(
                    habit,
                    &history,
                    range,
                    today,
                    week_start,
                    &versions,
                    global_pause,
                );
                completed_entries = completed_entries.saturating_add(stats.completed);
                // "7 дней подряд" counts day-based streaks only; weekly
                // quotas have their own unit and must not unlock it.
                if stats.streak_unit == StreakUnit::Days {
                    best_streak = best_streak.max(stats.longest_streak);
                }
            }
        }

        let journal_entries;
        let journal_streak;
        let sleep_nights;
        let useful_minutes;
        if let Some(range) = all_range(NaiveDate::from_ymd_opt(2000, 1, 1).unwrap_or(today)) {
            let journal = self.reads.journal.list_between(range)?;
            journal_entries = u32::try_from(journal.len()).unwrap_or(u32::MAX);
            let dates: BTreeSet<NaiveDate> = journal.iter().map(|entry| entry.date).collect();
            journal_streak = longest_day_streak(&dates);
            let night_dates: BTreeSet<NaiveDate> = self
                .reads
                .sleep
                .list_between(range)?
                .iter()
                .filter(|record| record.kind == habits_domain::sleep::SleepKind::Night)
                .map(|record| record.date)
                .collect();
            sleep_nights = u32::try_from(night_dates.len()).unwrap_or(u32::MAX);
            useful_minutes = self
                .reads
                .time_entries
                .list_between(range)?
                .iter()
                .filter(|entry| entry.category == habits_domain::time_entry::TimeCategory::Useful)
                .map(|entry| entry.minutes.value())
                .fold(0_u32, u32::saturating_add);
        } else {
            journal_entries = 0;
            journal_streak = 0;
            sleep_nights = 0;
            useful_minutes = 0;
        }

        Ok(achievements(&AchievementInputs {
            habits: u32::try_from(habits.len()).unwrap_or(u32::MAX),
            completed_entries,
            best_streak,
            journal_entries,
            journal_streak,
            sleep_nights,
            useful_minutes,
        }))
    }

    /// Lightweight snapshot for the dashboard.
    pub fn day(&self, date: NaiveDate) -> AppResult<DaySnapshot> {
        let today = self.clock.today();
        let aggregate = RangeAggregate::load_at(&self.reads, DateRange::single(date), today)?;
        Ok(DaySnapshot {
            date,
            summary: aggregate.summary(date),
            productivity: aggregate.productivity(date, ProductivityWeights::default()),
        })
    }

    /// Overall productivity across the whole history: the mean daily score
    /// (`0..=100`) and component averages over every day that has data, from
    /// the first recorded day through today. Independent of the Insights
    /// period selector and of the current day.
    pub fn overall_productivity(&self) -> AppResult<OverallProductivity> {
        let today = self.clock.today();
        let Some(first_possible) = NaiveDate::from_ymd_opt(1, 1, 1) else {
            return Ok(OverallProductivity::default());
        };
        let range = DateRange::new(first_possible, today)?;
        let aggregate = RangeAggregate::load_at(&self.reads, range, today)?;
        let mut scores = Vec::new();
        let mut habit_components = Vec::new();
        let mut time_components = Vec::new();
        let mut sleep_components = Vec::new();
        let mut first_day: Option<NaiveDate> = None;
        let mut last_day: Option<NaiveDate> = None;
        for date in aggregate.dates_with_data() {
            let score = aggregate.productivity(date, ProductivityWeights::default());
            if !score.has_data() {
                continue;
            }
            first_day.get_or_insert(date);
            last_day = Some(date);
            scores.push(score.total);
            if let Some(value) = score.habit_component {
                habit_components.push(value);
            }
            if let Some(value) = score.time_component {
                time_components.push(value);
            }
            if let Some(value) = score.sleep_component {
                sleep_components.push(value);
            }
        }
        Ok(OverallProductivity {
            average: mean(&scores),
            habit_component_average: mean(&habit_components),
            time_component_average: mean(&time_components),
            sleep_component_average: mean(&sleep_components),
            days_with_data: u32::try_from(scores.len()).unwrap_or(u32::MAX),
            first_day,
            last_day,
        })
    }
}

fn global_pause_from_reads(reads: &ReadRepositories) -> Option<(NaiveDate, NaiveDate)> {
    reads
        .settings
        .as_ref()
        .and_then(|settings| settings.load().ok())
        .and_then(|settings| {
            settings
                .global_pause_from
                .zip(settings.global_pause_until)
                .filter(|(from, until)| from <= until)
        })
}

fn entry_local_date_hour(entry: &HabitEntry) -> (NaiveDate, u32) {
    if let Some(offset) = entry
        .timezone_offset_minutes
        .and_then(|minutes| minutes.checked_mul(60))
        .and_then(FixedOffset::east_opt)
    {
        let local = entry.logged_at.with_timezone(&offset);
        return (local.date_naive(), local.hour());
    }
    let local = entry.logged_at.with_timezone(&chrono::Local);
    (local.date_naive(), local.hour())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chrono::{FixedOffset, NaiveDate, TimeZone, Utc};
    use habits_analytics::achievements::AchievementCode;
    use habits_analytics::recommendations::RecommendationCode;
    use habits_domain::habit::{Habit, HabitSchedule};
    use habits_domain::habit_entry::HabitEntry;
    use habits_domain::journal::JournalEntry;
    use habits_domain::sleep::{SleepKind, SleepRecord};
    use habits_domain::time_entry::{TimeCategory, TimeEntry};
    use habits_domain::values::{HabitName, Minutes, Rating, TargetAmount};

    use super::*;
    use crate::test_support::{
        FakeHabitEntryRepository, FakeHabitRepository, FakeJournalRepository,
        FakeSettingsRepository, FakeSleepRepository, FakeTimeEntryRepository, fake_clock,
    };

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn empty_reads() -> ReadRepositories {
        ReadRepositories::new(
            Arc::new(FakeHabitRepository::default()),
            Arc::new(FakeHabitEntryRepository::default()),
            Arc::new(FakeSleepRepository::default()),
            Arc::new(FakeTimeEntryRepository::default()),
            Arc::new(FakeJournalRepository::default()),
        )
    }

    fn clock() -> Arc<dyn Clock> {
        fake_clock(
            Utc.with_ymd_and_hms(2026, 2, 10, 12, 0, 0).unwrap(),
            date(2026, 2, 10),
        )
    }

    #[test]
    fn overview_reports_best_time_of_day_and_regularly_missed_habits() {
        let habits = Arc::new(FakeHabitRepository::default());
        let entries = Arc::new(FakeHabitEntryRepository::default());
        let habit = Habit::new(
            HabitName::new("Зарядка").unwrap(),
            HabitSchedule::Daily,
            TargetAmount::one(),
            Utc.with_ymd_and_hms(2026, 1, 1, 12, 0, 0).unwrap(),
        )
        .unwrap();
        habits.habits.lock().unwrap().push(habit.clone());
        // Two completed days out of ten -> regularly missed.
        for day in [1_u32, 2] {
            entries.entries.lock().unwrap().push(
                HabitEntry::log(
                    &habit,
                    date(2026, 2, day),
                    1.0,
                    "",
                    Utc.with_ymd_and_hms(2026, 2, day, 7, 30, 0).unwrap(),
                )
                .unwrap(),
            );
        }
        let reads = ReadRepositories::new(
            habits,
            entries,
            Arc::new(FakeSleepRepository::default()),
            Arc::new(FakeTimeEntryRepository::default()),
            Arc::new(FakeJournalRepository::default()),
        );
        let service = InsightsService::new(reads, clock());
        let range = DateRange::new(date(2026, 2, 1), date(2026, 2, 10)).unwrap();
        let overview = service.overview(range, DayOfWeek::Monday).unwrap();
        let best = overview.best_time_of_day.expect("time of day insight");
        assert_eq!(best.total, 2);
        assert_eq!(best.completions, 2);
        assert!(["morning", "day", "evening", "night"].contains(&best.slot.as_str()));
        let missed = overview
            .missed_habits
            .iter()
            .find(|item| item.name == "Зарядка")
            .expect("regularly missed habit");
        assert_eq!(missed.completed, 2);
        assert_eq!(missed.missed, 8);
        assert!(missed.completion_rate <= 0.7);
    }

    #[test]
    fn empty_data_still_produces_an_overview() {
        let service = InsightsService::new(empty_reads(), clock());
        let range = DateRange::new(date(2026, 2, 1), date(2026, 2, 10)).unwrap();
        let overview = service.overview(range, DayOfWeek::Monday).unwrap();
        assert_eq!(overview.active_habits, 0);
        assert_eq!(overview.habit_stats, Vec::new());
        assert!(overview.productivity_average.is_none());
        assert_eq!(overview.productivity_by_day.len(), 10);
        assert!(
            overview
                .recommendations
                .iter()
                .any(|item| item.code == RecommendationCode::NoHabits)
        );
    }

    #[test]
    fn overview_combines_habits_sleep_time_and_journal() {
        let habits = Arc::new(FakeHabitRepository::default());
        let entries = Arc::new(FakeHabitEntryRepository::default());
        let sleeps = Arc::new(FakeSleepRepository::default());
        let times = Arc::new(FakeTimeEntryRepository::default());
        let journal = Arc::new(FakeJournalRepository::default());

        let habit = Habit::new(
            HabitName::new("Бег").unwrap(),
            HabitSchedule::Daily,
            TargetAmount::one(),
            Utc.with_ymd_and_hms(2026, 1, 1, 12, 0, 0).unwrap(),
        )
        .unwrap();
        habits.habits.lock().unwrap().push(habit.clone());
        let offset = FixedOffset::east_opt(3 * 3600).unwrap();
        for day in 1..=5 {
            entries
                .entries
                .lock()
                .unwrap()
                .push(HabitEntry::log(&habit, date(2026, 2, day), 1.0, "", Utc::now()).unwrap());
            let sleep_date = date(2026, 2, day);
            let bedtime_date = sleep_date.pred_opt().unwrap();
            sleeps.records.lock().unwrap().push(
                SleepRecord::new(
                    sleep_date,
                    SleepKind::Night,
                    offset
                        .with_ymd_and_hms(
                            bedtime_date.year(),
                            bedtime_date.month(),
                            bedtime_date.day(),
                            23,
                            0,
                            0,
                        )
                        .unwrap(),
                    offset.with_ymd_and_hms(2026, 2, day, 7, 0, 0).unwrap(),
                    Rating::new(4).unwrap(),
                    "",
                )
                .unwrap(),
            );
            times.entries.lock().unwrap().push(
                TimeEntry::new(
                    sleep_date,
                    TimeCategory::Useful,
                    "Работа",
                    Minutes::new(60).unwrap(),
                    "",
                    Utc::now(),
                )
                .unwrap(),
            );
        }
        for day in [1, 3] {
            journal.entries.lock().unwrap().push(
                JournalEntry::new(date(2026, 2, day), "", "День", None, &[], Utc::now()).unwrap(),
            );
        }

        let reads = ReadRepositories::new(habits, entries, sleeps, times, journal);
        let service = InsightsService::new(reads, clock());
        let range = DateRange::new(date(2026, 2, 1), date(2026, 2, 10)).unwrap();
        let overview = service.overview(range, DayOfWeek::Monday).unwrap();

        assert_eq!(overview.active_habits, 1);
        assert_eq!(overview.habit_stats.len(), 1);
        assert_eq!(overview.habit_stats[0].completed, 5);
        assert!((overview.habit_stats[0].expected_completions - 10.0).abs() < 1e-9);
        assert_eq!(overview.sleep.nights, 5);
        assert_eq!(overview.time.useful_minutes, 5 * 60);
        assert_eq!(overview.journal_days, 2);
        assert_eq!(overview.completed_entries, 5);
        assert!(overview.productivity_average.is_some());
        assert!(overview.productivity_by_day.iter().any(|day| day.has_data));
    }

    #[test]
    fn overall_productivity_is_empty_without_data() {
        let service = InsightsService::new(empty_reads(), clock());
        let overall = service.overall_productivity().unwrap();
        assert!(overall.average.is_none());
        assert!(overall.habit_component_average.is_none());
        assert!(overall.time_component_average.is_none());
        assert!(overall.sleep_component_average.is_none());
        assert_eq!(overall.days_with_data, 0);
        assert!(overall.first_day.is_none());
        assert!(overall.last_day.is_none());
    }

    #[test]
    fn overall_productivity_averages_every_day_with_data_across_history() {
        let habits = Arc::new(FakeHabitRepository::default());
        let entries = Arc::new(FakeHabitEntryRepository::default());
        let sleeps = Arc::new(FakeSleepRepository::default());
        let times = Arc::new(FakeTimeEntryRepository::default());
        let journal = Arc::new(FakeJournalRepository::default());

        let habit = Habit::new(
            HabitName::new("Бег").unwrap(),
            HabitSchedule::Daily,
            TargetAmount::one(),
            Utc.with_ymd_and_hms(2019, 1, 1, 9, 0, 0).unwrap(),
        )
        .unwrap();
        habits.habits.lock().unwrap().push(habit.clone());
        for day in [date(2019, 1, 1), date(2026, 2, 1)] {
            entries
                .entries
                .lock()
                .unwrap()
                .push(HabitEntry::log(&habit, day, 1.0, "", Utc::now()).unwrap());
        }
        let offset = FixedOffset::east_opt(3 * 3600).unwrap();
        let night = |sleep_date: NaiveDate| {
            let bedtime_date = sleep_date.pred_opt().unwrap();
            SleepRecord::new(
                sleep_date,
                SleepKind::Night,
                offset
                    .with_ymd_and_hms(
                        bedtime_date.year(),
                        bedtime_date.month(),
                        bedtime_date.day(),
                        23,
                        0,
                        0,
                    )
                    .unwrap(),
                offset
                    .with_ymd_and_hms(
                        sleep_date.year(),
                        sleep_date.month(),
                        sleep_date.day(),
                        7,
                        0,
                        0,
                    )
                    .unwrap(),
                Rating::new(4).unwrap(),
                "",
            )
            .unwrap()
        };
        // Night sleep before any habit existed: sleep-only day = 100.
        sleeps
            .records
            .lock()
            .unwrap()
            .push(night(date(2018, 12, 30)));
        // Habit + 8h sleep = 100.
        sleeps.records.lock().unwrap().push(night(date(2019, 1, 1)));
        // Useful time only, habit missed: (0*0.5 + 100*0.3) / 0.8 = 37.5.
        times.entries.lock().unwrap().push(
            TimeEntry::new(
                date(2019, 1, 2),
                TimeCategory::Useful,
                "Работа",
                Minutes::new(60).unwrap(),
                "",
                Utc::now(),
            )
            .unwrap(),
        );
        // Habit done only = 100.
        // 8h sleep, habit missed: (0*0.5 + 100*0.2) / 0.7 = 28.5714...
        sleeps.records.lock().unwrap().push(night(date(2026, 2, 3)));

        let reads = ReadRepositories::new(habits, entries, sleeps, times, journal);
        let service = InsightsService::new(reads, clock());
        let overall = service.overall_productivity().unwrap();

        let expected_average = (100.0 + 100.0 + 37.5 + 100.0 + 200.0 / 7.0) / 5.0;
        assert!(
            (overall.average.unwrap() - expected_average).abs() < 1e-9,
            "average was {:?}",
            overall.average
        );
        assert_eq!(overall.days_with_data, 5);
        assert_eq!(overall.first_day, Some(date(2018, 12, 30)));
        assert_eq!(overall.last_day, Some(date(2026, 2, 3)));
        // Habit component: 100, 0, 100, 0 over the four days where the habit
        // was already active.
        assert!((overall.habit_component_average.unwrap() - 50.0).abs() < 1e-9);
        assert!((overall.time_component_average.unwrap() - 100.0).abs() < 1e-9);
        assert!((overall.sleep_component_average.unwrap() - 100.0).abs() < 1e-9);

        // The all-time average is independent of a short period overview.
        let week = DateRange::new(date(2026, 2, 1), date(2026, 2, 7)).unwrap();
        let recent = service.overview(week, DayOfWeek::Monday).unwrap();
        assert_ne!(
            recent.productivity_average.map(f64::round),
            overall.average.map(f64::round)
        );
    }

    #[test]
    fn day_snapshot_reflects_a_single_date() {
        let service = InsightsService::new(empty_reads(), clock());
        let snapshot = service.day(date(2026, 2, 10)).unwrap();
        assert_eq!(snapshot.date, date(2026, 2, 10));
        assert!(!snapshot.productivity.has_data());
    }

    #[test]
    fn archived_habit_stays_in_period_stats_and_is_compared_symmetrically() {
        let habits = Arc::new(FakeHabitRepository::default());
        let entries = Arc::new(FakeHabitEntryRepository::default());
        let mut habit = Habit::new(
            HabitName::new("Бег").unwrap(),
            HabitSchedule::Daily,
            TargetAmount::one(),
            Utc.with_ymd_and_hms(2026, 1, 1, 12, 0, 0).unwrap(),
        )
        .unwrap();
        habit.archive(Utc.with_ymd_and_hms(2026, 2, 10, 12, 0, 0).unwrap());
        habits.habits.lock().unwrap().push(habit.clone());
        for day in 1..=9 {
            entries
                .entries
                .lock()
                .unwrap()
                .push(HabitEntry::log(&habit, date(2026, 2, day), 1.0, "", Utc::now()).unwrap());
        }
        let reads = ReadRepositories::new(
            habits,
            entries,
            Arc::new(FakeSleepRepository::default()),
            Arc::new(FakeTimeEntryRepository::default()),
            Arc::new(FakeJournalRepository::default()),
        );
        let service = InsightsService::new(reads, clock());
        let range = DateRange::new(date(2026, 2, 1), date(2026, 2, 10)).unwrap();
        let overview = service.overview(range, DayOfWeek::Monday).unwrap();
        assert_eq!(overview.active_habits, 0);
        assert_eq!(overview.habit_stats.len(), 1);
        assert_eq!(overview.habit_stats[0].completed, 9);
        assert!((overview.habit_stats[0].expected_completions - 9.0).abs() < 1e-9);
        assert_eq!(overview.completed_entries, 9);
        assert_eq!(overview.previous_expected_entries, 10.0);
    }

    #[test]
    fn pause_range_does_not_retroactively_erase_history() {
        let habits = Arc::new(FakeHabitRepository::default());
        let entries = Arc::new(FakeHabitEntryRepository::default());
        let mut habit = Habit::new(
            HabitName::new("Чтение").unwrap(),
            HabitSchedule::Daily,
            TargetAmount::one(),
            Utc.with_ymd_and_hms(2026, 1, 1, 12, 0, 0).unwrap(),
        )
        .unwrap();
        habit.set_pause_range(Some(date(2026, 2, 10)), Some(date(2026, 2, 20)));
        habits.habits.lock().unwrap().push(habit.clone());
        for day in 1..=9 {
            entries
                .entries
                .lock()
                .unwrap()
                .push(HabitEntry::log(&habit, date(2026, 2, day), 1.0, "", Utc::now()).unwrap());
        }
        let reads = ReadRepositories::new(
            habits,
            entries,
            Arc::new(FakeSleepRepository::default()),
            Arc::new(FakeTimeEntryRepository::default()),
            Arc::new(FakeJournalRepository::default()),
        );
        let service = InsightsService::new(reads, clock());
        let range = DateRange::new(date(2026, 1, 1), date(2026, 2, 10)).unwrap();
        let overview = service.overview(range, DayOfWeek::Monday).unwrap();
        assert_eq!(overview.habit_stats[0].completed, 9);
        assert_eq!(overview.habit_stats[0].current_streak, 9);
        let snapshot = service.day(date(2026, 2, 5)).unwrap();
        assert_eq!(snapshot.summary.due_habits, 1);
        assert_eq!(snapshot.summary.completed_habits, 1);
        let paused = service.day(date(2026, 2, 10)).unwrap();
        assert_eq!(paused.summary.due_habits, 0);
    }

    #[test]
    fn time_of_day_uses_stored_offset_not_current_device_timezone() {
        let habits = Arc::new(FakeHabitRepository::default());
        let entries = Arc::new(FakeHabitEntryRepository::default());
        let habit = Habit::new(
            HabitName::new("Зарядка").unwrap(),
            HabitSchedule::Daily,
            TargetAmount::one(),
            Utc.with_ymd_and_hms(2026, 1, 1, 12, 0, 0).unwrap(),
        )
        .unwrap();
        habits.habits.lock().unwrap().push(habit.clone());
        let mut entry = HabitEntry::log(
            &habit,
            date(2026, 2, 1),
            1.0,
            "",
            Utc.with_ymd_and_hms(2026, 2, 1, 7, 0, 0).unwrap(),
        )
        .unwrap();
        entry.timezone_offset_minutes = Some(180);
        entries.entries.lock().unwrap().push(entry);
        let reads = ReadRepositories::new(
            habits,
            entries,
            Arc::new(FakeSleepRepository::default()),
            Arc::new(FakeTimeEntryRepository::default()),
            Arc::new(FakeJournalRepository::default()),
        );
        let service = InsightsService::new(reads, clock());
        let overview = service
            .overview(
                DateRange::new(date(2026, 2, 1), date(2026, 2, 1)).unwrap(),
                DayOfWeek::Monday,
            )
            .unwrap();
        let best = overview.best_time_of_day.expect("time of day");
        assert_eq!(best.slot, "morning");
        assert_eq!(best.completions, 1);
    }

    #[test]
    fn sleep_correlation_needs_pairs_and_non_sleep_productivity() {
        let sleeps = Arc::new(FakeSleepRepository::default());
        let offset = FixedOffset::east_opt(3 * 3600).unwrap();
        for day in 1..=14 {
            let date_value = date(2026, 2, day);
            let wake = offset.with_ymd_and_hms(2026, 2, day, 7, 0, 0).unwrap();
            let bed = wake - chrono::Duration::minutes(420 + i64::from(day) * 5);
            sleeps.records.lock().unwrap().push(
                SleepRecord::new(
                    date_value,
                    SleepKind::Night,
                    bed,
                    wake,
                    Rating::new(4).unwrap(),
                    "",
                )
                .unwrap(),
            );
        }
        let reads = ReadRepositories::new(
            Arc::new(FakeHabitRepository::default()),
            Arc::new(FakeHabitEntryRepository::default()),
            sleeps,
            Arc::new(FakeTimeEntryRepository::default()),
            Arc::new(FakeJournalRepository::default()),
        );
        let service = InsightsService::new(reads, clock());
        let overview = service
            .overview(
                DateRange::new(date(2026, 2, 1), date(2026, 2, 14)).unwrap(),
                DayOfWeek::Monday,
            )
            .unwrap();
        // Without habits/time there is no non-sleep productivity to correlate.
        assert_eq!(overview.sleep_productivity_pairs, 0);
        assert!(overview.sleep_productivity_correlation.is_none());
    }

    #[test]
    fn productivity_average_and_trend_exclude_in_progress_today() {
        let habits = Arc::new(FakeHabitRepository::default());
        let entries = Arc::new(FakeHabitEntryRepository::default());
        let habit = Habit::new(
            HabitName::new("Бег").unwrap(),
            HabitSchedule::Daily,
            TargetAmount::one(),
            Utc.with_ymd_and_hms(2026, 1, 1, 12, 0, 0).unwrap(),
        )
        .unwrap();
        habits.habits.lock().unwrap().push(habit.clone());
        for day in 1..=6 {
            entries
                .entries
                .lock()
                .unwrap()
                .push(HabitEntry::log(&habit, date(2026, 2, day), 1.0, "", Utc::now()).unwrap());
        }
        let reads = ReadRepositories::new(
            habits,
            entries,
            Arc::new(FakeSleepRepository::default()),
            Arc::new(FakeTimeEntryRepository::default()),
            Arc::new(FakeJournalRepository::default()),
        );
        let service = InsightsService::new(
            reads,
            fake_clock(
                Utc.with_ymd_and_hms(2026, 2, 7, 9, 0, 0).unwrap(),
                date(2026, 2, 7),
            ),
        );
        let overview = service
            .overview(
                DateRange::new(date(2026, 2, 1), date(2026, 2, 7)).unwrap(),
                DayOfWeek::Monday,
            )
            .unwrap();
        assert!((overview.productivity_average.unwrap() - 100.0).abs() < 1e-9);
        assert_eq!(
            overview.productivity_trend.map(|trend| trend.direction),
            Some(habits_analytics::trend::TrendDirection::Flat)
        );
        // Today itself is still present in the daily list as in-progress data.
        assert_eq!(overview.productivity_by_day.len(), 7);
        assert_eq!(overview.productivity_by_day[6].score, 0.0);
    }

    #[test]
    fn global_pause_setting_is_respected_by_projections() {
        let habits = Arc::new(FakeHabitRepository::default());
        let habit = Habit::new(
            HabitName::new("Бег").unwrap(),
            HabitSchedule::Daily,
            TargetAmount::one(),
            Utc.with_ymd_and_hms(2026, 2, 1, 12, 0, 0).unwrap(),
        )
        .unwrap();
        habits.habits.lock().unwrap().push(habit);
        let settings = Arc::new(FakeSettingsRepository::default());
        {
            let mut value = settings.settings.lock().unwrap();
            value.global_pause_from = Some(date(2026, 2, 2));
            value.global_pause_until = Some(date(2026, 2, 3));
        }
        let reads = ReadRepositories::new(
            habits,
            Arc::new(FakeHabitEntryRepository::default()),
            Arc::new(FakeSleepRepository::default()),
            Arc::new(FakeTimeEntryRepository::default()),
            Arc::new(FakeJournalRepository::default()),
        )
        .with_settings(settings);
        let service = InsightsService::new(reads, clock());
        let overview = service
            .overview(
                DateRange::new(date(2026, 2, 1), date(2026, 2, 4)).unwrap(),
                DayOfWeek::Monday,
            )
            .unwrap();
        assert_eq!(overview.habit_stats[0].expected_completions, 2.0);
        assert_eq!(service.day(date(2026, 2, 2)).unwrap().summary.due_habits, 0);
        assert_eq!(service.day(date(2026, 2, 4)).unwrap().summary.due_habits, 1);
    }

    #[test]
    fn negative_habit_clean_days_unlock_day_streak_achievement() {
        let habits = Arc::new(FakeHabitRepository::default());
        let mut quit = Habit::new(
            HabitName::new("Не курить").unwrap(),
            HabitSchedule::Daily,
            TargetAmount::one(),
            Utc.with_ymd_and_hms(2026, 2, 1, 12, 0, 0).unwrap(),
        )
        .unwrap();
        quit.negative = true;
        habits.habits.lock().unwrap().push(quit);
        let reads = ReadRepositories::new(
            habits,
            Arc::new(FakeHabitEntryRepository::default()),
            Arc::new(FakeSleepRepository::default()),
            Arc::new(FakeTimeEntryRepository::default()),
            Arc::new(FakeJournalRepository::default()),
        );
        let service = InsightsService::new(reads, clock());
        let overview = service
            .overview(
                DateRange::new(date(2026, 2, 1), date(2026, 2, 10)).unwrap(),
                DayOfWeek::Monday,
            )
            .unwrap();
        assert_eq!(overview.habit_stats[0].completed, 9);
        assert_eq!(overview.habit_stats[0].current_streak, 9);
        let streak7 = overview
            .achievements
            .iter()
            .find(|item| item.code == AchievementCode::Streak7)
            .unwrap();
        assert!(streak7.unlocked);
    }
}
