//! Analytics layer.
//!
//! Everything here is pure: no database, no UI, no global state. Functions
//! take domain values and return deterministic summaries, which makes the
//! algorithms easy to test and safe to run on a background thread.

pub mod achievements;
pub mod correlation;
pub mod effectiveness;
pub mod habit_stats;
pub mod productivity;
pub mod recommendations;
pub mod sleep_stats;
pub mod stats;
pub mod summary;
pub mod time_distribution;
pub mod trend;

pub use achievements::{
    Achievement, AchievementCode, AchievementInputs, AchievementTier, achievement_tier,
};
pub use effectiveness::{
    EffectivenessBand, EffectivenessInputs, EffectivenessScore, EffectivenessWeights,
    effectiveness_score,
};
pub use habit_stats::{HabitStats, habit_stats};
pub use productivity::{
    PRODUCTIVITY_NORM, ProductivityBand, ProductivityInputs, ProductivityScore,
    ProductivityWeights, productivity_score,
};
pub use recommendations::{
    Recommendation, RecommendationCode, RecommendationContext, recommendations,
};
pub use sleep_stats::{SleepStats, sleep_stats};
pub use time_distribution::{TimeDistribution, time_distribution};
