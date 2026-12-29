//! Local achievements ("badges") computed from the user's own history.
//!
//! Pure and deterministic: callers pass aggregate counters, the module only
//! decides which milestones are reached and how far the rest are.

use std::collections::BTreeSet;

use chrono::{Days, NaiveDate};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AchievementCode {
    FirstHabit,
    FirstCheck,
    Streak7,
    Checks50,
    Journal5,
    JournalStreak7,
    Sleep7,
    Useful10Hours,
    Checks100,
    Journal30,
    Sleep30,
    Streak30,
}

pub const ALL: [AchievementCode; 12] = [
    AchievementCode::FirstHabit,
    AchievementCode::FirstCheck,
    AchievementCode::Streak7,
    AchievementCode::Checks50,
    AchievementCode::Journal5,
    AchievementCode::JournalStreak7,
    AchievementCode::Sleep7,
    AchievementCode::Useful10Hours,
    AchievementCode::Checks100,
    AchievementCode::Journal30,
    AchievementCode::Sleep30,
    AchievementCode::Streak30,
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Achievement {
    pub code: AchievementCode,
    pub unlocked: bool,
    /// Progress toward the milestone (clamped for display by the UI).
    pub current: u32,
    pub target: u32,
}

/// Medal level of an achievement: bronze at the base target, silver at 2×,
/// gold at 3×. Levels never decrease.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AchievementTier {
    None,
    Bronze,
    Silver,
    Gold,
}

impl AchievementTier {
    #[must_use]
    pub const fn label_ru(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Bronze => "Бронза",
            Self::Silver => "Серебро",
            Self::Gold => "Золото",
        }
    }
}

/// Current tier and progress toward the next tier (`0.0..=1.0`).
#[must_use]
pub fn achievement_tier(current: u32, target: u32) -> (AchievementTier, f64) {
    let target = target.max(1);
    let tier = if current >= target.saturating_mul(3) {
        AchievementTier::Gold
    } else if current >= target.saturating_mul(2) {
        AchievementTier::Silver
    } else if current >= target {
        AchievementTier::Bronze
    } else {
        AchievementTier::None
    };
    let (floor, ceiling) = match tier {
        AchievementTier::None => (0, target),
        AchievementTier::Bronze => (target, target.saturating_mul(2)),
        AchievementTier::Silver => (target.saturating_mul(2), target.saturating_mul(3)),
        AchievementTier::Gold => (target.saturating_mul(3), target.saturating_mul(3)),
    };
    let progress = if ceiling <= floor {
        1.0
    } else {
        ((f64::from(current.saturating_sub(floor))) / f64::from(ceiling - floor)).clamp(0.0, 1.0)
    };
    (tier, progress)
}

/// Aggregated inputs computed by the insights service.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AchievementInputs {
    pub habits: u32,
    pub completed_entries: u32,
    /// Longest streak of any habit (days or weeks as counted by the habit).
    pub best_streak: u32,
    pub journal_entries: u32,
    /// Longest run of consecutive calendar days with a diary page.
    pub journal_streak: u32,
    pub sleep_nights: u32,
    pub useful_minutes: u32,
}

impl AchievementCode {
    #[must_use]
    pub const fn target(self) -> u32 {
        match self {
            Self::FirstHabit | Self::FirstCheck => 1,
            Self::Streak7 | Self::JournalStreak7 | Self::Sleep7 => 7,
            Self::Checks50 => 50,
            Self::Journal5 => 5,
            Self::Useful10Hours => 600,
            Self::Checks100 => 100,
            Self::Journal30 | Self::Sleep30 | Self::Streak30 => 30,
        }
    }
}

/// Evaluates all achievements in a stable display order.
#[must_use]
pub fn achievements(inputs: &AchievementInputs) -> Vec<Achievement> {
    ALL.iter()
        .map(|&code| {
            let current = match code {
                AchievementCode::FirstHabit => inputs.habits,
                AchievementCode::FirstCheck
                | AchievementCode::Checks50
                | AchievementCode::Checks100 => inputs.completed_entries,
                AchievementCode::Streak7 | AchievementCode::Streak30 => inputs.best_streak,
                AchievementCode::Journal5 | AchievementCode::Journal30 => inputs.journal_entries,
                AchievementCode::JournalStreak7 => inputs.journal_streak,
                AchievementCode::Sleep7 | AchievementCode::Sleep30 => inputs.sleep_nights,
                AchievementCode::Useful10Hours => inputs.useful_minutes,
            };
            let target = code.target();
            Achievement {
                code,
                unlocked: current >= target,
                current,
                target,
            }
        })
        .collect()
}

/// Longest run of consecutive calendar days present in `dates`.
#[must_use]
pub fn longest_day_streak(dates: &BTreeSet<NaiveDate>) -> u32 {
    let mut longest = 0_u32;
    let mut run = 0_u32;
    let mut previous: Option<NaiveDate> = None;
    for &date in dates {
        run = match previous {
            Some(prev) if prev + Days::new(1) == date => run + 1,
            _ => 1,
        };
        longest = longest.max(run);
        previous = Some(date);
    }
    longest
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn every_code_has_a_positive_target() {
        for code in ALL {
            assert!(code.target() > 0);
        }
        assert_eq!(ALL.len(), 12);
    }

    #[test]
    fn milestones_unlock_from_counters() {
        let list = achievements(&AchievementInputs::default());
        assert!(list.iter().all(|item| !item.unlocked));

        let list = achievements(&AchievementInputs {
            habits: 1,
            completed_entries: 50,
            best_streak: 7,
            journal_entries: 5,
            journal_streak: 3,
            sleep_nights: 8,
            useful_minutes: 599,
        });
        let unlocked: Vec<AchievementCode> = list
            .iter()
            .filter(|item| item.unlocked)
            .map(|item| item.code)
            .collect();
        assert_eq!(
            unlocked,
            vec![
                AchievementCode::FirstHabit,
                AchievementCode::FirstCheck,
                AchievementCode::Streak7,
                AchievementCode::Checks50,
                AchievementCode::Journal5,
                AchievementCode::Sleep7,
            ]
        );
        let useful = list
            .iter()
            .find(|item| item.code == AchievementCode::Useful10Hours)
            .unwrap();
        assert_eq!((useful.current, useful.target), (599, 600));
    }

    #[test]
    fn achievement_tiers_grow_from_bronze_to_gold() {
        assert_eq!(achievement_tier(9, 10).0, AchievementTier::None);
        assert_eq!(achievement_tier(10, 10).0, AchievementTier::Bronze);
        assert_eq!(achievement_tier(20, 10).0, AchievementTier::Silver);
        assert_eq!(achievement_tier(30, 10).0, AchievementTier::Gold);
        let (tier, progress) = achievement_tier(15, 10);
        assert_eq!(tier, AchievementTier::Bronze);
        assert!((progress - 0.5).abs() < 1e-9);
        assert_eq!(AchievementTier::Gold.label_ru(), "Золото");
    }

    #[test]
    fn journal_streak_counts_consecutive_days_only() {
        let dates: BTreeSet<NaiveDate> = [
            date(2026, 2, 1),
            date(2026, 2, 2),
            date(2026, 2, 3),
            date(2026, 2, 5),
            date(2026, 2, 6),
            date(2026, 2, 7),
            date(2026, 2, 8),
        ]
        .into_iter()
        .collect();
        assert_eq!(longest_day_streak(&dates), 4);
        assert_eq!(longest_day_streak(&BTreeSet::new()), 0);
    }
}
