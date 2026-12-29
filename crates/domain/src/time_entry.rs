use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use crate::error::DomainError;
use crate::ids::TimeEntryId;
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
        })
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
