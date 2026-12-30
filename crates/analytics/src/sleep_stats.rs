//! Sleep aggregates, including circular statistics for bedtime consistency.

use std::collections::BTreeMap;

use chrono::{Days, NaiveDate};
use habits_domain::sleep::{SleepKind, SleepRecord};
use serde::{Deserialize, Serialize};

use crate::stats::{circular_mean_minutes, circular_stddev_minutes, mean, median, sample_stddev};

const MINUTES_PER_DAY: f64 = 1440.0;
/// At least three nights are required before circular spread / consistency is
/// reported. One night trivially has zero spread and must not claim 100/100.
pub const MIN_NIGHTS_FOR_REGULARITY: usize = 3;
/// Maximum circular spread shown for an effectively uniform distribution.
const MAX_CIRCULAR_STD_MINUTES: f64 = MINUTES_PER_DAY / 2.0;

/// One calendar night aggregated over all `SleepKind::Night` slots of that date.
#[derive(Debug, Clone, PartialEq)]
pub struct NightSummary {
    pub date: NaiveDate,
    pub time_in_bed_minutes: u32,
    pub actual_sleep_minutes: u32,
    pub latency_minutes: u32,
    pub awakenings: u32,
    pub quality: f64,
    pub efficiency_percent: f64,
    pub bedtime_minutes: u32,
    pub wake_minutes: u32,
}

