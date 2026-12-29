use std::collections::BTreeSet;

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};

use crate::error::DomainError;
use crate::ids::JournalEntryId;
use crate::values::{Rating, optional_text, validated_text};

const MAX_TAGS: usize = 10;
const MAX_TAG_LEN: usize = 30;

/// One diary page per calendar day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalEntry {
    pub id: JournalEntryId,
    pub date: NaiveDate,
    pub title: String,
    pub content: String,
    pub mood: Option<Rating>,
    /// Energy level 1..5, tracked separately from mood.
    #[serde(default)]
    pub energy: Option<Rating>,
    #[serde(default)]
    pub pinned: bool,
    pub tags: Vec<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl JournalEntry {
    pub fn new(
        date: NaiveDate,
        title: &str,
        content: &str,
        mood: Option<Rating>,
        tags: &[String],
        now: DateTime<Utc>,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            id: JournalEntryId::new(),
            date,
            title: optional_text(title, "title", 200)?,
            content: validated_text(content, "journal content", 20_000)?,
            mood,
            energy: None,
            pinned: false,
            tags: normalize_tags(tags)?,
            created_at: now,
            updated_at: now,
        })
    }

    pub fn set_energy(&mut self, energy: Option<Rating>) {
        self.energy = energy;
    }

    pub const fn set_pinned(&mut self, pinned: bool) {
        self.pinned = pinned;
    }

    /// Updates editable fields while preserving the creation timestamp.
    pub fn edit(
        &mut self,
        title: &str,
        content: &str,
        mood: Option<Rating>,
        tags: &[String],
        now: DateTime<Utc>,
    ) -> Result<(), DomainError> {
        self.title = optional_text(title, "title", 200)?;
        self.content = validated_text(content, "journal content", 20_000)?;
        self.mood = mood;
        self.tags = normalize_tags(tags)?;
        self.updated_at = now;
        Ok(())
    }
}

/// Trims tags, removes blanks and case-insensitive duplicates, validates limits.
pub fn normalize_tags(tags: &[String]) -> Result<Vec<String>, DomainError> {
    let mut seen = BTreeSet::new();
    let mut result = Vec::new();
    for tag in tags {
        let tag = tag.trim();
        if tag.is_empty() {
            continue;
        }
        if tag.chars().count() > MAX_TAG_LEN {
            return Err(DomainError::TextTooLong {
                field: "tag",
                max: MAX_TAG_LEN,
            });
        }
        if seen.insert(tag.to_lowercase()) {
            result.push(tag.to_owned());
        }
    }
    if result.len() > MAX_TAGS {
        return Err(DomainError::TooManyItems {
            field: "tags",
            max: MAX_TAGS,
        });
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_are_normalised_and_deduplicated() {
        let tags = vec![
            " Работа ".to_owned(),
            "работа".to_owned(),
            String::new(),
            "Отдых".to_owned(),
        ];
        assert_eq!(normalize_tags(&tags).unwrap(), vec!["Работа", "Отдых"]);
    }

    #[test]
    fn too_many_tags_are_rejected() {
        let tags: Vec<String> = (0..11).map(|i| format!("tag{i}")).collect();
        assert!(normalize_tags(&tags).is_err());
    }

    #[test]
    fn content_is_required_and_edits_keep_creation_time() {
        let date = NaiveDate::from_ymd_opt(2026, 2, 1).unwrap();
        let created = Utc::now();
        assert!(JournalEntry::new(date, "", "  ", None, &[], created).is_err());

        let mut entry = JournalEntry::new(date, "День", "Было хорошо", None, &[], created).unwrap();
        let later = created + chrono::TimeDelta::hours(1);
        entry
            .edit("Вечер", "Стало лучше", None, &[], later)
            .unwrap();
        assert_eq!(entry.created_at, created);
        assert_eq!(entry.updated_at, later);
    }
}
