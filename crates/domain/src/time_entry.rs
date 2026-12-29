use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use crate::error::DomainError;
use crate::ids::{HabitId, TimeEntryId};
use crate::values::{Minutes, optional_text, validated_text};

/// How a tracked activity contributed to the day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimeCategory {
    Useful,
    Neutral,
    Wasted,
}

impl TimeCategory {
    pub const ALL: [Self; 3] = [Self::Useful, Self::Neutral, Self::Wasted];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Useful => "useful",
            Self::Neutral => "neutral",
            Self::Wasted => "wasted",
        }
    }

    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "useful" => Some(Self::Useful),
            "neutral" => Some(Self::Neutral),
            "wasted" => Some(Self::Wasted),
            _ => None,
        }
    }
}

/// A block of tracked time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeEntry {
    pub id: TimeEntryId,
    pub date: NaiveDate,
    pub category: TimeCategory,
    pub activity: String,
    pub minutes: Minutes,
    pub note: String,
    pub created_at: DateTime<Utc>,
    /// Last modification instant.
    #[serde(default)]
    pub updated_at: Option<DateTime<Utc>>,
    /// Exact start instant, when known (for the day timeline and overlap checks).
    #[serde(default)]
    pub started_at: Option<DateTime<Utc>>,
    /// Exact end instant, when known.
    #[serde(default)]
    pub ended_at: Option<DateTime<Utc>>,
    /// Linked habit: finishing this activity can complete the habit.
    #[serde(default)]
    pub habit_id: Option<HabitId>,
    /// Why the focus session was interrupted (optional).
    #[serde(default)]
    pub interruption_reason: String,
    /// Optional project grouping several activities.
    #[serde(default)]
    pub project: String,
}

impl TimeEntry {
    pub fn new(
        date: NaiveDate,
        category: TimeCategory,
        activity: &str,
        minutes: Minutes,
        note: &str,
        created_at: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            id: TimeEntryId::new(),
            date,
            category,
            activity: validated_text(activity, "activity", 120)?,
            minutes,
            note: optional_text(note, "note", 2_000)?,
            created_at,
            updated_at: None,
            started_at: None,
            ended_at: None,
            habit_id: None,
            interruption_reason: String::new(),
            project: String::new(),
        })
    }

    /// Applies optional time-entry metadata with validation.
    pub fn set_context(
        &mut self,
        started_at: Option<DateTime<Utc>>,
        ended_at: Option<DateTime<Utc>>,
        habit_id: Option<HabitId>,
        interruption_reason: &str,
        project: &str,
        now: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        if let (Some(start), Some(end)) = (started_at, ended_at)
            && end < start
        {
            return Err(DomainError::InvalidSetting(
                "конец записи не может быть раньше начала".into(),
            ));
        }
        let interruption_reason = optional_text(interruption_reason, "interruption", 120)?;
        let project = optional_text(project, "project", 60)?;
        self.started_at = started_at;
        self.ended_at = ended_at;
        self.habit_id = habit_id;
        self.interruption_reason = interruption_reason;
        self.project = project;
        self.updated_at = Some(now);
        Ok(())
    }

    /// Applies an edit while preserving the identity and creation time.
    pub fn edit(
        &mut self,
        date: NaiveDate,
        category: TimeCategory,
        activity: &str,
        minutes: Minutes,
        note: &str,
    ) -> Result<(), DomainError> {
        let activity = validated_text(activity, "activity", 120)?;
        let note = optional_text(note, "note", 2_000)?;
        self.date = date;
        self.category = category;
        self.activity = activity;
        self.minutes = minutes;
        self.note = note;
        Ok(())
    }

    /// Whether two tracked blocks overlap when both have exact times.
    #[must_use]
    pub fn overlaps(&self, other: &Self) -> bool {
        match (
            self.started_at,
            self.ended_at,
            other.started_at,
            other.ended_at,
        ) {
            (Some(a_start), Some(a_end), Some(b_start), Some(b_end)) => {
                a_start < b_end && b_start < a_end
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn category_strings_round_trip() {
        for category in TimeCategory::ALL {
            assert_eq!(TimeCategory::parse(category.as_str()), Some(category));
        }
        assert_eq!(TimeCategory::parse("unknown"), None);
    }

    #[test]
    fn activity_is_required() {
        let date = NaiveDate::from_ymd_opt(2026, 2, 1).unwrap();
        let minutes = Minutes::new(30).unwrap();
        assert!(TimeEntry::new(date, TimeCategory::Useful, "  ", minutes, "", Utc::now()).is_err());
        assert!(
            TimeEntry::new(
                date,
                TimeCategory::Useful,
                "Чтение",
                minutes,
                "",
                Utc::now()
            )
            .is_ok()
        );
    }

    #[test]
    fn context_and_overlap_are_validated() {
        let date = NaiveDate::from_ymd_opt(2026, 2, 1).unwrap();
        let now = Utc::now();
        let mut a = TimeEntry::new(
            date,
            TimeCategory::Useful,
            "Чтение",
            Minutes::new(30).unwrap(),
            "",
            now,
        )
        .unwrap();
        let start = now;
        let end = now + chrono::TimeDelta::minutes(30);
        a.set_context(Some(start), Some(end), None, "", "Учёба", now)
            .unwrap();
        assert_eq!(a.project, "Учёба");
        assert_eq!(a.updated_at, Some(now));
        let mut b = TimeEntry::new(
            date,
            TimeCategory::Useful,
            "Письмо",
            Minutes::new(30).unwrap(),
            "",
            now,
        )
        .unwrap();
        b.set_context(
            Some(now + chrono::TimeDelta::minutes(15)),
            Some(now + chrono::TimeDelta::minutes(45)),
            None,
            "телефон",
            "",
            now,
        )
        .unwrap();
        assert!(a.overlaps(&b));
        // End before start is rejected.
        assert!(
            a.set_context(Some(end), Some(start), None, "", "", now)
                .is_err()
        );
    }

    #[test]
    fn edit_preserves_identity_and_validates_first() {
        let date = NaiveDate::from_ymd_opt(2026, 2, 1).unwrap();
        let created = Utc::now();
        let mut entry = TimeEntry::new(
            date,
            TimeCategory::Useful,
            "Чтение",
            Minutes::new(30).unwrap(),
            "",
            created,
        )
        .unwrap();
        let id = entry.id;
        entry
            .edit(
                date,
                TimeCategory::Wasted,
                "Лента",
                Minutes::new(20).unwrap(),
                "перерыв",
            )
            .unwrap();
        assert_eq!(entry.id, id);
        assert_eq!(entry.created_at, created);
        assert_eq!(entry.activity, "Лента");
        assert_eq!(entry.category, TimeCategory::Wasted);
        assert_eq!(entry.note, "перерыв");

        let before = entry.clone();
        assert!(
            entry
                .edit(
                    date,
                    TimeCategory::Useful,
                    "   ",
                    Minutes::new(10).unwrap(),
                    "",
                )
                .is_err()
        );
        assert_eq!(entry, before);
    }
}
