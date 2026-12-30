//! Rule-based, explainable recommendations.
//!
//! The engine returns stable codes plus evidence values instead of localised
//! prose, so the presentation layer owns the wording and the rules stay
//! testable.

use serde::{Deserialize, Serialize};

use crate::habit_stats::HabitStats;
use crate::sleep_stats::SleepStats;
use crate::time_distribution::TimeDistribution;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecommendationCode {
    NoHabits,
    ShortSleep,
    Oversleeping,
    IrregularSleep,
    SleepProductivityLink,
    LowHabitCompletion,
    HighWastedTime,
    LowJournaling,
    KeepItUp,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Recommendation {
    pub code: RecommendationCode,
    /// Higher is more important (1..=5).
    pub priority: u8,
    /// Habit name or other subject, when applicable.
    pub subject: Option<String>,
    /// Evidence value: completion rate, correlation, minutes, ...
    pub value: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RecommendationContext {
    pub active_habits: u32,
    pub habit_stats: Vec<HabitStats>,
    pub sleep: SleepStats,
    pub time: TimeDistribution,
    pub average_productivity: Option<f64>,
    /// Pearson r between sleep and productivity per day (only reliable when
    /// `sleep_productivity_pairs >= MIN_CORRELATION_PAIRS`).
    pub sleep_productivity_correlation: Option<f64>,
    pub sleep_productivity_pairs: usize,
    pub journal_days: u32,
    pub period_days: u32,
}

const SHORT_SLEEP_MINUTES: f64 = 7.0 * 60.0;
const LONG_SLEEP_MINUTES: f64 = 9.5 * 60.0;
const IRREGULAR_SLEEP_STDDEV: f64 = 90.0;
const MIN_SLEEP_NIGHTS_FOR_RECOMMENDATION: u32 = 5;
const MIN_WASTED_TOTAL_MINUTES: u32 = 300;

/// Returns at most six recommendations, most important first.
#[must_use]
pub fn recommendations(context: &RecommendationContext) -> Vec<Recommendation> {
    let mut result = Vec::new();

    if context.active_habits == 0 {
        result.push(Recommendation {
            code: RecommendationCode::NoHabits,
            priority: 5,
            subject: None,
            value: None,
        });
    }

    if context.sleep.nights >= MIN_SLEEP_NIGHTS_FOR_RECOMMENDATION
        && let Some(average) = context.sleep.average_actual_duration_minutes
    {
        if average < SHORT_SLEEP_MINUTES {
            result.push(Recommendation {
                code: RecommendationCode::ShortSleep,
                priority: 5,
                subject: None,
                value: Some(average),
            });
        } else if average > LONG_SLEEP_MINUTES {
            result.push(Recommendation {
                code: RecommendationCode::Oversleeping,
                priority: 2,
                subject: None,
                value: Some(average),
            });
        }
    }

    if context.sleep.nights >= MIN_SLEEP_NIGHTS_FOR_RECOMMENDATION {
        let bed = context.sleep.bedtime_stddev_minutes.unwrap_or(0.0);
        let wake = context.sleep.wake_stddev_minutes.unwrap_or(0.0);
        let spread = bed.max(wake);
        let inconsistent = context
            .sleep
            .consistency_score
            .is_some_and(|score| score < 50.0);
        if spread > IRREGULAR_SLEEP_STDDEV || inconsistent {
            result.push(Recommendation {
                code: RecommendationCode::IrregularSleep,
                priority: 4,
                subject: None,
                value: Some(spread),
            });
        }
    }

    if context.sleep_productivity_pairs >= crate::correlation::MIN_CORRELATION_PAIRS
        && let Some(r) = context.sleep_productivity_correlation
        && r.is_finite()
        && r.abs() >= 0.3
    {
        result.push(Recommendation {
            code: RecommendationCode::SleepProductivityLink,
            priority: 3,
            subject: None,
            value: Some(r),
        });
    }

    if let Some(worst) = context
        .habit_stats
        .iter()
        .filter(|stats| stats.expected_completions >= 7.0 && stats.completion_rate < 0.5)
        .min_by(|a, b| a.completion_rate.total_cmp(&b.completion_rate))
    {
        result.push(Recommendation {
            code: RecommendationCode::LowHabitCompletion,
            priority: 4,
            subject: Some(worst.habit_name.clone()),
            value: Some(worst.completion_rate),
        });
    }

    if context.period_days >= 7
        && context.time.total_minutes >= MIN_WASTED_TOTAL_MINUTES
        && context.time.wasted_ratio() > 0.3
    {
        result.push(Recommendation {
            code: RecommendationCode::HighWastedTime,
            priority: 3,
            subject: None,
            value: Some(context.time.wasted_ratio()),
        });
    }

    if context.period_days >= 7
        && u64::from(context.journal_days) * 3 < u64::from(context.period_days)
    {
        result.push(Recommendation {
            code: RecommendationCode::LowJournaling,
            priority: 2,
            subject: None,
            value: Some(f64::from(context.journal_days)),
        });
    }

    let has_high_priority = result.iter().any(|item| item.priority >= 4);
    if !has_high_priority
        && let Some(productivity) = context.average_productivity
        && productivity >= 75.0
    {
        result.push(Recommendation {
            code: RecommendationCode::KeepItUp,
            priority: 1,
            subject: None,
            value: Some(productivity),
        });
    }

    result.sort_by(|a, b| {
        b.priority
            .cmp(&a.priority)
            .then_with(|| format!("{:?}", a.code).cmp(&format!("{:?}", b.code)))
    });
    result.truncate(6);
    result
}

#[cfg(test)]
mod tests {
    use chrono::{NaiveDate, TimeZone, Utc};
    use habits_domain::days::DayOfWeek;
    use habits_domain::habit::{Habit, HabitSchedule};
    use habits_domain::habit_entry::HabitEntry;
    use habits_domain::range::DateRange;
    use habits_domain::values::{HabitName, TargetAmount};

    use super::*;
    use crate::habit_stats::habit_stats;
    use crate::sleep_stats::sleep_stats;
    use crate::time_distribution::time_distribution;

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn base_context() -> RecommendationContext {
        RecommendationContext {
            active_habits: 2,
            habit_stats: Vec::new(),
            sleep: sleep_stats(&[]),
            time: time_distribution(&[]),
            average_productivity: Some(80.0),
            sleep_productivity_correlation: None,
            sleep_productivity_pairs: 0,
            journal_days: 5,
            period_days: 14,
        }
    }

    fn codes(result: &[Recommendation]) -> Vec<RecommendationCode> {
        result.iter().map(|item| item.code).collect()
    }

    #[test]
    fn no_habits_is_the_top_priority() {
        let context = RecommendationContext {
            active_habits: 0,
            ..base_context()
        };
        let result = recommendations(&context);
        assert_eq!(result[0].code, RecommendationCode::NoHabits);
    }

    #[test]
    fn short_sleep_is_reported() {
        let context = RecommendationContext {
            sleep: SleepStats {
                nights: 5,
                naps: 0,
                average_duration_minutes: Some(360.0),
                median_duration_minutes: Some(360.0),
                average_time_in_bed_minutes: Some(375.0),
                average_quality: Some(3.0),
                bedtime_mean_minutes: Some(60.0),
                bedtime_stddev_minutes: Some(20.0),
                wake_mean_minutes: Some(7.0 * 60.0),
                wake_stddev_minutes: Some(20.0),
                consistency_score: Some(80.0),
                average_actual_duration_minutes: Some(360.0),
                average_efficiency_percent: Some(96.0),
                average_latency_minutes: Some(15.0),
                total_awakenings: 1,
            },
            ..base_context()
        };
        let result = recommendations(&context);
        assert!(codes(&result).contains(&RecommendationCode::ShortSleep));
    }

    #[test]
    fn low_habit_completion_uses_the_worst_habit() {
        let habit = Habit::new(
            HabitName::new("Бег").unwrap(),
            HabitSchedule::Daily,
            TargetAmount::one(),
            Utc.with_ymd_and_hms(2026, 1, 1, 12, 0, 0).unwrap(),
        )
        .unwrap();
        let range = DateRange::new(date(2026, 2, 1), date(2026, 2, 14)).unwrap();
        let entries = vec![HabitEntry::log(&habit, date(2026, 2, 1), 1.0, "", Utc::now()).unwrap()];
        let stats = habit_stats(
            &habit,
            &entries,
            range,
            date(2026, 2, 14),
            DayOfWeek::Monday,
        );
        let context = RecommendationContext {
            habit_stats: vec![stats],
            ..base_context()
        };
        let result = recommendations(&context);
        assert!(codes(&result).contains(&RecommendationCode::LowHabitCompletion));
        assert_eq!(
            result
                .iter()
                .find(|item| item.code == RecommendationCode::LowHabitCompletion)
                .unwrap()
                .subject
                .as_deref(),
            Some("Бег")
        );
    }

    #[test]
    fn positive_context_ends_with_encouragement() {
        let context = RecommendationContext {
            active_habits: 1,
            journal_days: 14,
            ..base_context()
        };
        let result = recommendations(&context);
        assert_eq!(codes(&result), vec![RecommendationCode::KeepItUp]);
    }

    #[test]
    fn results_are_sorted_and_limited() {
        let context = RecommendationContext {
            active_habits: 0,
            journal_days: 0,
            period_days: 30,
            ..base_context()
        };
        let result = recommendations(&context);
        assert!(result.len() <= 6);
        assert!(
            result
                .windows(2)
                .all(|pair| pair[0].priority >= pair[1].priority)
        );
    }

    #[test]
    fn tiny_sleep_samples_do_not_produce_recommendations() {
        let mut context = base_context();
        context.sleep.nights = 1;
        context.sleep.average_actual_duration_minutes = Some(240.0);
        let result = recommendations(&context);
        assert!(!codes(&result).contains(&RecommendationCode::ShortSleep));
        context.sleep.nights = 2;
        context.sleep.bedtime_stddev_minutes = Some(300.0);
        let result = recommendations(&context);
        assert!(!codes(&result).contains(&RecommendationCode::IrregularSleep));
    }

    #[test]
    fn irregular_wake_or_low_consistency_triggers_irregular_sleep() {
        let mut context = base_context();
        context.sleep.nights = 7;
        context.sleep.bedtime_stddev_minutes = Some(5.0);
        context.sleep.wake_stddev_minutes = Some(150.0);
        context.sleep.consistency_score = Some(43.0);
        assert!(codes(&recommendations(&context)).contains(&RecommendationCode::IrregularSleep));
    }

    #[test]
    fn correlation_recommendation_requires_min_pairs_and_high_waste_requires_volume() {
        let mut context = base_context();
        context.sleep_productivity_correlation = Some(0.9);
        context.sleep_productivity_pairs = 3;
        assert!(
            !codes(&recommendations(&context)).contains(&RecommendationCode::SleepProductivityLink)
        );
        context.sleep_productivity_pairs = 14;
        assert!(
            codes(&recommendations(&context)).contains(&RecommendationCode::SleepProductivityLink)
        );

        context.time = time_distribution(&[{
            habits_domain::time_entry::TimeEntry::new(
                date(2026, 2, 1),
                habits_domain::time_entry::TimeCategory::Wasted,
                "Лента",
                habits_domain::values::Minutes::new(31).unwrap(),
                "",
                Utc::now(),
            )
            .unwrap()
        }]);
        context.time.useful_minutes = 29;
        context.time.total_minutes = 60;
        context.time.entries = 2;
        assert!(!codes(&recommendations(&context)).contains(&RecommendationCode::HighWastedTime));
        context.time.total_minutes = 300;
        context.time.wasted_minutes = 180;
        assert!(codes(&recommendations(&context)).contains(&RecommendationCode::HighWastedTime));
    }
}
