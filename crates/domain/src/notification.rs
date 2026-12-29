use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::error::DomainError;
use crate::ids::NotificationId;
use crate::values::{optional_text, validated_text};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotificationKind {
    HabitReminder,
    DailySummary,
    BackupReminder,
    Recommendation,
    System,
}

impl NotificationKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::HabitReminder => "habit_reminder",
            Self::DailySummary => "daily_summary",
            Self::BackupReminder => "backup_reminder",
            Self::Recommendation => "recommendation",
            Self::System => "system",
        }
    }

    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "habit_reminder" => Some(Self::HabitReminder),
            "daily_summary" => Some(Self::DailySummary),
            "backup_reminder" => Some(Self::BackupReminder),
            "recommendation" => Some(Self::Recommendation),
            "system" => Some(Self::System),
            _ => None,
        }
    }
}

/// A locally persisted notification. `dedupe_key` makes generation idempotent,
/// so restarting the app never duplicates a reminder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notification {
    pub id: NotificationId,
    pub due_at: DateTime<Utc>,
    pub kind: NotificationKind,
    pub title: String,
    pub body: String,
    pub dedupe_key: String,
    pub shown_at: Option<DateTime<Utc>>,
}

impl Notification {
    pub fn new(
        due_at: DateTime<Utc>,
        kind: NotificationKind,
        title: &str,
        body: &str,
        dedupe_key: &str,
    ) -> Result<Self, DomainError> {
        Ok(Self {
            id: NotificationId::new(),
            due_at,
            kind,
            title: validated_text(title, "notification title", 120)?,
            body: optional_text(body, "notification body", 500)?,
            dedupe_key: validated_text(dedupe_key, "dedupe key", 200)?,
            shown_at: None,
        })
    }
}
