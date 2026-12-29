//! Explainable daily productivity score (0..=100).
//!
//! The score is a weighted average of the components that actually have data:
//! habit completion, useful-vs-wasted time and sleep adequacy. Missing
//! components do not drag the score down; the remaining weights are
//! re-normalised instead.

use serde::{Deserialize, Serialize};

/// Raw inputs of a single day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ProductivityInputs {
    pub due_habits: u32,
    pub completed_habits: u32,
    pub useful_minutes: u32,
    pub neutral_minutes: u32,
    pub wasted_minutes: u32,
    /// `None` when no sleep record exists for the day.
    pub sleep_minutes: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ProductivityWeights {
    pub habits: f64,
    pub time: f64,
    pub sleep: f64,
}

impl Default for ProductivityWeights {
    fn default() -> Self {
        Self {
            habits: 0.5,
            time: 0.3,
            sleep: 0.2,
        }
    }
}

impl ProductivityWeights {
    #[must_use]
    pub fn normalised(self) -> Self {
        let sum = (self.habits + self.time + self.sleep).max(f64::EPSILON);
        Self {
            habits: self.habits / sum,
            time: self.time / sum,
            sleep: self.sleep / sum,
        }
    }
}

/// Start of the "norm" band on the 0..=100 scale (the scale tick).
pub const PRODUCTIVITY_NORM: f64 = 60.0;

/// Qualitative band of an average productivity score (0..=100).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProductivityBand {
    /// Below 40 — low.
    Low,
    /// 40..60 — below the norm.
    BelowNorm,
    /// 60..75 — the norm.
    Norm,
    /// 75..90 — good.
    Good,
    /// 90 and above — excellent.
    Ideal,
}

