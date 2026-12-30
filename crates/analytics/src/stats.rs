//! Small, dependency-free statistical helpers.
//!
//! Every helper rejects non-finite inputs instead of propagating NaN/Inf into
//! user-facing scores, charts and reports.

use std::f64::consts::TAU;

/// Arithmetic mean, `None` for an empty or non-finite slice.
#[must_use]
pub fn mean(values: &[f64]) -> Option<f64> {
    if values.is_empty() || values.iter().any(|value| !value.is_finite()) {
        return None;
    }
    let sum: f64 = values.iter().sum();
    let mean = sum / values.len() as f64;
    mean.is_finite().then_some(mean)
}

/// Population standard deviation, `None` for an empty or non-finite slice.
#[must_use]
pub fn stddev(values: &[f64]) -> Option<f64> {
    if values.is_empty() || values.iter().any(|value| !value.is_finite()) {
        return None;
    }
    let mean = mean(values)?;
    let variance = values
        .iter()
        .map(|value| (value - mean).powi(2))
        .sum::<f64>()
        / values.len() as f64;
    let result = variance.sqrt();
    result.is_finite().then_some(result)
}

/// Sample standard deviation (`n - 1`), `None` for fewer than two finite values.
#[must_use]
pub fn sample_stddev(values: &[f64]) -> Option<f64> {
    if values.len() < 2 || values.iter().any(|value| !value.is_finite()) {
        return None;
    }
    let mean = mean(values)?;
    let variance = values
        .iter()
        .map(|value| (value - mean).powi(2))
        .sum::<f64>()
        / (values.len() - 1) as f64;
    let result = variance.sqrt();
    result.is_finite().then_some(result)
}

/// Median with linear interpolation for even lengths.
#[must_use]
pub fn median(values: &[f64]) -> Option<f64> {
    percentile(values, 0.5)
}

