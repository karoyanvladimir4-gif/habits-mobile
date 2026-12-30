use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use crate::error::DomainError;
use crate::habit::{Habit, HabitDirection};
use crate::ids::{HabitEntryId, HabitId};
use crate::values::optional_text;

/// Subjective difficulty of a logged day, asked after marking.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HabitDifficulty {
    Easy = 1,
    Normal = 2,
    Hard = 3,
}

impl HabitDifficulty {
    #[must_use]
    pub fn from_value(value: u8) -> Option<Self> {
        match value {
            1 => Some(Self::Easy),
            2 => Some(Self::Normal),
            3 => Some(Self::Hard),
            _ => None,
        }
    }

    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "easy" => Some(Self::Easy),
            "normal" => Some(Self::Normal),
            "hard" => Some(Self::Hard),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Easy => "easy",
            Self::Normal => "normal",
            Self::Hard => "hard",
        }
    }

    #[must_use]
    pub const fn value(self) -> u8 {
        self as u8
    }
}

/// One timestamped event inside a day's habit aggregate (e.g. each glass of
/// water when the user taps "+1" several times).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HabitEvent {
    pub at: DateTime<Utc>,
    /// Total amount right after the event.
    pub amount: f64,
    /// Delta applied by the event (positive or negative).
    pub delta: f64,
}

/// One completion log of a habit for a calendar day.
///
/// The target is snapshotted at logging time so that later changes to the
/// habit do not rewrite history.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HabitEntry {
    pub id: HabitEntryId,
    pub habit_id: HabitId,
    pub date: NaiveDate,
    pub amount: f64,
    pub target_snapshot: f64,
    pub completed: bool,
    /// Skipped day (with a valid reason): keeps the streak alive, not counted.
    #[serde(default)]
    pub skipped: bool,
    pub note: String,
    pub logged_at: DateTime<Utc>,
    /// Last modification time.
    #[serde(default)]
    pub updated_at: DateTime<Utc>,
    /// Subjective difficulty after marking (easy / normal / hard).
    #[serde(default)]
    pub difficulty: Option<HabitDifficulty>,
    /// Structured reason for a skipped day (forgot / tired / no time / sick).
    #[serde(default)]
    pub skip_reason: String,
    /// Local UTC offset in minutes at the moment of logging, to keep dates
    /// stable across travel.
    #[serde(default)]
    pub timezone_offset_minutes: Option<i32>,
    /// Individual increments/decrements recorded during the day.
    #[serde(default)]
    pub events: Vec<HabitEvent>,
}

/// Upper bound for a single logged amount; protects aggregate sums (and the
/// cumulative-goal charts) from overflowing to infinity.
pub const MAX_LOGGED_AMOUNT: f64 = 1_000_000_000.0;

impl HabitEntry {
    pub fn log(
        habit: &Habit,
        date: NaiveDate,
        amount: f64,
        note: &str,
        logged_at: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        if !amount.is_finite() || !(0.0..=MAX_LOGGED_AMOUNT).contains(&amount) {
            return Err(DomainError::InvalidAmount);
        }
        let target = habit.target_for(date);
        // For a habit to give up, any positive amount is a recorded lapse;
        // a clean day is created with `clean_day`.
        let completed = if habit.negative {
            false
        } else {
            match habit.direction {
                HabitDirection::AtLeast => amount >= target,
                HabitDirection::AtMost => amount <= target,
            }
        };
        Ok(Self {
            id: HabitEntryId::new(),
            habit_id: habit.id,
            date,
            amount,
            target_snapshot: target,
            completed,
            skipped: false,
            note: optional_text(note, "note", 2_000)?,
            logged_at,
            updated_at: logged_at,
            difficulty: None,
            skip_reason: String::new(),
            timezone_offset_minutes: None,
            events: vec![HabitEvent {
                at: logged_at,
                amount,
                delta: amount,
            }],
        })
    }

    /// A clean day for a habit to give up (no lapse, `amount = 0`).
    pub fn clean_day(habit: &Habit, date: NaiveDate, logged_at: DateTime<Utc>) -> Self {
        Self {
            id: HabitEntryId::new(),
            habit_id: habit.id,
            date,
            amount: 0.0,
            target_snapshot: 1.0,
            completed: true,
            skipped: false,
            note: String::new(),
            logged_at,
            updated_at: logged_at,
            difficulty: None,
            skip_reason: String::new(),
            timezone_offset_minutes: None,
            events: Vec::new(),
        }
    }

