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
