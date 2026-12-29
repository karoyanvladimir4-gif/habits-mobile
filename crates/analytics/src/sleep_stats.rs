//! Sleep aggregates, including circular statistics for bedtime consistency.

use chrono::{Days, NaiveDate};
use habits_domain::sleep::{SleepKind, SleepRecord};
use serde::{Deserialize, Serialize};

use crate::stats::{circular_mean_minutes, circular_stddev_minutes, mean, median, stddev};

const MINUTES_PER_DAY: f64 = 1440.0;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SleepStats {
    pub nights: u32,
    pub naps: u32,
    pub average_duration_minutes: Option<f64>,
    pub median_duration_minutes: Option<f64>,
    pub average_quality: Option<f64>,
    /// Circular mean of bedtimes (minutes since midnight).
    pub bedtime_mean_minutes: Option<f64>,
    /// Circular standard deviation of bedtimes, in minutes.
    pub bedtime_stddev_minutes: Option<f64>,
    pub wake_mean_minutes: Option<f64>,
    pub wake_stddev_minutes: Option<f64>,
    /// `0..=100`: higher when bed and wake times are stable.
    pub consistency_score: Option<f64>,
    /// Time actually asleep (duration minus latency and awakenings).
    #[serde(default)]
    pub average_actual_duration_minutes: Option<f64>,
    /// Average sleep efficiency (`actual / time in bed * 100`).
    #[serde(default)]
    pub average_efficiency_percent: Option<f64>,
    /// Average time to fall asleep, in minutes.
    #[serde(default)]
    pub average_latency_minutes: Option<f64>,
    /// Total recorded awakenings over all nights.
    #[serde(default)]
    pub total_awakenings: u32,
}

/// Aggregates night records. Naps are counted but excluded from averages.
#[must_use]
pub fn sleep_stats(records: &[SleepRecord]) -> SleepStats {
    let nights: Vec<&SleepRecord> = records
        .iter()
        .filter(|record| record.kind == SleepKind::Night)
        .collect();
    let naps = records
        .iter()
        .filter(|record| record.kind == SleepKind::Nap)
        .count();

    let durations: Vec<f64> = nights
        .iter()
        .map(|record| f64::from(record.duration_minutes()))
        .collect();
    let qualities: Vec<f64> = nights
        .iter()
        .map(|record| f64::from(record.quality.value()))
        .collect();
    let bedtimes: Vec<u32> = nights
        .iter()
        .map(|record| record.bedtime_minutes())
        .collect();
    let wakes: Vec<u32> = nights.iter().map(|record| record.wake_minutes()).collect();

    let bedtime_mean = circular_mean_minutes(&bedtimes, MINUTES_PER_DAY);
    let bedtime_std = circular_stddev_minutes(&bedtimes, MINUTES_PER_DAY);
    let wake_mean = circular_mean_minutes(&wakes, MINUTES_PER_DAY);
    let wake_std = circular_stddev_minutes(&wakes, MINUTES_PER_DAY);

    // Exponential penalty: 30+30 min of variation keeps ~72 points, 2+2 hours
    // falls to ~26 points.
    let consistency = match (bedtime_std, wake_std) {
        (Some(bed), Some(wake)) => Some((100.0 * (-(bed + wake) / 180.0).exp()).clamp(0.0, 100.0)),
        _ => None,
    };

    let actual: Vec<f64> = nights
        .iter()
        .map(|record| f64::from(record.actual_sleep_minutes()))
        .collect();
    let efficiency: Vec<f64> = nights
        .iter()
        .map(|record| record.efficiency_percent())
        .collect();
    let latency: Vec<f64> = nights
        .iter()
        .filter(|record| record.latency_minutes > 0)
        .map(|record| f64::from(record.latency_minutes))
        .collect();

    SleepStats {
        nights: u32::try_from(nights.len()).unwrap_or(u32::MAX),
        naps: u32::try_from(naps).unwrap_or(u32::MAX),
        average_duration_minutes: mean(&durations),
        median_duration_minutes: median(&durations),
        average_quality: mean(&qualities),
        bedtime_mean_minutes: bedtime_mean,
        bedtime_stddev_minutes: bedtime_std,
        wake_mean_minutes: wake_mean,
        wake_stddev_minutes: wake_std,
        consistency_score: consistency,
        average_actual_duration_minutes: mean(&actual),
        average_efficiency_percent: mean(&efficiency),
        average_latency_minutes: mean(&latency),
        total_awakenings: nights
            .iter()
            .map(|record| u32::from(record.awakenings))
            .sum(),
    }
}

