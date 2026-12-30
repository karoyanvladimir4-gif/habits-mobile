//! Holistic day effectiveness score in `-1..=1`.
//!
//! Unlike the 0..=100 productivity score, this indicator is signed: negative
//! values mean the day is going worse than neutral (missed habits, wasted
//! time), `+0.4` is a normal day and `+1.0` is ideal. It takes four parts of
//! the day into account — habits, time, sleep and the diary (page, mood,
//! energy) — and only the parts that actually have data; the remaining
//! weights are re-normalised, so a missing component never drags the score
//! down on its own.

use serde::{Deserialize, Serialize};

/// The lowest possible value: nothing done, time wasted, no sleep, no diary.
pub const MIN_EFFECTIVENESS: f64 = -1.0;
/// A normal day (`норма`).
pub const NORM_EFFECTIVENESS: f64 = 0.4;
/// The ideal day.
pub const MAX_EFFECTIVENESS: f64 = 1.0;

/// Raw inputs of a single day.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct EffectivenessInputs {
    pub due_habits: u32,
    pub completed_habits: u32,
    pub useful_minutes: u32,
    pub neutral_minutes: u32,
    pub wasted_minutes: u32,
    /// `None` when no night sleep was recorded for the day.
    pub sleep_minutes: Option<u32>,
    /// Sleep goal in minutes; `0` turns the sleep part off.
    pub sleep_goal_minutes: u32,
    pub has_journal: bool,
    /// Diary mood rating `1..=5`.
    pub mood: Option<u8>,
    /// Diary energy rating `1..=5`.
    pub energy: Option<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EffectivenessWeights {
    pub habits: f64,
    pub time: f64,
    pub sleep: f64,
    pub diary: f64,
}

impl Default for EffectivenessWeights {
    fn default() -> Self {
        Self {
            habits: 0.35,
            time: 0.30,
            sleep: 0.20,
            diary: 0.15,
        }
    }
}

