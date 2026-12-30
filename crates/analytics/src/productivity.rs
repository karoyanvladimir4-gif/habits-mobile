//! Explainable daily productivity score (0..=100).
//!
//! The score is a weighted average of the components that actually have
//! enough data: habit completion, useful-vs-wasted time and sleep adequacy.
//! Missing or too-small components are reported as `None` and the remaining
//! weights are re-normalised; a single minute of tracking never masquerades as
//! a perfect day.

use serde::{Deserialize, Serialize};

/// Raw inputs of a single day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ProductivityInputs {
    pub due_habits: u32,
    pub completed_habits: u32,
    pub useful_minutes: u32,
    pub neutral_minutes: u32,
    pub wasted_minutes: u32,
    /// `None` when no sleep record exists for the day. Callers pass actual
    /// sleep minutes (time in bed minus latency/awakenings).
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
        let clean = |value: f64| {
            if value.is_finite() && value > 0.0 {
                value
            } else {
                0.0
            }
        };
        let habits = clean(self.habits);
        let time = clean(self.time);
        let sleep = clean(self.sleep);
        let sum = habits + time + sleep;
        if !sum.is_finite() || sum <= f64::EPSILON {
            return Self {
                habits: 0.0,
                time: 0.0,
                sleep: 0.0,
            };
        }
        Self {
            habits: habits / sum,
            time: time / sum,
            sleep: sleep / sum,
        }
    }
}

/// Start of the "norm" band on the 0..=100 scale (the scale tick).
pub const PRODUCTIVITY_NORM: f64 = 60.0;

/// Minimum tracked time before the time share is considered meaningful.
/// Below this threshold the time component is `None`, not a misleading 100%.
pub const MIN_TRACKED_MINUTES_FOR_SCORE: u32 = 15;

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
        if !value.is_finite() || value < 40.0 {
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
/// Falloff after 9h lasts 3 hours: 12h of sleep scores 0.
const OVERSLEEP_FALLOFF_MINUTES: f64 = 3.0 * 60.0;

/// Sleep adequacy in `0..=100`: full score inside the 7-9 hour window and a
/// linear falloff outside of it. At 12 hours of sleep the component reaches 0.
#[must_use]
pub fn sleep_component(minutes: u32) -> f64 {
    let minutes = f64::from(minutes);
    if (OPTIMAL_SLEEP_MIN..=OPTIMAL_SLEEP_MAX).contains(&minutes) {
        return 100.0;
    }
    if minutes < OPTIMAL_SLEEP_MIN {
        return (minutes / OPTIMAL_SLEEP_MIN * 100.0).clamp(0.0, 100.0);
    }
    (100.0 * (1.0 - (minutes - OPTIMAL_SLEEP_MAX) / OVERSLEEP_FALLOFF_MINUTES)).clamp(0.0, 100.0)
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

    let tracked = inputs
        .useful_minutes
        .saturating_add(inputs.neutral_minutes)
        .saturating_add(inputs.wasted_minutes);
    let time_component = if tracked >= MIN_TRACKED_MINUTES_FOR_SCORE {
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

    let total = if weight_sum > 0.0 && weighted_sum.is_finite() {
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
    fn a_single_minute_of_time_is_not_a_perfect_day() {
        let score = productivity_score(
            ProductivityInputs {
                useful_minutes: 1,
                ..ProductivityInputs::default()
            },
            ProductivityWeights::default(),
        );
        assert!(score.time_component.is_none());
        assert!(!score.has_data());
        assert_eq!(score.total, 0.0);
    }

    #[test]
    fn sleep_score_prefers_seven_to_nine_hours_and_penalises_twelve_hours() {
        assert!(approx(sleep_component(8 * 60), 100.0));
        assert!(approx(sleep_component(7 * 60), 100.0));
        assert!(approx(sleep_component(9 * 60), 100.0));
        assert!(approx(
            sleep_component(10 * 60),
            100.0 * (1.0 - 60.0 / 180.0)
        ));
        assert!(sleep_component(5 * 60) < sleep_component(6 * 60));
        assert!(sleep_component(11 * 60) < sleep_component(9 * 60));
        assert!(approx(sleep_component(12 * 60), 0.0));
        assert!(approx(sleep_component(14 * 60), 0.0));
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
    fn non_finite_weights_do_not_poison_the_score() {
        let score = productivity_score(
            ProductivityInputs {
                due_habits: 1,
                completed_habits: 1,
                ..ProductivityInputs::default()
            },
            ProductivityWeights {
                habits: 1.0,
                time: f64::NAN,
                sleep: f64::INFINITY,
            },
        );
        assert!(approx(score.total, 100.0));
        let zero = productivity_score(
            ProductivityInputs {
                due_habits: 1,
                completed_habits: 1,
                ..ProductivityInputs::default()
            },
            ProductivityWeights {
                habits: 0.0,
                time: 0.0,
                sleep: 0.0,
            },
        );
        assert_eq!(zero.total, 0.0);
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
        assert_eq!(
            ProductivityBand::from_value(f64::INFINITY),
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
