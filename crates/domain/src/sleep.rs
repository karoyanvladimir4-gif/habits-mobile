use chrono::{DateTime, FixedOffset, NaiveDate, Timelike as _, Utc};
use serde::{Deserialize, Serialize};

use crate::error::DomainError;
use crate::ids::SleepRecordId;
use crate::values::{Rating, optional_text};

/// Night sleep is the primary record of a day; naps are tracked separately.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SleepKind {
    Night,
    Nap,
}

impl SleepKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Night => "night",
            Self::Nap => "nap",
        }
    }

    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "night" => Some(Self::Night),
            "nap" => Some(Self::Nap),
            _ => None,
        }
    }
}

/// A sleep window with an explicit local date label.
///
/// Instants keep their UTC offset, so the record remains correct across
/// daylight-saving changes and when the device timezone changes later.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SleepRecord {
    pub id: SleepRecordId,
    /// User-facing sleep date (normally the wake-up date).
    pub date: NaiveDate,
    pub kind: SleepKind,
    pub bedtime: DateTime<FixedOffset>,
    pub wake_time: DateTime<FixedOffset>,
    pub quality: Rating,
    pub note: String,
    /// Period index within the day for the same kind (`0` = first period).
    /// Used when several sleep periods per day are enabled.
    #[serde(default)]
    pub slot: u32,
    /// Rough time it took to fall asleep after going to bed, in minutes.
    #[serde(default)]
    pub latency_minutes: u16,
    /// Number of night awakenings.
    #[serde(default)]
    pub awakenings: u16,
    /// Total minutes awake during the night.
    #[serde(default)]
    pub awakening_minutes: u16,
    /// Free-form factors: coffee, screen, sport, stress, late meal.
    #[serde(default)]
    pub factors: Vec<String>,
    /// Last modification instant.
    #[serde(default)]
    pub updated_at: Option<DateTime<Utc>>,
}

impl SleepRecord {
    pub fn new(
        date: NaiveDate,
        kind: SleepKind,
        bedtime: DateTime<FixedOffset>,
        wake_time: DateTime<FixedOffset>,
        quality: Rating,
        note: &str,
    ) -> Result<Self, DomainError> {
        let duration = wake_time.with_timezone(&Utc) - bedtime.with_timezone(&Utc);
        if duration <= chrono::TimeDelta::zero() {
            return Err(DomainError::InvalidSleepWindow);
        }
        if duration > chrono::TimeDelta::hours(24) {
            return Err(DomainError::InvalidSleepDuration);
        }
        Ok(Self {
            id: SleepRecordId::new(),
            date,
            kind,
            bedtime,
            wake_time,
            quality,
            note: optional_text(note, "note", 2_000)?,
            slot: 0,
            latency_minutes: 0,
            awakenings: 0,
            awakening_minutes: 0,
            factors: Vec::new(),
            updated_at: Some(Utc::now()),
        })
    }

    /// Sets the period index (builder style) used for extra naps / periods.
    #[must_use]
    pub const fn with_slot(mut self, slot: u32) -> Self {
        self.slot = slot;
        self
    }