impl EffectivenessWeights {
    #[must_use]
    pub fn normalised(self) -> Self {
        let sum = (self.habits + self.time + self.sleep + self.diary).max(f64::EPSILON);
        Self {
            habits: self.habits / sum,
            time: self.time / sum,
            sleep: self.sleep / sum,
            diary: self.diary / sum,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EffectivenessScore {
    /// Weighted total in `-1..=1`; `0.0` when `had_data` is false.
    pub total: f64,
    /// Whether at least one component had data.
    pub had_data: bool,
    pub habit_component: Option<f64>,
    pub time_component: Option<f64>,
    pub sleep_component: Option<f64>,
    pub diary_component: Option<f64>,
}

/// Qualitative band of the score; `Norm` contains the `0.4` reference point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EffectivenessBand {
    Low,
    BelowNorm,
    Norm,
    Good,
    Ideal,
}

impl EffectivenessBand {
    #[must_use]
    pub fn from_value(value: f64) -> Self {
        if !value.is_finite() || value < -0.5 {
            Self::Low
        } else if value < 0.2 {
            Self::BelowNorm
        } else if value < 0.6 {
            Self::Norm
        } else if value < 0.85 {
            Self::Good
        } else {
            Self::Ideal
        }
    }
}

/// Habits: `-1` when nothing due was done, `+1` when everything was done.
#[must_use]
pub fn habit_component(completed: u32, due: u32) -> Option<f64> {
    if due == 0 {
        return None;
    }
    #[allow(clippy::cast_precision_loss)]
    let ratio = f64::from(completed.min(due)) / f64::from(due);
    Some((2.0 * ratio - 1.0).clamp(-1.0, 1.0))
}

/// Time: `(useful - wasted) / tracked`; neutral time counts as zero.
#[must_use]
pub fn time_component(
    useful_minutes: u32,
    neutral_minutes: u32,
    wasted_minutes: u32,
) -> Option<f64> {
    let tracked =
        u64::from(useful_minutes) + u64::from(neutral_minutes) + u64::from(wasted_minutes);
    if tracked == 0 {
        return None;
    }
    #[allow(clippy::cast_precision_loss)]
    let value = (f64::from(useful_minutes) - f64::from(wasted_minutes)) / tracked as f64;
    Some(value.clamp(-1.0, 1.0))
}

/// Sleep: `+1` at the goal, `-1` for zero sleep and symmetric penalty for
/// oversleeping (1.5× goal is neutral, 2× goal and above is `-1`).
#[must_use]
pub fn sleep_component(minutes: Option<u32>, goal_minutes: u32) -> Option<f64> {
    let minutes = minutes?;
    if goal_minutes == 0 {
        return None;
    }
    #[allow(clippy::cast_precision_loss)]
    let ratio = f64::from(minutes) / f64::from(goal_minutes);
    let value = if ratio <= 1.0 {
        2.0 * ratio - 1.0
    } else {
        1.0 - 2.0 * (ratio - 1.0)
    };
    Some(value.clamp(-1.0, 1.0))
}

/// Diary: average of the page written (`+1`), mood and energy (`-1..=1`).
#[must_use]
pub fn diary_component(has_journal: bool, mood: Option<u8>, energy: Option<u8>) -> Option<f64> {
    if !has_journal && mood.is_none() && energy.is_none() {
        return None;
    }
    let mut sum = 0.0;
    let mut count = 0.0;
    if has_journal {
        sum += 1.0;
        count += 1.0;
    }
    let rating = |value: u8| (f64::from(value.clamp(1, 5)) - 3.0) / 2.0;
    if let Some(mood) = mood {
        sum += rating(mood);
        count += 1.0;
    }
    if let Some(energy) = energy {
        sum += rating(energy);
        count += 1.0;
    }
    if count == 0.0 {
        return None;
    }
    Some((sum / count).clamp(-1.0, 1.0))
}

/// Weighted average of the available components, in `-1..=1`.
#[must_use]
pub fn effectiveness_score(
    inputs: &EffectivenessInputs,
    weights: EffectivenessWeights,
) -> EffectivenessScore {
    let habit_component = habit_component(inputs.completed_habits, inputs.due_habits);
    let time_component = time_component(
        inputs.useful_minutes,
        inputs.neutral_minutes,
        inputs.wasted_minutes,
    );
    let sleep_component = sleep_component(inputs.sleep_minutes, inputs.sleep_goal_minutes);
    let diary_component = diary_component(inputs.has_journal, inputs.mood, inputs.energy);

    let weights = weights.normalised();
    let mut weighted_sum = 0.0;
    let mut weight_sum = 0.0;
    for (weight, component) in [
        (weights.habits, habit_component),
        (weights.time, time_component),
        (weights.sleep, sleep_component),
        (weights.diary, diary_component),
    ] {
        if let Some(component) = component {
            weighted_sum += weight * component;
            weight_sum += weight;
        }
    }
    let had_data = weight_sum > 0.0;
    let total = if had_data {
        (weighted_sum / weight_sum).clamp(MIN_EFFECTIVENESS, MAX_EFFECTIVENESS)
    } else {
        0.0
    };
    EffectivenessScore {
        total,
        had_data,
        habit_component,
        time_component,
        sleep_component,
        diary_component,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    fn ideal_inputs() -> EffectivenessInputs {
        EffectivenessInputs {
            due_habits: 4,
            completed_habits: 4,
            useful_minutes: 120,
            neutral_minutes: 0,
            wasted_minutes: 0,
            sleep_minutes: Some(480),
            sleep_goal_minutes: 480,
            has_journal: true,
            mood: Some(5),
            energy: Some(5),
        }
    }

    #[test]
    fn ideal_day_scores_one() {
        let score = effectiveness_score(&ideal_inputs(), EffectivenessWeights::default());
        assert!(score.had_data);
        assert!(approx(score.total, 1.0), "total = {}", score.total);
        assert_eq!(
            EffectivenessBand::from_value(score.total),
            EffectivenessBand::Ideal
        );
        assert!(approx(score.habit_component.unwrap(), 1.0));
        assert!(approx(score.time_component.unwrap(), 1.0));
        assert!(approx(score.sleep_component.unwrap(), 1.0));
        assert!(approx(score.diary_component.unwrap(), 1.0));
    }

    #[test]
    fn worst_day_scores_minus_one() {
        let inputs = EffectivenessInputs {
            due_habits: 4,
            completed_habits: 0,
            useful_minutes: 0,
            neutral_minutes: 0,
            wasted_minutes: 90,
            sleep_minutes: None,
            sleep_goal_minutes: 480,
            has_journal: false,
            mood: None,
            energy: None,
        };
        let score = effectiveness_score(&inputs, EffectivenessWeights::default());
        assert!(approx(score.total, -1.0), "total = {}", score.total);
        assert_eq!(
            EffectivenessBand::from_value(score.total),
            EffectivenessBand::Low
        );
        assert!(score.sleep_component.is_none());
        assert!(score.diary_component.is_none());
    }

    #[test]
    fn normal_day_lands_around_norm() {
        let inputs = EffectivenessInputs {
            due_habits: 5,
            completed_habits: 4,
            useful_minutes: 120,
            neutral_minutes: 60,
            wasted_minutes: 20,
            sleep_minutes: Some(420),
            sleep_goal_minutes: 480,
            has_journal: true,
            mood: Some(4),
            energy: Some(3),
        };
        let score = effectiveness_score(&inputs, EffectivenessWeights::default());
        assert!(approx(score.habit_component.unwrap(), 0.6));
        assert!(approx(score.time_component.unwrap(), 0.5));
        assert!(approx(score.sleep_component.unwrap(), 0.75));
        assert!(approx(score.diary_component.unwrap(), 0.5));
        // 0.35*0.6 + 0.30*0.5 + 0.20*0.75 + 0.15*0.5 = 0.585
        assert!(
            score.total > NORM_EFFECTIVENESS && score.total < 0.6,
            "total = {}",
            score.total
        );
        assert_eq!(
            EffectivenessBand::from_value(score.total),
            EffectivenessBand::Norm
        );
        assert_eq!(
            EffectivenessBand::from_value(NORM_EFFECTIVENESS),
            EffectivenessBand::Norm
        );
    }

    #[test]
    fn missing_components_are_renormalised() {
        let inputs = EffectivenessInputs {
            due_habits: 2,
            completed_habits: 2,
            ..EffectivenessInputs::default()
        };
        let score = effectiveness_score(&inputs, EffectivenessWeights::default());
        assert!(score.had_data);
        assert!(approx(score.total, 1.0));
        assert!(score.time_component.is_none());
        assert!(score.sleep_component.is_none());
        assert!(score.diary_component.is_none());
    }

    #[test]
    fn empty_day_has_no_data() {
        let score = effectiveness_score(
            &EffectivenessInputs::default(),
            EffectivenessWeights::default(),
        );
        assert!(!score.had_data);
        assert!(approx(score.total, 0.0));
    }

    #[test]
    fn components_map_their_ranges() {
        assert!(habit_component(0, 0).is_none());
        assert!(approx(habit_component(0, 3).unwrap(), -1.0));
        assert!(approx(habit_component(2, 3).unwrap(), 1.0 / 3.0));
        assert!(approx(habit_component(4, 3).unwrap(), 1.0));

        assert!(time_component(0, 0, 0).is_none());
        assert!(approx(time_component(60, 30, 10).unwrap(), 0.5));
        assert!(approx(time_component(0, 40, 40).unwrap(), -0.5));
        assert!(approx(time_component(0, 0, 45).unwrap(), -1.0));

        assert!(sleep_component(None, 480).is_none());
        assert!(sleep_component(Some(480), 0).is_none());
        assert!(approx(sleep_component(Some(480), 480).unwrap(), 1.0));
        assert!(approx(sleep_component(Some(240), 480).unwrap(), 0.0));
        assert!(approx(sleep_component(Some(120), 480).unwrap(), -0.5));
        assert!(approx(sleep_component(Some(720), 480).unwrap(), 0.0));
        assert!(approx(sleep_component(Some(960), 480).unwrap(), -1.0));
        assert!(approx(sleep_component(Some(1440), 480).unwrap(), -1.0));
        assert!(approx(sleep_component(Some(0), 480).unwrap(), -1.0));

        assert!(diary_component(false, None, None).is_none());
        assert!(approx(diary_component(true, None, None).unwrap(), 1.0));
        assert!(approx(
            diary_component(true, Some(3), Some(3)).unwrap(),
            1.0 / 3.0
        ));
        assert!(approx(
            diary_component(true, Some(5), Some(5)).unwrap(),
            1.0
        ));
        assert!(approx(diary_component(false, Some(1), None).unwrap(), -1.0));
    }

    #[test]
    fn bands_follow_the_reference_scale() {
        assert_eq!(EffectivenessBand::from_value(-1.0), EffectivenessBand::Low);
        assert_eq!(EffectivenessBand::from_value(-0.51), EffectivenessBand::Low);
        assert_eq!(
            EffectivenessBand::from_value(-0.5),
            EffectivenessBand::BelowNorm
        );
        assert_eq!(
            EffectivenessBand::from_value(0.19),
            EffectivenessBand::BelowNorm
        );
        assert_eq!(EffectivenessBand::from_value(0.2), EffectivenessBand::Norm);
        assert_eq!(EffectivenessBand::from_value(0.4), EffectivenessBand::Norm);
        assert_eq!(EffectivenessBand::from_value(0.59), EffectivenessBand::Norm);
        assert_eq!(EffectivenessBand::from_value(0.6), EffectivenessBand::Good);
        assert_eq!(EffectivenessBand::from_value(0.84), EffectivenessBand::Good);
        assert_eq!(
            EffectivenessBand::from_value(0.85),
            EffectivenessBand::Ideal
        );
        assert_eq!(EffectivenessBand::from_value(1.0), EffectivenessBand::Ideal);
        assert_eq!(
            EffectivenessBand::from_value(f64::NAN),
            EffectivenessBand::Low
        );
        assert_eq!(
            EffectivenessBand::from_value(f64::INFINITY),
            EffectivenessBand::Low
        );
    }
}
