//! Correlation helpers used by insights and reports.

use crate::stats::{mean, stddev};

/// Pearson correlation coefficient.
///
/// Returns `None` when fewer than three paired observations are available or
/// when one of the series has no variance (the coefficient is undefined).
#[must_use]
pub fn pearson(xs: &[f64], ys: &[f64]) -> Option<f64> {
    if xs.len() != ys.len() || xs.len() < 3 {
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
    Some((covariance / (std_x * std_y)).clamp(-1.0, 1.0))
}

/// Pearson correlation over `(x, y)` pairs.
#[must_use]
pub fn pearson_pairs(pairs: &[(f64, f64)]) -> Option<f64> {
    let xs: Vec<f64> = pairs.iter().map(|(x, _)| *x).collect();
    let ys: Vec<f64> = pairs.iter().map(|(_, y)| *y).collect();
    pearson(&xs, &ys)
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
    fn guards_against_constant_series_and_short_input() {
        assert!(pearson(&[1.0, 1.0, 1.0], &[1.0, 2.0, 3.0]).is_none());
        assert!(pearson(&[1.0, 2.0], &[1.0, 2.0]).is_none());
        assert!(pearson(&[1.0, 2.0, 3.0], &[1.0, 2.0]).is_none());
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
    }
}
