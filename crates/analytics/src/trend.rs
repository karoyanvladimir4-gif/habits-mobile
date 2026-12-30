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

/// Compares the means of two windows. Returns `None` when either is empty or
/// contains non-finite values.
#[must_use]
pub fn compare_periods(current: &[f64], previous: &[f64]) -> Option<Trend> {
    let current_average = mean(current)?;
    let previous_average = mean(previous)?;
    let change = current_average - previous_average;
    if !change.is_finite() {
        return None;
    }
    let change_percent = if previous_average.abs() > f64::EPSILON {
        let percent = change / previous_average;
        percent.is_finite().then_some(percent)
    } else {
        None
    };
    let direction = if change.abs() <= f64::EPSILON {
        TrendDirection::Flat
    } else if let Some(percent) = change_percent {
        if percent.abs() < FLAT_THRESHOLD {
            TrendDirection::Flat
        } else if percent > 0.0 {
            TrendDirection::Up
        } else {
            TrendDirection::Down
        }
    } else if change > 0.0 {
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
    fn equal_zero_periods_are_flat_not_down() {
        let flat = compare_periods(&[0.0], &[0.0]).unwrap();
        assert_eq!(flat.direction, TrendDirection::Flat);
        assert_eq!(flat.change, 0.0);
        assert!(flat.change_percent.is_none());
    }

    #[test]
    fn zero_baseline_uses_change_sign() {
        let up = compare_periods(&[60.0], &[0.0]).unwrap();
        assert_eq!(up.direction, TrendDirection::Up);
        assert!(up.change_percent.is_none());
        let down = compare_periods(&[0.0], &[60.0]).unwrap();
        assert_eq!(down.direction, TrendDirection::Down);
    }

    #[test]
    fn non_finite_inputs_have_no_trend() {
        assert!(compare_periods(&[f64::NAN], &[1.0]).is_none());
        assert!(compare_periods(&[1.0], &[f64::INFINITY]).is_none());
    }

    #[test]
    fn empty_windows_have_no_trend() {
        assert!(compare_periods(&[], &[1.0]).is_none());
        assert!(compare_periods(&[1.0], &[]).is_none());
    }
}
