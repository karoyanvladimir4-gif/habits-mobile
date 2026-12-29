use habits_domain::{DomainError, RepositoryError};
use thiserror::Error;

use crate::ports::BackupError;

/// Failure of a use case. Adapters are wrapped so callers see one stable type.
#[derive(Debug, Error)]
pub enum AppError {
    #[error(transparent)]
    Domain(#[from] DomainError),

    #[error(transparent)]
    Repository(#[from] RepositoryError),

    #[error(transparent)]
    Backup(#[from] BackupError),

    #[error("not found: {0}")]
    NotFound(String),

    #[error("invalid operation: {0}")]
    InvalidOperation(String),

    #[error("report export failed: {0}")]
    Report(String),
}

impl AppError {
    #[must_use]
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::InvalidOperation(message.into())
    }

    /// User-facing Russian text for the toast area. Technical details are kept
    /// for logs, not shown as-is in the UI.
    #[must_use]
    pub fn user_message(&self) -> String {
        match self {
            Self::Domain(error) => domain_message(error),
            Self::Repository(error) => repository_message(error),
            Self::Backup(error) => error.to_string(),
            Self::NotFound(_) => {
                "Запись не найдена. Возможно, она уже изменена или удалена.".to_owned()
            }
            Self::InvalidOperation(message) => message.clone(),
            Self::Report(message) => format!("Не удалось сохранить отчёт: {message}"),
        }
    }
}

fn domain_message(error: &DomainError) -> String {
    match error {
        DomainError::EmptyField { field } => match *field {
            "habit name" => "Введите название привычки".to_owned(),
            "activity" => "Укажите, чем вы занимались".to_owned(),
            "journal content" => "Введите текст записи".to_owned(),
            "unit" => "Укажите единицу измерения, например «раз»".to_owned(),
            other => format!("Заполните обязательное поле ({other})"),
        },
        DomainError::TextTooLong { field, max } => {
            if *field == "tag" {
                format!("Слишком длинный тег: максимум {max} символов")
            } else {
                format!("Слишком длинный текст: максимум {max} символов")
            }
        }
        DomainError::TooManyItems { field, max } => {
            if *field == "tags" {
                format!("Слишком много тегов: максимум {max}")
            } else {
                format!("Слишком много элементов: максимум {max}")
            }
        }
        DomainError::InvalidRating(_) => "Оценка должна быть от 1 до 5".to_owned(),
        DomainError::InvalidAmount => "Значение должно быть положительным числом".to_owned(),
        DomainError::InvalidMinutes(_) => "Минуты должны быть от 1 до 1440".to_owned(),
        DomainError::InvalidDateRange { .. } => "Некорректный диапазон дат".to_owned(),
        DomainError::InvalidSchedule(message) | DomainError::InvalidSetting(message) => {
            message.clone()
        }
        DomainError::InvalidColor => "Некорректный цвет (нужен формат #RRGGBB)".to_owned(),
        DomainError::InvalidSleepDuration => {
            "Сон должен длиться от 1 минуты до 24 часов".to_owned()
        }
        DomainError::InvalidSleepWindow => {
            "Время подъёма должно быть позже времени отхода ко сну".to_owned()
        }
        DomainError::InvalidUtcOffset(_) => "Некорректный часовой пояс".to_owned(),
    }
}

fn repository_message(error: &RepositoryError) -> String {
    match error {
        RepositoryError::NotFound { .. } => "Запись не найдена".to_owned(),
        RepositoryError::Conflict { detail, .. } => {
            format!("Конфликт данных: {detail}")
        }
        RepositoryError::Integrity(detail) => {
            format!("Проверка целостности базы не пройдена: {detail}")
        }
        RepositoryError::Storage(detail) => {
            format!("Ошибка базы данных: {detail}")
        }
    }
}

pub type AppResult<T> = Result<T, AppError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_habit_name_has_a_russian_hint() {
        let error = AppError::Domain(DomainError::EmptyField {
            field: "habit name",
        });
        assert_eq!(error.user_message(), "Введите название привычки");
    }

    #[test]
    fn technical_repository_detail_is_wrapped() {
        let error = AppError::Repository(RepositoryError::Storage("disk full".into()));
        assert!(error.user_message().starts_with("Ошибка базы данных:"));
    }
}