    /// Applies the extended sleep context (latency, awakenings, factors).
    pub fn set_context(
        &mut self,
        latency_minutes: u16,
        awakenings: u16,
        awakening_minutes: u16,
        factors: &[String],
    ) -> Result<(), DomainError> {
        if latency_minutes > 600 || awakenings > 50 || awakening_minutes > 1_440 {
            return Err(DomainError::InvalidSetting(
                "засыпание до 600 мин, пробуждения до 50, бодрствование до 1440 мин".into(),
            ));
        }
        if u32::from(latency_minutes).saturating_add(u32::from(awakening_minutes))
            > self.duration_minutes()
        {
            return Err(DomainError::InvalidSetting(
                "засыпание и бодрствование не могут превышать время в постели".into(),
            ));
        }
        let mut clean: Vec<String> = Vec::new();
        for factor in factors {
            let factor = factor.trim();
            if factor.is_empty() {
                continue;
            }
            if factor.chars().count() > 40 {
                return Err(DomainError::TextTooLong {
                    field: "sleep factor",
                    max: 40,
                });
            }
            if !clean
                .iter()
                .any(|item| item.to_lowercase() == factor.to_lowercase())
            {
                clean.push(factor.to_owned());
            }
        }
        if clean.len() > 10 {
            return Err(DomainError::TooManyItems {
                field: "sleep factors",
                max: 10,
            });
        }
        self.latency_minutes = latency_minutes;
        self.awakenings = awakenings;
        self.awakening_minutes = awakening_minutes;
        self.factors = clean;
        self.updated_at = Some(Utc::now());
        Ok(())
    }

    /// Time actually asleep: time in bed minus sleep latency and awake time.
    #[must_use]
    pub fn actual_sleep_minutes(&self) -> u32 {
        self.duration_minutes()
            .saturating_sub(u32::from(self.latency_minutes))
            .saturating_sub(u32::from(self.awakening_minutes))
    }

    /// Sleep efficiency in percent (`actual asleep / time in bed`).
    #[must_use]
    pub fn efficiency_percent(&self) -> f64 {
        let total = self.duration_minutes();
        if total == 0 {
            return 0.0;
        }
        f64::from(self.actual_sleep_minutes()) / f64::from(total) * 100.0
    }

    /// Whether two records overlap in real time.
    #[must_use]
    pub fn overlaps(&self, other: &Self) -> bool {
        self.bedtime < other.wake_time && other.bedtime < self.wake_time
    }

    /// Sleep duration in whole minutes (always in `1..=1440` for valid records).
    #[must_use]
    pub fn duration_minutes(&self) -> u32 {
        let duration = self.wake_time.with_timezone(&Utc) - self.bedtime.with_timezone(&Utc);
        u32::try_from(duration.num_minutes()).unwrap_or(0)
    }

    /// Local wall-clock time the person went to bed, in minutes since midnight.
    #[must_use]
    pub fn bedtime_minutes(&self) -> u32 {
        let time = self.bedtime.time();
        time.hour() * 60 + time.minute()
    }