/// Rolling sleep balance over the last `days` days ending at `end`:
/// `positive` means debt (slept less than the goal), `negative` means surplus.
/// Returns `None` when there are no night records in the window.
#[must_use]
pub fn rolling_sleep_debt(
    records: &[SleepRecord],
    end: NaiveDate,
    days: u32,
    goal_minutes: u32,
) -> Option<i64> {
    let days = days.clamp(1, 365);
    let start = end.checked_sub_days(Days::new(u64::from(days.saturating_sub(1))))?;
    let nights: Vec<&SleepRecord> = records
        .iter()
        .filter(|record| {
            record.kind == SleepKind::Night && record.date >= start && record.date <= end
        })
        .collect();
    if nights.is_empty() {
        return None;
    }
    let slept: i64 = nights
        .iter()
        .map(|record| i64::from(record.duration_minutes()))
        .sum();
    let goal = i64::from(goal_minutes) * i64::from(days);
    Some(goal - slept)
}

/// Human wording for regularity instead of a bare standard deviation:
/// "Обычно ± 40 мин" is easier to interpret than "σ = 40".
#[must_use]
pub fn regularity_phrase(stddev_minutes: f64) -> String {
    let rounded = stddev_minutes.round().max(0.0) as u32;
    let prefix = if rounded <= 15 {
        "Очень стабильно"
    } else if rounded <= 45 {
        "Обычно"
    } else if rounded <= 90 {
        "Заметный разброс"
    } else {
        "Нерегулярно"
    };
    format!("{prefix} ± {rounded} мин")
}

/// Suggest a gentle schedule shift: move bedtime/wake by at most `step`
/// minutes per few days. `current_gap_minutes` is how far the desired time is.
#[must_use]
pub fn gradual_shift_plan(
    current_bed_minutes: u32,
    target_bed_minutes: u32,
    step_minutes: u32,
    days_per_step: u32,
) -> Vec<(u32, u32)> {
    let step = step_minutes.max(5);
    let interval = days_per_step.max(1);
    let mut plan = Vec::new();
    let mut day = 0_u32;
    let mut current = current_bed_minutes;
    while current != target_bed_minutes && plan.len() < 60 {
        let diff = i64::from(target_bed_minutes) - i64::from(current);
        // Compare on a 24h circle to pick the shortest direction.
        let circular = if diff > 720 {
            diff - 1440
        } else if diff < -720 {
            diff + 1440
        } else {
            diff
        };
        let move_by = if circular.abs() < i64::from(step) {
            circular
        } else if circular > 0 {
            i64::from(step)
        } else {
            -i64::from(step)
        };
        current = (i64::from(current) + move_by).rem_euclid(1440) as u32;
        day = day.saturating_add(interval);
        plan.push((day, current));
    }
    plan
}

/// Standard deviation of sleep durations, a simple regularity indicator.
#[must_use]
pub fn duration_variability(records: &[SleepRecord]) -> Option<f64> {
    let durations: Vec<f64> = records
        .iter()
        .filter(|record| record.kind == SleepKind::Night)
        .map(|record| f64::from(record.duration_minutes()))
        .collect();
    stddev(&durations)
}

#[cfg(test)]
mod tests {
    use chrono::{FixedOffset, NaiveDate, TimeZone};
    use habits_domain::values::Rating;

    use super::*;

    fn offset(hours: i32) -> FixedOffset {
        FixedOffset::east_opt(hours * 3600).unwrap()
    }

    fn record(day: u32, bed_h: u32, wake_h: u32, kind: SleepKind) -> SleepRecord {
        let date = NaiveDate::from_ymd_opt(2026, 2, day).unwrap();
        let (bed_day, wake_day, bed_hour) = match kind {
            SleepKind::Night => (day - 1, day, bed_h),
            SleepKind::Nap => (day, day, bed_h),
        };
        let bedtime = offset(3)
            .with_ymd_and_hms(2026, 2, bed_day, bed_hour, 0, 0)
            .unwrap();
        let wake = offset(3)
            .with_ymd_and_hms(2026, 2, wake_day, wake_h, 0, 0)
            .unwrap();
        SleepRecord::new(date, kind, bedtime, wake, Rating::new(4).unwrap(), "").unwrap()
    }