    /// Creates a skipped day: it neither completes nor breaks the streak.
    pub fn skip(
        habit: &Habit,
        date: NaiveDate,
        note: &str,
        logged_at: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            id: HabitEntryId::new(),
            habit_id: habit.id,
            date,
            amount: 0.0,
            target_snapshot: habit.target.value(),
            completed: false,
            skipped: true,
            note: optional_text(note, "note", 2_000)?,
            logged_at,
            updated_at: logged_at,
            difficulty: None,
            skip_reason: String::new(),
            timezone_offset_minutes: None,
            events: Vec::new(),
        })
    }

    /// Updates the note without touching the amount or completion flag.
    pub fn set_note(&mut self, note: &str) -> Result<(), DomainError> {
        self.note = optional_text(note, "note", 2_000)?;
        Ok(())
    }

    /// Records the subjective difficulty after marking.
    pub fn set_difficulty(&mut self, difficulty: Option<HabitDifficulty>) {
        self.difficulty = difficulty;
    }

    /// Sets a structured skip reason and mirrors it into the free-form note
    /// when the note is empty.
    pub fn set_skip_reason(&mut self, reason: &str) -> Result<(), DomainError> {
        self.skip_reason = optional_text(reason, "skip reason", 200)?;
        Ok(())
    }

    /// Appends a timestamped individual event for the day.
    pub fn push_event(&mut self, at: DateTime<Utc>, amount: f64, delta: f64) {
        if self.events.len() < 200 {
            self.events.push(HabitEvent { at, amount, delta });
        }
        self.updated_at = at;
    }

    /// Recomputes the derived flag after an edit (also lifts a skip).
    pub fn with_amount(
        mut self,
        amount: f64,
        logged_at: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        if !amount.is_finite() || !(0.0..=MAX_LOGGED_AMOUNT).contains(&amount) {
            return Err(DomainError::InvalidAmount);
        }
        self.amount = amount;
        self.completed = amount >= self.target_snapshot;
        self.skipped = false;
        self.logged_at = logged_at;
        self.updated_at = logged_at;
        Ok(self)
    }

    /// Recomputes the derived flag using the habit's current rule for the day
    /// (per-weekday target, negative habits, level thresholds).
    pub fn with_amount_for(
        mut self,
        habit: &Habit,
        amount: f64,
        logged_at: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        if !amount.is_finite() || !(0.0..=MAX_LOGGED_AMOUNT).contains(&amount) {
            return Err(DomainError::InvalidAmount);
        }
        let target = habit.target_for(self.date);
        self.amount = amount;
        self.target_snapshot = target;
        self.completed = if habit.negative {
            amount <= 0.0
        } else {
            match habit.direction {
                HabitDirection::AtLeast => amount >= target,
                HabitDirection::AtMost => amount <= target,
            }
        };
        self.skipped = false;
        self.logged_at = logged_at;
        self.updated_at = logged_at;
        Ok(self)
    }

    #[must_use]
    pub fn is_completed(&self) -> bool {
        self.completed
    }
}

#[cfg(test)]
mod tests {
    use chrono::{NaiveDate, TimeZone, Utc};

    use super::*;
    use crate::habit::HabitSchedule;
    use crate::values::{HabitName, TargetAmount};

    fn sample_habit(target: f64) -> Habit {
        Habit::new(
            HabitName::new("Вода").unwrap(),
            HabitSchedule::Daily,
            TargetAmount::new(target).unwrap(),
            Utc::now(),
        )
        .unwrap()
    }

    #[test]
    fn completion_is_derived_from_snapshot() {
        let habit = sample_habit(8.0);
        let entry = HabitEntry::log(
            &habit,
            NaiveDate::from_ymd_opt(2026, 2, 1).unwrap(),
            8.0,
            "",
            Utc::now(),
        )
        .unwrap();
        assert!(entry.completed);
        assert!((entry.target_snapshot - 8.0).abs() < f64::EPSILON);

        let partial = entry.with_amount(5.0, Utc::now()).unwrap();
        assert!(!partial.completed);
    }

    #[test]
    fn rejects_negative_non_finite_or_unbounded_amounts() {
        let habit = sample_habit(1.0);
        let date = NaiveDate::from_ymd_opt(2026, 2, 1).unwrap();
        assert!(HabitEntry::log(&habit, date, -1.0, "", Utc::now()).is_err());
        assert!(HabitEntry::log(&habit, date, f64::NAN, "", Utc::now()).is_err());
        assert!(HabitEntry::log(&habit, date, 1e308, "", Utc::now()).is_err());
        assert!(HabitEntry::log(&habit, date, MAX_LOGGED_AMOUNT + 1.0, "", Utc::now()).is_err());
    }

    #[test]
    fn target_changes_do_not_rewrite_history() {
        let mut habit = sample_habit(1.0);
        let entry = HabitEntry::log(
            &habit,
            NaiveDate::from_ymd_opt(2026, 2, 1).unwrap(),
            1.0,
            "",
            Utc::now(),
        )
        .unwrap();
        habit.target = TargetAmount::new(10.0).unwrap();
        assert!(entry.completed);
        assert!((entry.target_snapshot - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn logged_at_is_preserved() {
        let habit = sample_habit(1.0);
        let at = Utc.with_ymd_and_hms(2026, 2, 1, 9, 30, 0).unwrap();
        let entry = HabitEntry::log(
            &habit,
            NaiveDate::from_ymd_opt(2026, 2, 1).unwrap(),
            1.0,
            "",
            at,
        )
        .unwrap();
        assert_eq!(entry.logged_at, at);
    }
}
