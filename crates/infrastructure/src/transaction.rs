//! Application-level unit of work backed by one SQLite transaction.
//!
//! Several repositories can take part in a single atomic operation (an import,
//! for example) without knowing about each other. The transaction connection is
//! registered in a thread-local slot keyed by database identity; repository
//! calls on the same thread join it instead of borrowing from the pool. When
//! the closure fails, everything is rolled back, so partially imported data
//! can never be committed.

use std::cell::RefCell;
use std::rc::Rc;

use habits_application::ports::UnitOfWork;
use habits_application::{AppError, AppResult};
use habits_domain::RepositoryError;
use rusqlite::Connection;

use crate::db::SqliteDatabase;
use crate::error::map_sqlite_error;

thread_local! {
    static ACTIVE_TRANSACTIONS: RefCell<Vec<(usize, Rc<RefCell<Connection>>)>> =
        const { RefCell::new(Vec::new()) };
}

/// Runs `operation` on the active transaction connection of `db_id`, if the
/// current thread has one. Returns `None` when the database has no active
/// transaction on this thread.
pub(crate) fn with_active_transaction<T>(
    db_id: usize,
    operation: impl FnOnce(&mut Connection) -> T,
) -> Option<T> {
    let connection = ACTIVE_TRANSACTIONS.with(|stack| {
        stack
            .borrow()
            .iter()
            .rev()
            .find(|(id, _)| *id == db_id)
            .map(|(_, connection)| Rc::clone(connection))
    })?;
    let mut borrowed = connection.borrow_mut();
    Some(operation(&mut borrowed))
}

fn has_active_transaction(db_id: usize) -> bool {
    ACTIVE_TRANSACTIONS.with(|stack| stack.borrow().iter().any(|(id, _)| *id == db_id))
}

/// Removes the thread-local registration even if the closure panics.
struct TransactionRegistration {
    db_id: usize,
}

impl Drop for TransactionRegistration {
    fn drop(&mut self) {
        ACTIVE_TRANSACTIONS.with(|stack| {
            let mut stack = stack.borrow_mut();
            if let Some(position) = stack.iter().rposition(|(id, _)| *id == self.db_id) {
                stack.remove(position);
            }
        });
    }
}

/// SQLite adapter for the application [`UnitOfWork`] port.
#[derive(Clone)]
pub struct SqliteUnitOfWork {
    db: SqliteDatabase,
}

impl SqliteUnitOfWork {
    #[must_use]
    pub fn new(db: SqliteDatabase) -> Self {
        Self { db }
    }
}

impl UnitOfWork for SqliteUnitOfWork {
    fn run(&self, operation: &mut dyn FnMut() -> AppResult<()>) -> AppResult<()> {
        run_in_transaction(&self.db, operation)
    }
}

