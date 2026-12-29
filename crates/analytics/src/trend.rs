//! Comparison of two periods (for example this week versus the previous one).

use serde::{Deserialize, Serialize};

use crate::stats::mean;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrendDirection {
    Up,
    Down,
    Flat,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Trend {
    pub direction: TrendDirection,
    pub current_average: f64,
    pub previous_average: f64,
    pub change: f64,
    pub change_percent: Option<f64>,
}

/// Minimum relative change that is reported as a real trend (2%).
const FLAT_THRESHOLD: f64 = 0.02;

/// Compares the means of two windows. Returns `None` when either is empty.
#[must_use]
pub fn compare_periods(current: &[f64], previous: &[f64]) -> Option<Trend> {
    let current_average = mean(current)?;
    let previous_average = mean(previous)?;
    let change = current_average - previous_average;
    let change_percent = if previous_average.abs() > f64::EPSILON {
        Some(change / previous_average)
    } else {
        None
    };
    let relative = change_percent.unwrap_or(if change > 0.0 { 1.0 } else { -1.0 });
    let direction = if relative.abs() < FLAT_THRESHOLD {
        TrendDirection::Flat
    } else if relative > 0.0 {
        TrendDirection::Up
    } else {
        TrendDirection::Down
    };
    Some(Trend {
        direction,
        current_average,
        previous_average,
        change,
        change_percent,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_direction() {
        let up = compare_periods(&[10.0, 12.0], &[5.0, 5.0]).unwrap();
        assert_eq!(up.direction, TrendDirection::Up);
        let down = compare_periods(&[5.0], &[10.0]).unwrap();
        assert_eq!(down.direction, TrendDirection::Down);
    }

    #[test]
    fn small_changes_are_flat() {
        let flat = compare_periods(&[100.0], &[100.5]).unwrap();
        assert_eq!(flat.direction, TrendDirection::Flat);
    }

    #[test]
    fn empty_windows_have_no_trend() {
        assert!(compare_periods(&[], &[1.0]).is_none());
        assert!(compare_periods(&[1.0], &[]).is_none());
    }
}
