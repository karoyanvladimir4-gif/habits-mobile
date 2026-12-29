use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::DomainError;

const HABIT_NAME_MAX: usize = 120;

/// Validated, human readable habit name.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct HabitName(String);

impl HabitName {
    pub fn new(value: impl Into<String>) -> Result<Self, DomainError> {
        let value = value.into().trim().to_owned();
        if value.is_empty() {
            return Err(DomainError::EmptyField {
                field: "habit name",
            });
        }
        if value.chars().count() > HABIT_NAME_MAX {
            return Err(DomainError::TextTooLong {
                field: "habit name",
                max: HABIT_NAME_MAX,
            });
        }
        Ok(Self(value))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for HabitName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for HabitName {
    type Error = DomainError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<HabitName> for String {
    fn from(value: HabitName) -> Self {
        value.0
    }
}

/// Subjective rating on a 1..=5 scale (mood, sleep quality, ...).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct Rating(u8);

impl Rating {
    pub const MIN: u8 = 1;
    pub const MAX: u8 = 5;

    pub fn new(value: u8) -> Result<Self, DomainError> {
        if (Self::MIN..=Self::MAX).contains(&value) {
            Ok(Self(value))
        } else {
            Err(DomainError::InvalidRating(value))
        }
    }

    #[must_use]
    pub const fn value(self) -> u8 {
        self.0
    }
}

impl TryFrom<u8> for Rating {
    type Error = DomainError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<Rating> for u8 {
    fn from(value: Rating) -> Self {
        value.0
    }
}

/// Positive, finite amount used as a habit target or a logged value.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "f64", into = "f64")]
pub struct TargetAmount(f64);

impl TargetAmount {
    pub const MAX: f64 = 1_000_000.0;

    pub fn new(value: f64) -> Result<Self, DomainError> {
        if value.is_finite() && value > 0.0 && value <= Self::MAX {
            Ok(Self(value))
        } else {
            Err(DomainError::InvalidAmount)
        }
    }

    #[must_use]
    pub const fn value(self) -> f64 {
        self.0
    }

    /// A plain check-box habit has a target of one.
    pub fn one() -> Self {
        Self(1.0)
    }
}

impl TryFrom<f64> for TargetAmount {
    type Error = DomainError;

    fn try_from(value: f64) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<TargetAmount> for f64 {
    fn from(value: TargetAmount) -> Self {
        value.0
    }
}

/// Amount of tracked minutes, bounded by the length of a day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "u32", into = "u32")]
pub struct Minutes(u32);

impl Minutes {
    pub const MAX: u32 = 24 * 60;

    pub fn new(value: u32) -> Result<Self, DomainError> {
        if (1..=Self::MAX).contains(&value) {
            Ok(Self(value))
        } else {
            Err(DomainError::InvalidMinutes(value))
        }
    }

    #[must_use]
    pub const fn value(self) -> u32 {
        self.0
    }
}

impl TryFrom<u32> for Minutes {
    type Error = DomainError;

    fn try_from(value: u32) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<Minutes> for u32 {
    fn from(value: Minutes) -> Self {
        value.0
    }
}

/// Trims text, rejects blank values and enforces a character limit.
pub fn validated_text(value: &str, field: &'static str, max: usize) -> Result<String, DomainError> {
    let value = value.trim();
    if value.is_empty() {
        return Err(DomainError::EmptyField { field });
    }
    if value.chars().count() > max {
        return Err(DomainError::TextTooLong { field, max });
    }
    Ok(value.to_owned())
}

/// Like [`validated_text`], but an empty string is allowed.
pub fn optional_text(value: &str, field: &'static str, max: usize) -> Result<String, DomainError> {
    let value = value.trim();
    if value.chars().count() > max {
        return Err(DomainError::TextTooLong { field, max });
    }
    Ok(value.to_owned())
}

#[must_use]
pub fn is_hex_color(value: &str) -> bool {
    value.len() == 7 && value.starts_with('#') && value[1..].chars().all(|c| c.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn habit_name_is_trimmed_and_validated() {
        assert_eq!(HabitName::new("  Чтение  ").unwrap().as_str(), "Чтение");
        assert!(HabitName::new("   ").is_err());
        assert!(HabitName::new("x".repeat(HABIT_NAME_MAX + 1)).is_err());
    }

    #[test]
    fn rating_rejects_out_of_range_values() {
        assert!(Rating::new(0).is_err());
        assert!(Rating::new(6).is_err());
        assert_eq!(Rating::new(5).unwrap().value(), 5);
    }

    #[test]
    fn amount_must_be_positive_and_finite() {
        assert!(TargetAmount::new(0.0).is_err());
        assert!(TargetAmount::new(f64::NAN).is_err());
        assert!(TargetAmount::new(f64::INFINITY).is_err());
        assert!(TargetAmount::new(TargetAmount::MAX + 1.0).is_err());
        assert_eq!(TargetAmount::new(2.5).unwrap().value(), 2.5);
    }

    #[test]
    fn minutes_are_bounded_by_a_day() {
        assert!(Minutes::new(0).is_err());
        assert!(Minutes::new(Minutes::MAX + 1).is_err());
        assert_eq!(Minutes::new(45).unwrap().value(), 45);
    }

    #[test]
    fn hex_color_format_is_checked() {
        assert!(is_hex_color("#4F7C6A"));
        assert!(!is_hex_color("4F7C6A"));
        assert!(!is_hex_color("#4F7C6"));
        assert!(!is_hex_color("#GGGGGG"));
    }

    #[test]
    fn serde_revalidates_newtypes() {
        let name = HabitName::new("Бег").unwrap();
        let json = serde_json::to_string(&name).unwrap();
        let back: HabitName = serde_json::from_str(&json).unwrap();
        assert_eq!(name, back);

        let bad: Result<Rating, _> = serde_json::from_str("9");
        assert!(bad.is_err());
    }
}