    #[test]
    fn averages_only_nights() {
        let records = vec![
            record(2, 23, 7, SleepKind::Night),
            record(3, 23, 7, SleepKind::Night),
            record(3, 14, 15, SleepKind::Nap),
        ];
        let stats = sleep_stats(&records);
        assert_eq!(stats.nights, 2);
        assert_eq!(stats.naps, 1);
        assert!((stats.average_duration_minutes.unwrap() - 8.0 * 60.0).abs() < 1e-9);
        assert!((stats.average_quality.unwrap() - 4.0).abs() < 1e-9);
    }

    #[test]
    fn stable_sleep_has_high_consistency() {
        let records = vec![
            record(2, 23, 7, SleepKind::Night),
            record(3, 23, 7, SleepKind::Night),
            record(4, 23, 7, SleepKind::Night),
        ];
        let stats = sleep_stats(&records);
        assert!(stats.consistency_score.unwrap() > 95.0);
    }

    #[test]
    fn irregular_sleep_has_lower_consistency() {
        let stable = sleep_stats(&[
            record(2, 23, 7, SleepKind::Night),
            record(3, 23, 7, SleepKind::Night),
        ])
        .consistency_score
        .unwrap();
        let irregular = sleep_stats(&[
            record(2, 21, 5, SleepKind::Night),
            record(3, 23, 11, SleepKind::Night),
        ])
        .consistency_score
        .unwrap();
        assert!(irregular < stable);
    }

    #[test]
    fn empty_input_yields_no_averages() {
        let stats = sleep_stats(&[]);
        assert_eq!(stats.nights, 0);
        assert!(stats.average_duration_minutes.is_none());
        assert!(stats.consistency_score.is_none());
    }

    #[test]
    fn extended_stats_include_actual_sleep_efficiency_and_latency() {
        let mut night = record(2, 23, 7, SleepKind::Night);
        night.set_context(20, 1, 30, &["кофе".into()]).unwrap();
        let stats = sleep_stats(&[night]);
        assert!((stats.average_actual_duration_minutes.unwrap() - (480.0 - 50.0)).abs() < 1e-9);
        assert!(stats.average_efficiency_percent.unwrap() < 100.0);
        assert!((stats.average_latency_minutes.unwrap() - 20.0).abs() < 1e-9);
        assert_eq!(stats.total_awakenings, 1);
    }

    #[test]
    fn rolling_debt_uses_the_requested_window_and_handles_empty_days() {
        let records = vec![
            record(2, 23, 7, SleepKind::Night),
            record(3, 23, 7, SleepKind::Night),
        ];
        // Two nights of 8h with a 9h goal over 14 days = 14*9 - 16 = 110h debt.
        let debt = rolling_sleep_debt(
            &records,
            NaiveDate::from_ymd_opt(2026, 2, 3).unwrap(),
            14,
            9 * 60,
        )
        .unwrap();
        assert_eq!(debt, 110 * 60);
        let smaller_goal = rolling_sleep_debt(
            &records,
            NaiveDate::from_ymd_opt(2026, 2, 3).unwrap(),
            14,
            7 * 60,
        )
        .unwrap();
        // 14*7h goal - 16h slept = 82h debt (missing nights count as gaps).
        assert_eq!(smaller_goal, 82 * 60);
        assert!(
            rolling_sleep_debt(&[], NaiveDate::from_ymd_opt(2026, 2, 3).unwrap(), 14, 480)
                .is_none()
        );
    }

    #[test]
    fn regularity_phrase_and_shift_plan_are_human_friendly() {
        assert!(regularity_phrase(10.0).starts_with("Очень стабильно"));
        assert!(regularity_phrase(40.0).starts_with("Обычно"));
        assert!(regularity_phrase(120.0).starts_with("Нерегулярно"));
        // Moving bedtime 60 minutes earlier in 15-minute steps takes four steps.
        let plan = gradual_shift_plan(23 * 60, 22 * 60, 15, 3);
        assert_eq!(plan.len(), 4);
        assert_eq!(plan.last().unwrap().1, 22 * 60);
        assert_eq!(plan[0].0, 3);
        // Crossing midnight chooses the short direction.
        let later = gradual_shift_plan(23 * 60 + 30, 30, 30, 1);
        assert_eq!(later.len(), 2);
        assert_eq!(later.last().unwrap().1, 30);
    }
}
