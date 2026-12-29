//! Sleep aggregates, including circular statistics for bedtime consistency.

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
    }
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
}
