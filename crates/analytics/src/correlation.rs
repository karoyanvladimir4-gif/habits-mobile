//! Correlation helpers used by insights and reports.

use serde::{Deserialize, Serialize};

use crate::stats::{mean, stddev};

/// Pearson correlation coefficient.
///
/// Returns `None` when fewer than three paired observations are available,
/// when an input contains a non-finite value, or when one of the series has
/// no variance (the coefficient is undefined).
#[must_use]
pub fn pearson(xs: &[f64], ys: &[f64]) -> Option<f64> {
    if xs.len() != ys.len() || xs.len() < 3 {
        return None;
    }
    if xs.iter().chain(ys).any(|value| !value.is_finite()) {
        return None;
    }
    let mean_x = mean(xs)?;
    let mean_y = mean(ys)?;
    let std_x = stddev(xs)?;
    let std_y = stddev(ys)?;
    if std_x < 1e-12 || std_y < 1e-12 {
        return None;
    }
    let covariance = xs
        .iter()
        .zip(ys)
        .map(|(x, y)| (x - mean_x) * (y - mean_y))
        .sum::<f64>()
        / xs.len() as f64;
    let r = covariance / (std_x * std_y);
    if !r.is_finite() {
        return None;
    }
    Some(r.clamp(-1.0, 1.0))
}

/// Pearson correlation over `(x, y)` pairs.
#[must_use]
pub fn pearson_pairs(pairs: &[(f64, f64)]) -> Option<f64> {
    let xs: Vec<f64> = pairs.iter().map(|(x, _)| *x).collect();
    let ys: Vec<f64> = pairs.iter().map(|(_, y)| *y).collect();
    pearson(&xs, &ys)
}

/// Minimum number of paired observations before a correlation is shown to
/// the user: on tiny samples Pearson's r is mostly noise.
pub const MIN_CORRELATION_PAIRS: usize = 14;
/// Number of pairs from which a correlation is considered well-supported.
pub const STRONG_CORRELATION_PAIRS: usize = 30;

/// Confidence label for a correlation based on the sample size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CorrelationConfidence {
    Insufficient,
    Low,
    Medium,
    High,
}

impl CorrelationConfidence {
    #[must_use]
    pub const fn label_ru(self) -> &'static str {
        match self {
            Self::Insufficient => "недостаточно данных",
            Self::Low => "предварительно",
            Self::Medium => "уверенно",
            Self::High => "надёжно",
        }
    }
}

/// Confidence of a correlation derived only from the number of paired days.
#[must_use]
pub fn correlation_confidence(pairs: usize) -> CorrelationConfidence {
    if pairs < MIN_CORRELATION_PAIRS {
        CorrelationConfidence::Insufficient
    } else if pairs < MIN_CORRELATION_PAIRS + 7 {
        CorrelationConfidence::Low
    } else if pairs < STRONG_CORRELATION_PAIRS {
        CorrelationConfidence::Medium
    } else {
        CorrelationConfidence::High
    }
}

/// Pearson correlation that is only returned when there are enough paired
/// days (`MIN_CORRELATION_PAIRS`). Use this for user-facing insights; the raw
/// [`pearson_pairs`] stays available for experiments and diagnostics.
#[must_use]
pub fn pearson_pairs_reliable(pairs: &[(f64, f64)]) -> Option<f64> {
    if pairs.len() < MIN_CORRELATION_PAIRS {
        return None;
    }
    pearson_pairs(pairs)
}

/// Qualitative strength of a correlation, useful for UI copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CorrelationStrength {
    None,
    Weak,
    Moderate,
    Strong,
}

#[must_use]
pub fn strength(r: f64) -> CorrelationStrength {
    if !r.is_finite() {
        return CorrelationStrength::None;
    }
    match r.abs() {
        value if value < 0.2 => CorrelationStrength::None,
        value if value < 0.4 => CorrelationStrength::Weak,
        value if value < 0.7 => CorrelationStrength::Moderate,
        _ => CorrelationStrength::Strong,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn perfect_positive_and_negative_correlations() {
        let xs = [1.0, 2.0, 3.0, 4.0];
        assert!(approx(pearson(&xs, &xs).unwrap(), 1.0));
        let inverted = [4.0, 3.0, 2.0, 1.0];
        assert!(approx(pearson(&xs, &inverted).unwrap(), -1.0));
    }

    #[test]
    fn guards_against_constant_series_short_input_and_nan() {
        assert!(pearson(&[1.0, 1.0, 1.0], &[1.0, 2.0, 3.0]).is_none());
        assert!(pearson(&[1.0, 2.0], &[1.0, 2.0]).is_none());
        assert!(pearson(&[1.0, 2.0, 3.0], &[1.0, 2.0]).is_none());
        assert!(pearson(&[1.0, f64::NAN, 3.0], &[1.0, 2.0, 3.0]).is_none());
        assert!(pearson(&[1.0, 2.0, f64::INFINITY], &[1.0, 2.0, 3.0]).is_none());
    }

    #[test]
    fn pair_helper_agrees_with_slice_helper() {
        let pairs = [(1.0, 2.0), (2.0, 4.0), (3.0, 7.0)];
        let xs = [1.0, 2.0, 3.0];
        let ys = [2.0, 4.0, 7.0];
        assert_eq!(pearson_pairs(&pairs), pearson(&xs, &ys));
    }

    #[test]
    fn strength_buckets() {
        assert_eq!(strength(0.1), CorrelationStrength::None);
        assert_eq!(strength(-0.3), CorrelationStrength::Weak);
        assert_eq!(strength(0.5), CorrelationStrength::Moderate);
        assert_eq!(strength(-0.9), CorrelationStrength::Strong);
        assert_eq!(strength(f64::NAN), CorrelationStrength::None);
        assert_eq!(strength(f64::INFINITY), CorrelationStrength::None);
    }

    #[test]
    fn small_samples_are_not_reported_as_correlations() {
        let small: Vec<(f64, f64)> = (0..13).map(|i| (f64::from(i), f64::from(i))).collect();
        assert!(pearson_pairs(&small).is_some());
        assert!(pearson_pairs_reliable(&small).is_none());
        assert_eq!(
            correlation_confidence(small.len()),
            CorrelationConfidence::Insufficient
        );
        let enough: Vec<(f64, f64)> = (0..14).map(|i| (f64::from(i), f64::from(i))).collect();
        assert!(pearson_pairs_reliable(&enough).is_some());
        assert_eq!(correlation_confidence(14), CorrelationConfidence::Low);
        assert_eq!(correlation_confidence(21), CorrelationConfidence::Medium);
        assert_eq!(correlation_confidence(30), CorrelationConfidence::High);
    }
}
