//! Distribution of tracked time across useful / neutral / wasted categories.

use habits_domain::time_entry::{TimeCategory, TimeEntry};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TimeDistribution {
    pub useful_minutes: u32,
    pub neutral_minutes: u32,
    pub wasted_minutes: u32,
    pub total_minutes: u32,
    pub entries: u32,
}

impl TimeDistribution {
    #[must_use]
    pub fn useful_ratio(self) -> f64 {
        self.ratio(self.useful_minutes)
    }

    #[must_use]
    pub fn wasted_ratio(self) -> f64 {
        self.ratio(self.wasted_minutes)
    }

    /// Useful plus half of neutral time: how much of the day moved things forward.
    #[must_use]
    pub fn focus_ratio(self) -> f64 {
        #[allow(clippy::cast_precision_loss)]
        let focus = f64::from(self.useful_minutes) + 0.5 * f64::from(self.neutral_minutes);
        if self.total_minutes == 0 {
            0.0
        } else {
            (focus / f64::from(self.total_minutes)).clamp(0.0, 1.0)
        }
    }

    fn ratio(self, part: u32) -> f64 {
        if self.total_minutes == 0 {
            0.0
        } else {
            f64::from(part) / f64::from(self.total_minutes)
        }
    }
}

#[must_use]
pub fn time_distribution(entries: &[TimeEntry]) -> TimeDistribution {
    let mut distribution = TimeDistribution::default();
    for entry in entries {
        let minutes = entry.minutes.value();
        distribution.total_minutes = distribution.total_minutes.saturating_add(minutes);
        distribution.entries = distribution.entries.saturating_add(1);
        match entry.category {
            TimeCategory::Useful => {
                distribution.useful_minutes = distribution.useful_minutes.saturating_add(minutes);
            }
            TimeCategory::Neutral => {
                distribution.neutral_minutes = distribution.neutral_minutes.saturating_add(minutes);
            }
            TimeCategory::Wasted => {
                distribution.wasted_minutes = distribution.wasted_minutes.saturating_add(minutes);
            }
        }
    }
    distribution.total_minutes = distribution.total_minutes.max(
        distribution
            .useful_minutes
            .saturating_add(distribution.neutral_minutes)
            .saturating_add(distribution.wasted_minutes),
    );
    distribution
}

#[cfg(test)]
mod tests {
    use chrono::{NaiveDate, Utc};
    use habits_domain::time_entry::TimeEntry;
    use habits_domain::values::Minutes;

    use super::*;

    fn entry(category: TimeCategory, minutes: u32) -> TimeEntry {
        TimeEntry::new(
            NaiveDate::from_ymd_opt(2026, 2, 1).unwrap(),
            category,
            "activity",
            Minutes::new(minutes).unwrap(),
            "",
            Utc::now(),
        )
        .unwrap()
    }

    #[test]
    fn sums_by_category() {
        let entries = [
            entry(TimeCategory::Useful, 60),
            entry(TimeCategory::Useful, 30),
            entry(TimeCategory::Neutral, 10),
            entry(TimeCategory::Wasted, 20),
        ];
        let dist = time_distribution(&entries);
        assert_eq!(dist.useful_minutes, 90);
        assert_eq!(dist.neutral_minutes, 10);
        assert_eq!(dist.wasted_minutes, 20);
        assert_eq!(dist.total_minutes, 120);
        assert_eq!(dist.entries, 4);
        assert!((dist.useful_ratio() - 0.75).abs() < 1e-9);
        assert!((dist.focus_ratio() - (90.0 + 5.0) / 120.0).abs() < 1e-9);
    }

    #[test]
    fn empty_input_has_zero_ratios() {
        let dist = time_distribution(&[]);
        assert_eq!(dist.total_minutes, 0);
        assert!((dist.useful_ratio()).abs() < f64::EPSILON);
        assert!((dist.focus_ratio()).abs() < f64::EPSILON);
    }
}