fn run_in_transaction(
    db: &SqliteDatabase,
    operation: &mut dyn FnMut() -> AppResult<()>,
) -> AppResult<()> {
    let db_id = db.instance_id();
    if has_active_transaction(db_id) {
        // Nested call: join the outer transaction.
        return operation();
    }

    let mut borrowed = db.borrow_for_transaction()?;
    let conn = borrowed.take_connection()?;
    if let Err(error) = conn.execute_batch("BEGIN IMMEDIATE") {
        let mapped = map_sqlite_error(error);
        borrowed.put_connection_back(db, conn);
        return Err(AppError::Repository(mapped));
    }

    let shared = Rc::new(RefCell::new(conn));
    ACTIVE_TRANSACTIONS.with(|stack| stack.borrow_mut().push((db_id, Rc::clone(&shared))));
    let operation_result = {
        let _registration = TransactionRegistration { db_id };
        operation()
    };

    let Ok(cell) = Rc::try_unwrap(shared) else {
        return Err(AppError::Repository(RepositoryError::Storage(
            "transaction connection is still in use".to_owned(),
        )));
    };
    let conn = cell.into_inner();

    let outcome = match operation_result {
        Ok(()) => match conn.execute_batch("COMMIT") {
            Ok(()) => Ok(()),
            Err(error) => {
                let _ = conn.execute_batch("ROLLBACK");
                Err(AppError::Repository(map_sqlite_error(error)))
            }
        },
        Err(error) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(error)
        }
    };
    if !conn.is_autocommit() {
        let _ = conn.execute_batch("ROLLBACK");
    }
    borrowed.put_connection_back(db, conn);
    outcome
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use habits_application::ports::UnitOfWork;
    use habits_application::repositories::AppRepositories;
    use habits_domain::journal::JournalEntry;
    use habits_domain::ports::JournalRepository;

    use super::*;
    use crate::repositories::SqliteRepositories;

    fn entry(date: chrono::NaiveDate) -> JournalEntry {
        JournalEntry::new(date, "Запись", "Текст", None, &[], chrono::Utc::now()).unwrap()
    }

    #[test]
    fn failed_operation_rolls_back_every_repository() {
        let db = SqliteDatabase::open_in_memory().unwrap();
        let repos = SqliteRepositories::new(db.clone());
        let uow = SqliteUnitOfWork::new(db.clone());
        let first = entry(chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap());
        let second = entry(chrono::NaiveDate::from_ymd_opt(2026, 1, 2).unwrap());

        let result = uow.run(&mut || {
            repos.journal.upsert(&first)?;
            Err(AppError::invalid("stop here"))
        });
        assert!(result.is_err());
        assert!(repos.journal.find_by_date(first.date).unwrap().is_none());

        // A committed transaction persists both writes.
        uow.run(&mut || {
            repos.journal.upsert(&first)?;
            repos.journal.upsert(&second)?;
            Ok(())
        })
        .unwrap();
        assert!(repos.journal.find_by_date(first.date).unwrap().is_some());
        assert!(repos.journal.find_by_date(second.date).unwrap().is_some());
    }

    #[test]
    fn nested_transactions_join_the_outer_one() {
        let db = SqliteDatabase::open_in_memory().unwrap();
        let repos = SqliteRepositories::new(db.clone());
        let uow = SqliteUnitOfWork::new(db.clone());
        let first = entry(chrono::NaiveDate::from_ymd_opt(2026, 2, 1).unwrap());

        let result = uow.run(&mut || {
            repos.journal.upsert(&first)?;
            let inner = uow.run(&mut || Err(AppError::invalid("inner failure")));
            assert!(inner.is_err());
            // Swallowing the inner error keeps the outer transaction intact.
            Ok(())
        });
        assert!(result.is_ok());
        assert!(repos.journal.find_by_date(first.date).unwrap().is_some());
    }

    #[test]
    fn file_database_transaction_is_atomic_and_returns_connection_to_pool() {
        let dir = tempfile::tempdir().unwrap();
        let db = SqliteDatabase::open(dir.path().join("habits.sqlite")).unwrap();
        let repos = SqliteRepositories::new(db.clone());
        let uow = SqliteUnitOfWork::new(db.clone());
        let first = entry(chrono::NaiveDate::from_ymd_opt(2026, 3, 1).unwrap());

        uow.run(&mut || {
            repos.journal.upsert(&first)?;
            Err(AppError::invalid("abort"))
        })
        .unwrap_err();
        assert!(repos.journal.find_by_date(first.date).unwrap().is_none());
        assert!(db.pool.lock().unwrap().len() <= 1);
        // The database is still usable afterwards.
        assert_eq!(
            db.schema_version().unwrap(),
            crate::migrations::LATEST_SCHEMA_VERSION
        );
    }

    #[test]
    fn repositories_bundle_can_share_a_unit_of_work() {
        let db = SqliteDatabase::open_in_memory().unwrap();
        let sqlite = SqliteRepositories::new(db.clone());
        let repos = AppRepositories::new(
            Arc::new(sqlite.habits.clone()),
            Arc::new(sqlite.habit_entries.clone()),
            Arc::new(sqlite.sleep.clone()),
            Arc::new(sqlite.time_entries.clone()),
            Arc::new(sqlite.journal.clone()),
            Arc::new(sqlite.settings.clone()),
            Arc::new(sqlite.notifications.clone()),
        )
        .with_unit_of_work(Arc::new(SqliteUnitOfWork::new(db)));
        let first = entry(chrono::NaiveDate::from_ymd_opt(2026, 4, 1).unwrap());
        let outcome = repos.atomically(|| {
            repos.journal.upsert(&first)?;
            Err(AppError::invalid("rollback"))
        });
        assert!(outcome.is_err());
        assert!(repos.journal.find_by_date(first.date).unwrap().is_none());
    }
}
