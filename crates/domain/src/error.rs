use chrono::NaiveDate;
use thiserror::Error;

/// Violations of business invariants.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DomainError {
    #[error("{field} must not be empty")]
    EmptyField { field: &'static str },

    #[error("{field} is too long (max {max} characters)")]
    TextTooLong { field: &'static str, max: usize },

    #[error("too many {field} (max {max})")]
    TooManyItems { field: &'static str, max: usize },

    #[error("rating must be between 1 and 5, got {0}")]
    InvalidRating(u8),

    #[error("amount must be a finite, non-negative number")]
    InvalidAmount,

    #[error("minutes must be between 1 and 1440, got {0}")]
    InvalidMinutes(u32),

    #[error("date range is invalid: {start} is after {end}")]
    InvalidDateRange { start: NaiveDate, end: NaiveDate },

    #[error("invalid schedule: {0}")]
    InvalidSchedule(String),

    #[error("color must use the #RRGGBB format")]
    InvalidColor,

    #[error("sleep must last between 1 minute and 24 hours")]
    InvalidSleepDuration,

    #[error("wake time must be after bedtime")]
    InvalidSleepWindow,

    #[error("UTC offset must be between -720 and 840 minutes, got {0}")]
    InvalidUtcOffset(i32),

    #[error("invalid setting: {0}")]
    InvalidSetting(String),
}

/// Transport-neutral failure returned by repository ports.
///
/// Infrastructure adapters translate driver-specific errors into this type so
/// that the application layer never depends on SQLite (or any other store).
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RepositoryError {
    #[error("{entity} {id} was not found")]
    NotFound { entity: &'static str, id: String },

    #[error("conflict in {entity}: {detail}")]
    Conflict {
        entity: &'static str,
        detail: String,
    },

    #[error("data integrity check failed: {0}")]
    Integrity(String),

    #[error("storage failure: {0}")]
    Storage(String),
}
