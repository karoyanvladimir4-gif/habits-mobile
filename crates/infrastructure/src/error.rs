use habits_domain::RepositoryError;

/// Translates a driver error into a transport-neutral repository error.
// Takes the error by value so it composes with `Result::map_err` at 70+ call
// sites; the body inspects it by reference.
#[allow(clippy::needless_pass_by_value)]
pub(crate) fn map_sqlite_error(error: rusqlite::Error) -> RepositoryError {
    match &error {
        rusqlite::Error::SqliteFailure(code, message) => match code.code {
            rusqlite::ErrorCode::ConstraintViolation => RepositoryError::Conflict {
                entity: "record",
                detail: message.clone().unwrap_or_else(|| error.to_string()),
            },
            rusqlite::ErrorCode::DatabaseCorrupt | rusqlite::ErrorCode::NotADatabase => {
                RepositoryError::Integrity(error.to_string())
            }
            _ => RepositoryError::Storage(error.to_string()),
        },
        _ => RepositoryError::Storage(error.to_string()),
    }
}

/// Wraps a serialisation/validation error raised while writing a row.
pub(crate) fn data_error<E: std::fmt::Display>(error: E) -> RepositoryError {
    RepositoryError::Storage(error.to_string())
}

/// Wraps a non-SQL error as a column conversion failure.
pub(crate) fn conversion_error<E>(error: E) -> rusqlite::Error
where
    E: std::error::Error + Send + Sync + 'static,
{
    rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(error))
}

/// Builds a conversion error from a plain message.
pub(crate) fn invalid_data(message: impl Into<String>) -> rusqlite::Error {
    conversion_error(std::io::Error::new(
        std::io::ErrorKind::InvalidData,
        message.into(),
    ))
}