/// Percentile (`p` in `0..=1`) using linear interpolation.
///
/// Returns `None` for empty/non-finite input or a non-finite `p`.
#[must_use]
pub fn percentile(values: &[f64], p: f64) -> Option<f64> {
    if values.is_empty() || !p.is_finite() || values.iter().any(|value| !value.is_finite()) {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let p = p.clamp(0.0, 1.0);
    let rank = p * (sorted.len() - 1) as f64;
    let lower = rank.floor() as usize;
    let upper = rank.ceil() as usize;
    if lower == upper {
        return Some(sorted[lower]);
    }
    let weight = rank - lower as f64;
    let value = sorted[lower] * (1.0 - weight) + sorted[upper] * weight;
    value.is_finite().then_some(value)
}

/// Length of the mean resultant vector for circular data in `0..=1`.
#[must_use]
pub fn circular_resultant_length(minutes: &[u32], period: f64) -> Option<f64> {
    let (sin_sum, cos_sum) = circular_components(minutes, period)?;
    Some(sin_sum.hypot(cos_sum).min(1.0))
}

/// Circular mean of clock minutes (`0..period`), e.g. bedtimes around midnight.
///
/// Returns `None` when the resultant vector is effectively zero: for antipodal
/// or uniformly spread samples the circular mean is undefined and must not be
/// replaced by an arbitrary floating-point artefact.
#[must_use]
pub fn circular_mean_minutes(minutes: &[u32], period: f64) -> Option<f64> {
    let (sin_sum, cos_sum) = circular_components(minutes, period)?;
    if sin_sum.hypot(cos_sum) < 1e-9 {
        return None;
    }
    let angle = sin_sum.atan2(cos_sum);
    Some(angle.rem_euclid(TAU) / TAU * period)
}

/// Circular standard deviation in minutes.
///
/// `None` means "undefined" (empty data or zero resultant). Callers that need
/// to distinguish "no observations" from "maximally spread" must check the
/// input length / resultant length explicitly.
#[must_use]
pub fn circular_stddev_minutes(minutes: &[u32], period: f64) -> Option<f64> {
    let (sin_sum, cos_sum) = circular_components(minutes, period)?;
    let resultant = sin_sum.hypot(cos_sum);
    if resultant < 1e-9 {
        return None;
    }
    let value = (-2.0 * resultant.min(1.0).ln()).max(0.0).sqrt() * period / TAU;
    value.is_finite().then_some(value)
}

fn circular_components(minutes: &[u32], period: f64) -> Option<(f64, f64)> {
    if minutes.is_empty() || !period.is_finite() || period <= 0.0 {
        return None;
    }
    let mut sin_sum = 0.0;
    let mut cos_sum = 0.0;
    for minute in minutes {
        let angle = f64::from(*minute) / period * TAU;
        sin_sum += angle.sin();
        cos_sum += angle.cos();
    }
    let n = minutes.len() as f64;
    Some((sin_sum / n, cos_sum / n))
}

/// Formats minutes as `H:MM`.
#[must_use]
pub fn format_minutes(minutes: u32) -> String {
    format!("{}:{:02}", minutes / 60, minutes % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn basic_statistics() {
        let values = [1.0, 2.0, 3.0, 4.0];
        assert!(approx(mean(&values).unwrap(), 2.5));
        assert!(approx(median(&values).unwrap(), 2.5));
        assert!(approx(stddev(&values).unwrap(), (1.25_f64).sqrt()));
        assert!(approx(
            sample_stddev(&values).unwrap(),
            (5.0_f64 / 3.0).sqrt()
        ));
        assert!(mean(&[]).is_none());
        assert!(sample_stddev(&[1.0]).is_none());
    }

    #[test]
    fn non_finite_values_are_rejected() {
        assert!(mean(&[f64::NAN]).is_none());
        assert!(mean(&[f64::INFINITY, 1.0]).is_none());
        assert!(stddev(&[1.0, f64::NAN]).is_none());
        assert!(percentile(&[1.0, 2.0, 3.0], f64::NAN).is_none());
        assert!(percentile(&[1.0, f64::NAN], 0.5).is_none());
    }

    #[test]
    fn percentiles_interpolate() {
        let values = [0.0, 10.0];
        assert!(approx(percentile(&values, 0.25).unwrap(), 2.5));
        assert!(approx(percentile(&values, 1.0).unwrap(), 10.0));
    }

    #[test]
    fn circular_mean_handles_midnight_wrap() {
        // 23:30 and 00:30 average to midnight, not to noon.
        let mean = circular_mean_minutes(&[23 * 60 + 30, 30], 1440.0).unwrap();
        assert!(mean < 60.0 || mean > 1380.0, "mean was {mean}");
    }

    #[test]
    fn circular_statistics_reject_antipodal_and_uniform_samples() {
        assert!(circular_mean_minutes(&[0, 720], 1440.0).is_none());
        assert!(circular_stddev_minutes(&[0, 720], 1440.0).is_none());
        assert!(circular_mean_minutes(&[0, 360, 720, 1080], 1440.0).is_none());
        assert!(circular_stddev_minutes(&[0, 360, 720, 1080], 1440.0).is_none());
        assert!(circular_resultant_length(&[0, 360, 720, 1080], 1440.0).unwrap() < 1e-9);
    }

    #[test]
    fn circular_stddev_is_small_for_close_times() {
        let close = circular_stddev_minutes(&[23 * 60, 23 * 60 + 20], 1440.0).unwrap();
        let far = circular_stddev_minutes(&[60, 9 * 60], 1440.0).unwrap();
        assert!(close < 30.0);
        assert!(far > close);
    }

    #[test]
    fn formatting_minutes() {
        assert_eq!(format_minutes(0), "0:00");
        assert_eq!(format_minutes(90), "1:30");
        assert_eq!(format_minutes(7 * 60 + 5), "7:05");
    }
}
