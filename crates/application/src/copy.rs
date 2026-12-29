//! User-facing Russian copy for recommendations.
//!
//! Kept in one place so the Slint UI and exported reports say the same thing.

use habits_analytics::achievements::AchievementCode;
use habits_analytics::recommendations::{Recommendation, RecommendationCode};
use habits_analytics::stats::format_minutes;

/// Short badge title for an achievement.
#[must_use]
pub fn achievement_title(code: AchievementCode) -> &'static str {
    match code {
        AchievementCode::FirstHabit => "Первая привычка",
        AchievementCode::FirstCheck => "Первая отметка",
        AchievementCode::Streak7 => "Серия 7 дней",
        AchievementCode::Checks50 => "50 выполнений",
        AchievementCode::Journal5 => "5 записей",
        AchievementCode::JournalStreak7 => "Дневник 7 дней",
        AchievementCode::Sleep7 => "7 ночей сна",
        AchievementCode::Useful10Hours => "10 часов пользы",
        AchievementCode::Checks100 => "100 выполнений",
        AchievementCode::Journal30 => "30 записей",
        AchievementCode::Sleep30 => "30 ночей сна",
        AchievementCode::Streak30 => "Серия 30 дней",
    }
}

#[must_use]
pub fn recommendation_title(code: RecommendationCode) -> &'static str {
    match code {
        RecommendationCode::NoHabits => "Добавьте первую привычку",
        RecommendationCode::ShortSleep => "Сон короче 7 часов",
        RecommendationCode::Oversleeping => "Слишком долгий сон",
        RecommendationCode::IrregularSleep => "Нестабильное время сна",
        RecommendationCode::SleepProductivityLink => "Сон связан с продуктивностью",
        RecommendationCode::LowHabitCompletion => "Привычка выполняется редко",
        RecommendationCode::HighWastedTime => "Много бесполезного времени",
        RecommendationCode::LowJournaling => "Мало записей в дневнике",
        RecommendationCode::KeepItUp => "Хороший темп",
    }
}

#[must_use]
pub fn recommendation_message(recommendation: &Recommendation) -> String {
    let value = recommendation.value.unwrap_or(0.0);
    match recommendation.code {
        RecommendationCode::NoHabits => {
            "Начните с одной маленькой ежедневной привычки — её легко отметить и легко поддерживать."
                .to_owned()
        }
        RecommendationCode::ShortSleep => format!(
            "Средний сон за период — {}. Постарайтесь выделять 7–9 часов: это самый сильный фактор восстановления.",
            format_minutes(minutes(value))
        ),
        RecommendationCode::Oversleeping => format!(
            "Средний сон — {}. Если это не компенсация недосыпа, попробуйте стабильное время подъёма.",
            format_minutes(minutes(value))
        ),
        RecommendationCode::IrregularSleep => format!(
            "Время отхода ко сну сильно меняется (разброс ≈ {} мин). Фиксированный ритуал перед сном поможет засыпать легче.",
            value.round()
        ),
        RecommendationCode::SleepProductivityLink if value >= 0.0 => format!(
            "Есть заметная связь сна и продуктивности (r = {value:.2}). В дни после достаточного сна вы делаете больше."
        ),
        RecommendationCode::SleepProductivityLink => format!(
            "Больше сна в ваших данных связано с меньшей продуктивностью (r = {value:.2}). Проверьте качество сна, а не только длительность."
        ),
        RecommendationCode::LowHabitCompletion => format!(
            "«{}» выполнена примерно в {}% случаев. Уменьшите цель или выберите более гибкий график.",
            recommendation.subject.as_deref().unwrap_or("Привычка"),
            (value * 100.0).round()
        ),
        RecommendationCode::HighWastedTime => format!(
            "{}% учтённого времени бесполезно. Попробуйте ограничить отвлекающие занятия конкретным слотом.",
            (value * 100.0).round()
        ),
        RecommendationCode::LowJournaling => format!(
            "За период всего {} дн. с записями. Двух минут в конце дня достаточно, чтобы видеть закономерности.",
            value.round()
        ),
        RecommendationCode::KeepItUp => format!(
            "Средняя продуктивность {}/100. Продолжайте в том же духе и следите за сном.",
            value.round()
        ),
    }
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn minutes(value: f64) -> u32 {
    value.clamp(0.0, 1440.0).round() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recommendation(code: RecommendationCode, value: Option<f64>) -> Recommendation {
        Recommendation {
            code,
            priority: 3,
            subject: Some("Бег".to_owned()),
            value,
        }
    }

    #[test]
    fn every_code_has_a_title() {
        for code in [
            RecommendationCode::NoHabits,
            RecommendationCode::ShortSleep,
            RecommendationCode::Oversleeping,
            RecommendationCode::IrregularSleep,
            RecommendationCode::SleepProductivityLink,
            RecommendationCode::LowHabitCompletion,
            RecommendationCode::HighWastedTime,
            RecommendationCode::LowJournaling,
            RecommendationCode::KeepItUp,
        ] {
            assert_ne!(recommendation_title(code), "");
        }
    }

    #[test]
    fn messages_include_evidence() {
        let message = recommendation_message(&recommendation(
            RecommendationCode::LowHabitCompletion,
            Some(0.25),
        ));
        assert!(message.contains("Бег"));
        assert!(message.contains("25%"));
    }

    #[test]
    fn short_sleep_is_formatted_as_hours() {
        let message =
            recommendation_message(&recommendation(RecommendationCode::ShortSleep, Some(390.0)));
        assert!(message.contains("6:30"));
    }
}