    /// Local wall-clock time the person woke up, in minutes since midnight.
    #[must_use]
    pub fn wake_minutes(&self) -> u32 {
        let time = self.wake_time.time();
        time.hour() * 60 + time.minute()
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    fn offset(hours: i32) -> FixedOffset {
        FixedOffset::east_opt(hours * 3600).unwrap()
    }

    fn record(bed_h: u32, wake_h: u32) -> SleepRecord {
        let date = NaiveDate::from_ymd_opt(2026, 2, 2).unwrap();
        let bed = offset(3)
            .with_ymd_and_hms(2026, 2, 1, bed_h, 30, 0)
            .unwrap();
        let wake = offset(3)
            .with_ymd_and_hms(2026, 2, 2, wake_h, 0, 0)
            .unwrap();
        SleepRecord::new(
            date,
            SleepKind::Night,
            bed,
            wake,
            Rating::new(4).unwrap(),
            "",
        )
        .unwrap()
    }

    #[test]
    fn duration_uses_utc_instants() {
        let sleep = record(23, 7);
        assert_eq!(sleep.duration_minutes(), 7 * 60 + 30);
    }

    #[test]
    fn duration_is_correct_across_offset_changes() {
        let date = NaiveDate::from_ymd_opt(2026, 3, 29).unwrap();
        // Europe/Berlin style DST jump: bed at +01:00, wake at +02:00.
        let bed = offset(1).with_ymd_and_hms(2026, 3, 28, 23, 0, 0).unwrap();
        let wake = offset(2).with_ymd_and_hms(2026, 3, 29, 8, 0, 0).unwrap();
        let sleep = SleepRecord::new(
            date,
            SleepKind::Night,
            bed,
            wake,
            Rating::new(3).unwrap(),
            "",
        )
        .unwrap();
        // 8 wall-clock hours minus the skipped hour.
        assert_eq!(sleep.duration_minutes(), 8 * 60);
    }

    #[test]
    fn wake_must_be_after_bed() {
        let date = NaiveDate::from_ymd_opt(2026, 2, 2).unwrap();
        let bed = offset(0).with_ymd_and_hms(2026, 2, 2, 8, 0, 0).unwrap();
        let wake = offset(0).with_ymd_and_hms(2026, 2, 2, 7, 0, 0).unwrap();
        assert_eq!(
            SleepRecord::new(
                date,
                SleepKind::Night,
                bed,
                wake,
                Rating::new(3).unwrap(),
                ""
            )
            .unwrap_err(),
            DomainError::InvalidSleepWindow
        );
    }

    #[test]
    fn sleep_longer_than_a_day_is_rejected() {
        let date = NaiveDate::from_ymd_opt(2026, 2, 2).unwrap();
        let bed = offset(0).with_ymd_and_hms(2026, 2, 1, 8, 0, 0).unwrap();
        let wake = offset(0).with_ymd_and_hms(2026, 2, 2, 9, 0, 0).unwrap();
        assert_eq!(
            SleepRecord::new(
                date,
                SleepKind::Night,
                bed,
                wake,
                Rating::new(3).unwrap(),
                ""
            )
            .unwrap_err(),
            DomainError::InvalidSleepDuration
        );
    }

    #[test]
    fn local_minutes_expose_wall_clock() {
        let sleep = record(23, 7);
        assert_eq!(sleep.bedtime_minutes(), 23 * 60 + 30);
        assert_eq!(sleep.wake_minutes(), 7 * 60);
    }

    #[test]
    fn extended_context_affects_actual_sleep_and_efficiency() {
        let mut sleep = record(23, 7);
        assert_eq!(sleep.actual_sleep_minutes(), 7 * 60 + 30);
        sleep
            .set_context(20, 2, 30, &["Кофе".into(), "кофе".into(), "Экран".into()])
            .unwrap();
        assert_eq!(sleep.factors, vec!["Кофе", "Экран"]);
        assert_eq!(sleep.actual_sleep_minutes(), 7 * 60 + 30 - 20 - 30);
        assert!(sleep.efficiency_percent() < 100.0);
        assert!(sleep.set_context(601, 0, 0, &[]).is_err());
        assert!(sleep.set_context(0, 51, 0, &[]).is_err());
        let too_many: Vec<String> = (0..11).map(|i| format!("f{i}")).collect();
        assert!(sleep.set_context(0, 0, 0, &too_many).is_err());
        // Latency + awake time cannot exceed time in bed.
        assert!(sleep.set_context(500, 0, 60, &[]).is_err());
    }

    #[test]
    fn overlapping_windows_are_detected() {
        let first = record(23, 7);
        let date = NaiveDate::from_ymd_opt(2026, 2, 2).unwrap();
        let nap = SleepRecord::new(
            date,
            SleepKind::Nap,
            offset(3).with_ymd_and_hms(2026, 2, 2, 6, 30, 0).unwrap(),
            offset(3).with_ymd_and_hms(2026, 2, 2, 7, 30, 0).unwrap(),
            Rating::new(3).unwrap(),
            "",
        )
        .unwrap();
        assert!(first.overlaps(&nap));
        let afternoon = SleepRecord::new(
            date,
            SleepKind::Nap,
            offset(3).with_ymd_and_hms(2026, 2, 2, 14, 0, 0).unwrap(),
            offset(3).with_ymd_and_hms(2026, 2, 2, 15, 0, 0).unwrap(),
            Rating::new(3).unwrap(),
            "",
        )
        .unwrap();
        assert!(!first.overlaps(&afternoon));
    }
}