/// Aggregates all `Night` records by calendar date and computes one entry per
/// night. Slots of the same date are parts of one night (e.g. split sleep).
#[must_use]
pub fn night_summaries(records: &[SleepRecord]) -> Vec<NightSummary> {
    let mut grouped: BTreeMap<NaiveDate, Vec<&SleepRecord>> = BTreeMap::new();
    for record in records
        .iter()
        .filter(|record| record.kind == SleepKind::Night)
    {
        grouped.entry(record.date).or_default().push(record);
    }
    grouped
        .into_iter()
        .map(|(date, mut slots)| {
            slots.sort_by_key(|record| (record.slot, record.bedtime));
            let time_in_bed: u32 = slots.iter().fold(0_u32, |sum, record| {
                sum.saturating_add(record.duration_minutes())
            });
            let actual: u32 = slots.iter().fold(0_u32, |sum, record| {
                sum.saturating_add(record.actual_sleep_minutes())
            });
            let latency: u32 = slots.iter().fold(0_u32, |sum, record| {
                sum.saturating_add(u32::from(record.latency_minutes))
            });
            let awakenings: u32 = slots.iter().fold(0_u32, |sum, record| {
                sum.saturating_add(u32::from(record.awakenings))
            });
            let quality = mean(
                &slots
                    .iter()
                    .map(|record| f64::from(record.quality.value()))
                    .collect::<Vec<_>>(),
            )
            .unwrap_or(0.0);
            let efficiency = if time_in_bed == 0 {
                0.0
            } else {
                f64::from(actual) / f64::from(time_in_bed) * 100.0
            };
            let earliest = slots
                .iter()
                .min_by_key(|record| record.bedtime)
                .map_or(slots[0], |record| *record);
            let latest = slots
                .iter()
                .max_by_key(|record| record.wake_time)
                .map_or(slots[0], |record| *record);
            NightSummary {
                date,
                time_in_bed_minutes: time_in_bed,
                actual_sleep_minutes: actual,
                latency_minutes: latency,
                awakenings,
                quality,
                efficiency_percent: efficiency,
                bedtime_minutes: earliest.bedtime_minutes(),
                wake_minutes: latest.wake_minutes(),
            }
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SleepStats {
    /// Number of distinct nights (dates) with at least one night record.
    pub nights: u32,
    /// Number of nap records.
    pub naps: u32,
    /// Average actual sleep per night (time in bed minus latency/awakenings).
    pub average_duration_minutes: Option<f64>,
    /// Median actual sleep per night.
    pub median_duration_minutes: Option<f64>,
    /// Average time in bed per night.
    #[serde(default)]
    pub average_time_in_bed_minutes: Option<f64>,
    pub average_quality: Option<f64>,
    /// Circular mean of bedtimes (minutes since midnight), `None` when undefined.
    pub bedtime_mean_minutes: Option<f64>,
    /// Circular standard deviation of bedtimes, in minutes.
    pub bedtime_stddev_minutes: Option<f64>,
    pub wake_mean_minutes: Option<f64>,
    pub wake_stddev_minutes: Option<f64>,
    /// `0..=100`: higher when bed and wake times are stable. Requires at least
    /// `MIN_NIGHTS_FOR_REGULARITY` nights.
    pub consistency_score: Option<f64>,
    /// Same as `average_duration_minutes`; kept for API compatibility.
    #[serde(default)]
    pub average_actual_duration_minutes: Option<f64>,
    /// Average per-night sleep efficiency (`actual / time in bed * 100`).
    #[serde(default)]
    pub average_efficiency_percent: Option<f64>,
    /// Average total time to fall asleep per night (zero values included).
    #[serde(default)]
    pub average_latency_minutes: Option<f64>,
    /// Total recorded awakenings over all nights.
    #[serde(default)]
    pub total_awakenings: u32,
}

/// Aggregates night records, grouping slots by date. Naps are counted but
/// excluded from averages.
#[must_use]
pub fn sleep_stats(records: &[SleepRecord]) -> SleepStats {
    let nights = night_summaries(records);
    let naps = records
        .iter()
        .filter(|record| record.kind == SleepKind::Nap)
        .count();
    let actual: Vec<f64> = nights
        .iter()
        .map(|night| f64::from(night.actual_sleep_minutes))
        .collect();
    let in_bed: Vec<f64> = nights
        .iter()
        .map(|night| f64::from(night.time_in_bed_minutes))
        .collect();
    let qualities: Vec<f64> = nights.iter().map(|night| night.quality).collect();
    let efficiencies: Vec<f64> = nights
        .iter()
        .map(|night| night.efficiency_percent)
        .collect();
    let latencies: Vec<f64> = nights
        .iter()
        .map(|night| f64::from(night.latency_minutes))
        .collect();
    let bedtimes: Vec<u32> = nights.iter().map(|night| night.bedtime_minutes).collect();
    let wakes: Vec<u32> = nights.iter().map(|night| night.wake_minutes).collect();

    let (bedtime_mean, bedtime_std, wake_mean, wake_std, consistency) =
        if nights.len() >= MIN_NIGHTS_FOR_REGULARITY {
            let bed_std = spread_or_max(&bedtimes);
            let wake_std = spread_or_max(&wakes);
            let consistency = mean(&[bed_std, wake_std])
                .map(|average| (100.0 * (-(average * 2.0) / 180.0).exp()).clamp(0.0, 100.0));
            (
                circular_mean_minutes(&bedtimes, MINUTES_PER_DAY),
                Some(bed_std),
                circular_mean_minutes(&wakes, MINUTES_PER_DAY),
                Some(wake_std),
                consistency,
            )
        } else {
            (None, None, None, None, None)
        };

    SleepStats {
        nights: u32::try_from(nights.len()).unwrap_or(u32::MAX),
        naps: u32::try_from(naps).unwrap_or(u32::MAX),
        average_duration_minutes: mean(&actual),
        median_duration_minutes: median(&actual),
        average_time_in_bed_minutes: mean(&in_bed),
        average_quality: mean(&qualities),
        bedtime_mean_minutes: bedtime_mean,
        bedtime_stddev_minutes: bedtime_std,
        wake_mean_minutes: wake_mean,
        wake_stddev_minutes: wake_std,
        consistency_score: consistency,
        average_actual_duration_minutes: mean(&actual),
        average_efficiency_percent: mean(&efficiencies),
        average_latency_minutes: mean(&latencies),
        total_awakenings: nights
            .iter()
            .fold(0_u32, |sum, night| sum.saturating_add(night.awakenings)),
    }
}

/// Circular std or the maximum representable spread when the resultant is
/// effectively zero (maximally irregular, not "no data").
fn spread_or_max(minutes: &[u32]) -> f64 {
    circular_stddev_minutes(minutes, MINUTES_PER_DAY).unwrap_or(MAX_CIRCULAR_STD_MINUTES)
}

/// Rolling sleep balance over recorded nights in the last `days` days ending
/// at `end`: `positive` means debt (slept less than the goal), `negative`
/// means surplus. Missing nights are NOT treated as zero sleep.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SleepDebtReport {
    pub debt_minutes: i64,
    pub recorded_nights: u32,
    pub window_days: u32,
}

impl SleepDebtReport {
    /// Fraction of calendar days in the window that have a night record.
    #[must_use]
    pub fn coverage_percent(self) -> f64 {
        if self.window_days == 0 {
            0.0
        } else {
            f64::from(self.recorded_nights) / f64::from(self.window_days) * 100.0
        }
    }
}

/// Detailed sleep-debt report: debt is summed only over nights that actually
/// have a record, using actual sleep minutes (not time in bed).
#[must_use]
pub fn rolling_sleep_debt_report(
    records: &[SleepRecord],
    end: NaiveDate,
    days: u32,
    goal_minutes: u32,
) -> Option<SleepDebtReport> {
    let days = days.clamp(1, 365);
    let start = end.checked_sub_days(Days::new(u64::from(days.saturating_sub(1))))?;
    let nights: Vec<NightSummary> = night_summaries(records)
        .into_iter()
        .filter(|night| night.date >= start && night.date <= end)
        .collect();
    if nights.is_empty() {
        return None;
    }
    let debt: i64 = nights
        .iter()
        .map(|night| i64::from(goal_minutes) - i64::from(night.actual_sleep_minutes))
        .sum();
    Some(SleepDebtReport {
        debt_minutes: debt,
        recorded_nights: u32::try_from(nights.len()).unwrap_or(u32::MAX),
        window_days: days,
    })
}

/// Convenience wrapper around [`rolling_sleep_debt_report`] returning only the
/// signed debt in minutes. Missing nights are omitted, not counted as zero.
#[must_use]
pub fn rolling_sleep_debt(
    records: &[SleepRecord],
    end: NaiveDate,
    days: u32,
    goal_minutes: u32,
) -> Option<i64> {
    rolling_sleep_debt_report(records, end, days, goal_minutes).map(|report| report.debt_minutes)
}

/// Human wording for regularity instead of a bare standard deviation:
/// "Обычно ± 40 мин" is easier to interpret than "σ = 40".
#[must_use]
pub fn regularity_phrase(stddev_minutes: f64) -> String {
    if !stddev_minutes.is_finite() {
        return "Нет данных".to_owned();
    }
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
/// minutes per `days_per_step` days.
#[must_use]
pub fn gradual_shift_plan(
    current_bed_minutes: u32,
    target_bed_minutes: u32,
    step_minutes: u32,
    days_per_step: u32,
) -> Vec<(u32, u32)> {
    let step = i64::from(step_minutes.max(1));
    let interval = days_per_step.max(1);
    let target = i64::from(target_bed_minutes).rem_euclid(1440);
    let mut current = i64::from(current_bed_minutes).rem_euclid(1440);
    let mut plan = Vec::new();
    let mut day = 0_u32;
    let mut guard = 0_u32;
    while current != target && guard < 2880 {
        guard = guard.saturating_add(1);
        let diff = target - current;
        let circular = if diff > 720 {
            diff - 1440
        } else if diff < -720 {
            diff + 1440
        } else {
            diff
        };
        let move_by = if circular.abs() < step {
            circular
        } else if circular > 0 {
            step
        } else {
            -step
        };
        current = (current + move_by).rem_euclid(1440);
        day = day.saturating_add(interval);
        plan.push((day, current as u32));
    }
    plan
}

/// Sample standard deviation of per-night actual sleep durations.
#[must_use]
pub fn duration_variability(records: &[SleepRecord]) -> Option<f64> {
    let durations: Vec<f64> = night_summaries(records)
        .into_iter()
        .map(|night| f64::from(night.actual_sleep_minutes))
        .collect();
    sample_stddev(&durations)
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

    fn night_with_latency(day: u32, latency: u16) -> SleepRecord {
        let mut record = record(day, 23, 7, SleepKind::Night);
        record.set_context(latency, 0, 0, &[]).unwrap();
        record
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
            record(4, 23, 7, SleepKind::Night),
        ])
        .consistency_score
        .unwrap();
        let irregular = sleep_stats(&[
            record(2, 21, 5, SleepKind::Night),
            record(3, 23, 11, SleepKind::Night),
            record(4, 23, 11, SleepKind::Night),
        ])
        .consistency_score
        .unwrap();
        assert!(irregular < stable);
    }

    #[test]
    fn single_and_two_nights_do_not_claim_consistency() {
        let one = sleep_stats(&[record(2, 23, 7, SleepKind::Night)]);
        assert!(one.bedtime_stddev_minutes.is_none());
        assert!(one.consistency_score.is_none());
        let two = sleep_stats(&[
            record(2, 23, 7, SleepKind::Night),
            record(3, 23, 7, SleepKind::Night),
        ]);
        assert!(two.consistency_score.is_none());
    }

    #[test]
    fn uniform_bedtimes_are_maximally_irregular_not_missing() {
        let tz = offset(3);
        let records: Vec<SleepRecord> = (0..4)
            .map(|index| {
                let bed_hour = index * 6;
                let day = NaiveDate::from_ymd_opt(2026, 2, 2 + index).unwrap();
                let bed = tz.with_ymd_and_hms(2026, 2, 1, bed_hour, 0, 0).unwrap();
                let wake = bed + chrono::Duration::hours(6);
                SleepRecord::new(
                    day,
                    SleepKind::Night,
                    bed,
                    wake,
                    Rating::new(4).unwrap(),
                    "",
                )
                .unwrap()
            })
            .collect();
        let stats = sleep_stats(&records);
        assert_eq!(stats.nights, 4);
        assert!(stats.bedtime_mean_minutes.is_none());
        assert!(stats.bedtime_stddev_minutes.unwrap() > 300.0);
        assert!(stats.consistency_score.unwrap() < 1.0);
    }

    #[test]
    fn slots_of_same_date_are_one_night() {
        let tz = offset(3);
        let mut first = SleepRecord::new(
            NaiveDate::from_ymd_opt(2026, 2, 2).unwrap(),
            SleepKind::Night,
            tz.with_ymd_and_hms(2026, 2, 1, 23, 0, 0).unwrap(),
            tz.with_ymd_and_hms(2026, 2, 2, 2, 0, 0).unwrap(),
            Rating::new(4).unwrap(),
            "",
        )
        .unwrap();
        first.slot = 0;
        let mut second = SleepRecord::new(
            NaiveDate::from_ymd_opt(2026, 2, 2).unwrap(),
            SleepKind::Night,
            tz.with_ymd_and_hms(2026, 2, 2, 2, 0, 0).unwrap(),
            tz.with_ymd_and_hms(2026, 2, 2, 7, 0, 0).unwrap(),
            Rating::new(4).unwrap(),
            "",
        )
        .unwrap();
        second.slot = 1;
        let stats = sleep_stats(&[first, second]);
        assert_eq!(stats.nights, 1);
        assert!((stats.average_duration_minutes.unwrap() - 480.0).abs() < 1e-9);
        assert!((stats.average_time_in_bed_minutes.unwrap() - 480.0).abs() < 1e-9);
    }

    #[test]
    fn latency_includes_zero_values() {
        let records = vec![night_with_latency(2, 0), night_with_latency(3, 60)];
        let stats = sleep_stats(&records);
        assert!((stats.average_latency_minutes.unwrap() - 30.0).abs() < 1e-9);
        let zero = sleep_stats(&[night_with_latency(2, 0)]);
        assert_eq!(zero.average_latency_minutes, Some(0.0));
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
        assert!((stats.average_duration_minutes.unwrap() - 430.0).abs() < 1e-9);
        assert!(stats.average_efficiency_percent.unwrap() < 100.0);
        assert!((stats.average_latency_minutes.unwrap() - 20.0).abs() < 1e-9);
        assert_eq!(stats.total_awakenings, 1);
    }

    #[test]
    fn rolling_debt_only_charges_recorded_nights_and_uses_actual_sleep() {
        let records = vec![
            record(2, 23, 7, SleepKind::Night),
            record(3, 23, 7, SleepKind::Night),
        ];
        let end = NaiveDate::from_ymd_opt(2026, 2, 3).unwrap();
        // 2 recorded nights of 8h, goal 9h -> 2h debt; missing 12 nights are gaps.
        let report = rolling_sleep_debt_report(&records, end, 14, 9 * 60).unwrap();
        assert_eq!(report.debt_minutes, 2 * 60);
        assert_eq!(report.recorded_nights, 2);
        assert_eq!(report.window_days, 14);
        // Goal 7h -> 2h surplus (negative debt).
        let surplus = rolling_sleep_debt(&records, end, 14, 7 * 60).unwrap();
        assert_eq!(surplus, -2 * 60);
        assert!(rolling_sleep_debt(&[], end, 14, 480).is_none());

        let mut short = record(2, 23, 7, SleepKind::Night);
        short.set_context(60, 0, 0, &[]).unwrap();
        let debt = rolling_sleep_debt(
            &[short],
            NaiveDate::from_ymd_opt(2026, 2, 2).unwrap(),
            1,
            8 * 60,
        )
        .unwrap();
        // 8h in bed, latency 1h -> actual 7h -> 1h debt.
        assert_eq!(debt, 60);
    }

    #[test]
    fn regularity_phrase_and_shift_plan_are_human_friendly() {
        assert!(regularity_phrase(10.0).starts_with("Очень стабильно"));
        assert!(regularity_phrase(40.0).starts_with("Обычно"));
        assert!(regularity_phrase(120.0).starts_with("Нерегулярно"));
        let plan = gradual_shift_plan(23 * 60, 22 * 60, 15, 3);
        assert_eq!(plan.len(), 4);
        assert_eq!(plan.last().unwrap().1, 22 * 60);
        assert_eq!(plan[0].0, 3);
        let later = gradual_shift_plan(23 * 60 + 30, 30, 30, 1);
        assert_eq!(later.len(), 2);
        assert_eq!(later.last().unwrap().1, 30);
        let long = gradual_shift_plan(0, 12 * 60, 5, 1);
        assert_eq!(long.last().unwrap().1, 12 * 60);
        assert_eq!(long.len(), 144);
    }
}