impl ProductivityBand {
    #[must_use]
    pub fn from_value(value: f64) -> Self {
        if value.is_nan() || value < 40.0 {
            Self::Low
        } else if value < 60.0 {
            Self::BelowNorm
        } else if value < 75.0 {
            Self::Norm
        } else if value < 90.0 {
            Self::Good
        } else {
            Self::Ideal
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ProductivityScore {
    /// Weighted total in `0..=100`.
    pub total: f64,
    pub habit_component: Option<f64>,
    pub time_component: Option<f64>,
    pub sleep_component: Option<f64>,
}

impl ProductivityScore {
    #[must_use]
    pub fn has_data(&self) -> bool {
        self.habit_component.is_some()
            || self.time_component.is_some()
            || self.sleep_component.is_some()
    }
}

const OPTIMAL_SLEEP_MIN: f64 = 7.0 * 60.0;
const OPTIMAL_SLEEP_MAX: f64 = 9.0 * 60.0;

/// Sleep adequacy in `0..=100`: full score inside the 7-9 hour window and a
/// linear falloff outside of it.
#[must_use]
pub fn sleep_component(minutes: u32) -> f64 {
    let minutes = f64::from(minutes);
    if (OPTIMAL_SLEEP_MIN..=OPTIMAL_SLEEP_MAX).contains(&minutes) {
        return 100.0;
    }
    if minutes < OPTIMAL_SLEEP_MIN {
        return (minutes / OPTIMAL_SLEEP_MIN * 100.0).clamp(0.0, 100.0);
    }
    (100.0 - (minutes - OPTIMAL_SLEEP_MAX) / 3.0).clamp(0.0, 100.0)
}

#[must_use]
pub fn productivity_score(
    inputs: ProductivityInputs,
    weights: ProductivityWeights,
) -> ProductivityScore {
    let habit_component = if inputs.due_habits > 0 {
        #[allow(clippy::cast_precision_loss)]
        let ratio = f64::from(inputs.completed_habits.min(inputs.due_habits))
            / f64::from(inputs.due_habits);
        Some((ratio * 100.0).clamp(0.0, 100.0))
    } else {
        None
    };

    let tracked = inputs.useful_minutes + inputs.neutral_minutes + inputs.wasted_minutes;
    let time_component = if tracked > 0 {
        #[allow(clippy::cast_precision_loss)]
        let score = (f64::from(inputs.useful_minutes) + 0.5 * f64::from(inputs.neutral_minutes))
            / f64::from(tracked)
            * 100.0;
        Some(score.clamp(0.0, 100.0))
    } else {
        None
    };

    let sleep_component = inputs.sleep_minutes.map(sleep_component);

    let weights = weights.normalised();
    let mut weighted_sum = 0.0;
    let mut weight_sum = 0.0;
    for (weight, component) in [
        (weights.habits, habit_component),
        (weights.time, time_component),
        (weights.sleep, sleep_component),
    ] {
        if let Some(component) = component {
            weighted_sum += weight * component;
            weight_sum += weight;
        }
    }

    let total = if weight_sum > 0.0 {
        (weighted_sum / weight_sum).clamp(0.0, 100.0)
    } else {
        0.0
    };

    ProductivityScore {
        total,
        habit_component,
        time_component,
        sleep_component,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn perfect_day_scores_one_hundred() {
        let inputs = ProductivityInputs {
            due_habits: 3,
            completed_habits: 3,
            useful_minutes: 300,
            neutral_minutes: 0,
            wasted_minutes: 0,
            sleep_minutes: Some(8 * 60),
        };
        let score = productivity_score(inputs, ProductivityWeights::default());
        assert!(approx(score.total, 100.0));
        assert!(score.has_data());
    }

    #[test]
    fn empty_day_scores_zero_without_components() {
        let score = productivity_score(
            ProductivityInputs::default(),
            ProductivityWeights::default(),
        );
        assert!(approx(score.total, 0.0));
        assert!(!score.has_data());
    }

    #[test]
    fn missing_components_are_renormalised() {
        let inputs = ProductivityInputs {
            due_habits: 2,
            completed_habits: 1,
            sleep_minutes: Some(6 * 60),
            ..ProductivityInputs::default()
        };
        let score = productivity_score(inputs, ProductivityWeights::default());
        // Only habits (50) and sleep (85.7) contribute.
        assert!(score.time_component.is_none());
        assert!(score.total > 50.0 && score.total < 100.0);
    }

    #[test]
    fn sleep_score_prefers_seven_to_nine_hours() {
        assert!(approx(sleep_component(8 * 60), 100.0));
        assert!(approx(sleep_component(7 * 60), 100.0));
        assert!(sleep_component(5 * 60) < sleep_component(6 * 60));
        assert!(sleep_component(11 * 60) < sleep_component(9 * 60));
    }

    #[test]
    fn time_score_penalises_wasted_time_more_than_neutral() {
        let base = ProductivityInputs {
            useful_minutes: 60,
            neutral_minutes: 60,
            ..ProductivityInputs::default()
        };
        let neutral = productivity_score(base, ProductivityWeights::default())
            .time_component
            .unwrap();
        let wasted = productivity_score(
            ProductivityInputs {
                neutral_minutes: 0,
                wasted_minutes: 60,
                ..base
            },
            ProductivityWeights::default(),
        )
        .time_component
        .unwrap();
        assert!(neutral > wasted);
        assert!(approx(neutral, 75.0));
        assert!(approx(wasted, 50.0));
    }

    #[test]
    fn bands_cover_the_whole_scale_without_gaps() {
        assert_eq!(ProductivityBand::from_value(0.0), ProductivityBand::Low);
        assert_eq!(ProductivityBand::from_value(39.99), ProductivityBand::Low);
        assert_eq!(
            ProductivityBand::from_value(40.0),
            ProductivityBand::BelowNorm
        );
        assert_eq!(
            ProductivityBand::from_value(59.99),
            ProductivityBand::BelowNorm
        );
        assert_eq!(ProductivityBand::from_value(60.0), ProductivityBand::Norm);
        assert_eq!(ProductivityBand::from_value(74.99), ProductivityBand::Norm);
        assert_eq!(ProductivityBand::from_value(75.0), ProductivityBand::Good);
        assert_eq!(ProductivityBand::from_value(89.99), ProductivityBand::Good);
        assert_eq!(ProductivityBand::from_value(90.0), ProductivityBand::Ideal);
        assert_eq!(ProductivityBand::from_value(100.0), ProductivityBand::Ideal);
        assert_eq!(
            ProductivityBand::from_value(f64::NAN),
            ProductivityBand::Low
        );
        assert!((PRODUCTIVITY_NORM - 60.0).abs() < f64::EPSILON);
    }

    #[test]
    fn completed_habits_cannot_exceed_due() {
        let inputs = ProductivityInputs {
            due_habits: 1,
            completed_habits: 10,
            ..ProductivityInputs::default()
        };
        let score = productivity_score(inputs, ProductivityWeights::default());
        assert!(approx(score.habit_component.unwrap(), 100.0));
    }
}
