use std::str::FromStr;

use std::collections::BTreeMap;

use habits_domain::habit::{
    Habit, HabitChange, HabitDirection, HabitReminder, HabitSchedule, HabitScheduleVersion,
    HabitSubtask,
};
use habits_domain::ids::HabitId;
use habits_domain::ports::{HabitRepository, RepoResult};
use habits_domain::values::{HabitName, TargetAmount};
use rusqlite::{OptionalExtension, Row, params};

use crate::codec;
use crate::db::SqliteDatabase;
use crate::error::{conversion_error, data_error, invalid_data, map_sqlite_error};

const COLUMNS: &str = "id, name, description, category, schedule_json, target, unit, color, \
                       reminder_time, created_at, archived_at, pinned, paused_until, goal_total, \
                       challenge_days, min_amount, stretch_amount, goal_deadline, sort_order, \
                       negative, routine, subtasks_json, next_habit_id, weekday_targets_json, icon, \
                       start_date, end_date, direction, motivation, cue, if_then, reminders_json, \
                       updated_at, paused_from";

#[derive(Clone)]
pub struct SqliteHabitRepository {
    db: SqliteDatabase,
}

impl SqliteHabitRepository {
    #[must_use]
    pub const fn new(db: SqliteDatabase) -> Self {
        Self { db }
    }
}

fn row_to_habit(row: &Row<'_>) -> rusqlite::Result<Habit> {
    let reminder: Option<String> = row.get(8)?;
    let archived_at: Option<String> = row.get(10)?;
    let paused_until: Option<String> = row.get(12)?;
    let paused_from: Option<String> = row.get(33)?;
    let challenge: Option<i64> = row.get(14)?;
    let goal_deadline: Option<String> = row.get(17)?;
    let next_habit: Option<String> = row.get(22)?;
    let subtasks_json: String = row.get(21)?;
    let weekday_json: String = row.get(23)?;
    let start_date: Option<String> = row.get(25)?;
    let end_date: Option<String> = row.get(26)?;
    let direction: String = row.get(27)?;
    let reminders_json: String = row.get(31)?;
    let updated_at: Option<String> = row.get(32)?;
    let created_at = codec::instant_from_db(&row.get::<_, String>(9)?).map_err(conversion_error)?;
    Ok(Habit {
        id: HabitId::from_str(&row.get::<_, String>(0)?).map_err(conversion_error)?,
        name: HabitName::new(row.get::<_, String>(1)?).map_err(conversion_error)?,
        description: row.get(2)?,
        category: row.get(3)?,
        schedule: serde_json::from_str(&row.get::<_, String>(4)?).map_err(conversion_error)?,
        target: TargetAmount::new(row.get(5)?).map_err(conversion_error)?,
        unit: row.get(6)?,
        color: row.get(7)?,
        icon: u32::try_from(row.get::<_, i64>(24)?)
            .map_err(|_| invalid_data("habit icon out of range".to_owned()))?,
        reminder: codec::optional_time_from_db(reminder).map_err(conversion_error)?,
        pinned: row.get::<_, i64>(11)? != 0,
        paused_from: paused_from
            .map(|value| codec::date_from_db(&value))
            .transpose()
            .map_err(conversion_error)?,
        paused_until: paused_until
            .map(|value| codec::date_from_db(&value))
            .transpose()
            .map_err(conversion_error)?,
        goal_total: row.get(13)?,
        challenge_days: challenge
            .map(|value| {
                u16::try_from(value)
                    .map_err(|_| invalid_data(format!("challenge days out of range: {value}")))
            })
            .transpose()?,
        min_amount: row.get(15)?,
        stretch_amount: row.get(16)?,
        goal_deadline: goal_deadline
            .map(|value| codec::date_from_db(&value))
            .transpose()
            .map_err(conversion_error)?,
        sort_order: row.get(18)?,
        negative: row.get::<_, i64>(19)? != 0,
        routine: row.get(20)?,
        subtasks: serde_json::from_str::<Vec<HabitSubtask>>(&subtasks_json)
            .map_err(conversion_error)?,
        next_habit_id: next_habit
            .map(|value| HabitId::from_str(&value).map_err(conversion_error))
            .transpose()?,
        weekday_targets: serde_json::from_str::<BTreeMap<habits_domain::days::DayOfWeek, f64>>(
            &weekday_json,
        )
        .map_err(conversion_error)?,
        start_date: start_date
            .map(|value| codec::date_from_db(&value))
            .transpose()
            .map_err(conversion_error)?,
        end_date: end_date
            .map(|value| codec::date_from_db(&value))
            .transpose()
            .map_err(conversion_error)?,
        direction: HabitDirection::parse(&direction),
        motivation: row.get(28)?,
        cue: row.get(29)?,
        if_then: row.get(30)?,
        reminders: serde_json::from_str::<Vec<HabitReminder>>(&reminders_json)
            .map_err(conversion_error)?,
        created_at,
        updated_at: updated_at
            .map(|value| codec::instant_from_db(&value))
            .transpose()
            .map_err(conversion_error)?
            .unwrap_or(created_at),
        archived_at: archived_at
            .map(|value| codec::instant_from_db(&value))
            .transpose()
            .map_err(conversion_error)?,
    })
}

impl HabitRepository for SqliteHabitRepository {
    fn upsert(&self, habit: &Habit) -> RepoResult<()> {
        self.db.with_connection(|conn| {
            conn.execute(
                "INSERT INTO habits (id, name, description, category, schedule_json, target,
                                     unit, color, reminder_time, created_at, archived_at, pinned,
                                     paused_until, goal_total, challenge_days, min_amount,
                                     stretch_amount, goal_deadline, sort_order, negative, routine,
                                     subtasks_json, next_habit_id, weekday_targets_json, icon,
                                     start_date, end_date, direction, motivation, cue, if_then,
                                     reminders_json, updated_at, paused_from)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15,
                         ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29,
                         ?30, ?31, ?32, ?33, ?34)
                 ON CONFLICT(id) DO UPDATE SET
                     name = excluded.name,
                     description = excluded.description,
                     category = excluded.category,
                     schedule_json = excluded.schedule_json,
                     target = excluded.target,
                     unit = excluded.unit,
                     color = excluded.color,
                     icon = excluded.icon,
                     reminder_time = excluded.reminder_time,
                     archived_at = excluded.archived_at,
                     pinned = excluded.pinned,
                     paused_until = excluded.paused_until,
                     goal_total = excluded.goal_total,
                     challenge_days = excluded.challenge_days,
                     min_amount = excluded.min_amount,
                     stretch_amount = excluded.stretch_amount,
                     goal_deadline = excluded.goal_deadline,
                     sort_order = excluded.sort_order,
                     negative = excluded.negative,
                     routine = excluded.routine,
                     subtasks_json = excluded.subtasks_json,
                     next_habit_id = excluded.next_habit_id,
                     weekday_targets_json = excluded.weekday_targets_json,
                     start_date = excluded.start_date,
                     end_date = excluded.end_date,
                     direction = excluded.direction,
                     motivation = excluded.motivation,
                     cue = excluded.cue,
                     if_then = excluded.if_then,
                     reminders_json = excluded.reminders_json,
                     updated_at = excluded.updated_at,
                     paused_from = excluded.paused_from",
                params![
                    habit.id.to_string(),
                    habit.name.as_str(),
                    habit.description,
                    habit.category,
                    serde_json::to_string(&habit.schedule).map_err(data_error)?,
                    habit.target.value(),
                    habit.unit,
                    habit.color,
                    codec::optional_time_to_db(habit.reminder),
                    codec::instant_to_db(habit.created_at),
                    habit.archived_at.map(codec::instant_to_db),
                    i64::from(habit.pinned),
                    habit.paused_until.map(codec::date_to_db),
                    habit.goal_total,
                    habit.challenge_days.map(i64::from),
                    habit.min_amount,
                    habit.stretch_amount,
                    habit.goal_deadline.map(codec::date_to_db),
                    habit.sort_order,
                    i64::from(habit.negative),
                    habit.routine,
                    serde_json::to_string(&habit.subtasks).map_err(data_error)?,
                    habit.next_habit_id.map(|id| id.to_string()),
                    serde_json::to_string(&habit.weekday_targets).map_err(data_error)?,
                    i64::from(habit.icon),
                    habit.start_date.map(codec::date_to_db),
                    habit.end_date.map(codec::date_to_db),
                    habit.direction.as_str(),
                    habit.motivation,
                    habit.cue,
                    habit.if_then,
                    serde_json::to_string(&habit.reminders).map_err(data_error)?,
                    codec::instant_to_db(habit.updated_at),
                    habit.paused_from.map(codec::date_to_db),
                ],
            )
            .map_err(map_sqlite_error)?;
            Ok(())
        })
    }

    fn find(&self, id: HabitId) -> RepoResult<Option<Habit>> {
        self.db.with_connection(|conn| {
            let mut statement = conn
                .prepare(&format!("SELECT {COLUMNS} FROM habits WHERE id = ?1"))
                .map_err(map_sqlite_error)?;
            statement
                .query_row(params![id.to_string()], row_to_habit)
                .optional()
                .map_err(map_sqlite_error)
        })
    }

    fn list(&self, include_archived: bool) -> RepoResult<Vec<Habit>> {
        self.db.with_connection(|conn| {
            let mut statement = conn
                .prepare(&format!(
                    "SELECT {COLUMNS} FROM habits
                     WHERE ?1 OR archived_at IS NULL
                     ORDER BY archived_at IS NOT NULL, pinned DESC, sort_order ASC,
                              created_at DESC, name"
                ))
                .map_err(map_sqlite_error)?;
            let rows = statement
                .query_map(params![include_archived], row_to_habit)
                .map_err(map_sqlite_error)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(map_sqlite_error)
        })
    }

    fn archive(&self, id: HabitId, archived_at: chrono::DateTime<chrono::Utc>) -> RepoResult<()> {
        self.db.with_connection(|conn| {
            let changed = conn
                .execute(
                    "UPDATE habits SET archived_at = ?2, updated_at = ?2 WHERE id = ?1",
                    params![id.to_string(), codec::instant_to_db(archived_at)],
                )
                .map_err(map_sqlite_error)?;
            if changed == 0 {
                return Err(habits_domain::RepositoryError::NotFound {
                    entity: "habit",
                    id: id.to_string(),
                });
            }
            Ok(())
        })
    }

    fn unarchive(&self, id: HabitId) -> RepoResult<()> {
        self.db.with_connection(|conn| {
            let changed = conn
                .execute(
                    "UPDATE habits SET archived_at = NULL WHERE id = ?1",
                    params![id.to_string()],
                )
                .map_err(map_sqlite_error)?;
            if changed == 0 {
                return Err(habits_domain::RepositoryError::NotFound {
                    entity: "habit",
                    id: id.to_string(),
                });
            }
            Ok(())
        })
    }

    fn delete(&self, id: HabitId) -> RepoResult<()> {
        self.db.with_connection(|conn| {
            let changed = conn
                .execute("DELETE FROM habits WHERE id = ?1", params![id.to_string()])
                .map_err(|error| {
                    // The foreign key from habit_entries is RESTRICT: history
                    // can never be cascaded away by deleting a habit.
                    if let rusqlite::Error::SqliteFailure(code, _) = &error
                        && code.code == rusqlite::ErrorCode::ConstraintViolation
                    {
                        return habits_domain::RepositoryError::Conflict {
                            entity: "habit",
                            detail: "у привычки есть история выполнений".to_owned(),
                        };
                    }
                    map_sqlite_error(error)
                })?;
            if changed == 0 {
                return Err(habits_domain::RepositoryError::NotFound {
                    entity: "habit",
                    id: id.to_string(),
                });
            }
            Ok(())
        })
    }

    fn append_history(&self, change: &HabitChange) -> RepoResult<()> {
        self.db.with_connection(|conn| {
            conn.execute(
                "INSERT INTO habit_history (habit_id, changed_at, field, old_value, new_value)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    change.habit_id.to_string(),
                    codec::instant_to_db(change.changed_at),
                    change.field,
                    change.old_value,
                    change.new_value,
                ],
            )
            .map_err(map_sqlite_error)?;
            Ok(())
        })
    }

    fn history_for_habit(&self, habit_id: HabitId, limit: usize) -> RepoResult<Vec<HabitChange>> {
        self.db.with_connection(|conn| {
            let mut statement = conn
                .prepare(
                    "SELECT habit_id, changed_at, field, old_value, new_value
                     FROM habit_history
                     WHERE habit_id = ?1
                     ORDER BY changed_at DESC, id DESC
                     LIMIT ?2",
                )
                .map_err(map_sqlite_error)?;
            let limit = i64::try_from(limit).unwrap_or(50);
            let rows: Vec<(String, String, String, String, String)> = statement
                .query_map(params![habit_id.to_string(), limit], |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                    ))
                })
                .map_err(map_sqlite_error)?
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(map_sqlite_error)?;
            let mut changes: Vec<HabitChange> = Vec::with_capacity(rows.len());
            for (id, changed_at, field, old_value, new_value) in rows {
                changes.push(HabitChange {
                    habit_id: HabitId::from_str(&id).map_err(data_error)?,
                    changed_at: codec::instant_from_db(&changed_at).map_err(data_error)?,
                    field,
                    old_value,
                    new_value,
                });
            }
            Ok(changes)
        })
    }

    fn record_schedule(
        &self,
        habit_id: HabitId,
        schedule: &HabitSchedule,
        valid_from: chrono::NaiveDate,
    ) -> RepoResult<()> {
        self.db.with_connection(|conn| {
            let from = codec::date_to_db(valid_from);
            let json = serde_json::to_string(schedule).map_err(data_error)?;
            // Same start date: replace the open version in place.
            let updated = conn
                .execute(
                    "UPDATE habit_schedules SET schedule_json = ?3
                     WHERE habit_id = ?1 AND valid_from = ?2 AND valid_to IS NULL",
                    params![habit_id.to_string(), from, json],
                )
                .map_err(map_sqlite_error)?;
            if updated == 0 {
                conn.execute(
                    "UPDATE habit_schedules SET valid_to = date(?2, '-1 day')
                     WHERE habit_id = ?1 AND valid_to IS NULL AND valid_from < ?2",
                    params![habit_id.to_string(), from],
                )
                .map_err(map_sqlite_error)?;
                conn.execute(
                    "INSERT INTO habit_schedules (habit_id, schedule_json, valid_from, valid_to)
                     VALUES (?1, ?2, ?3, NULL)",
                    params![habit_id.to_string(), json, from],
                )
                .map_err(map_sqlite_error)?;
            }
            Ok(())
        })
    }

    fn schedule_versions(&self, habit_id: HabitId) -> RepoResult<Vec<HabitScheduleVersion>> {
        self.db.with_connection(|conn| {
            let mut statement = conn
                .prepare(
                    "SELECT schedule_json, valid_from, valid_to
                     FROM habit_schedules
                     WHERE habit_id = ?1
                     ORDER BY valid_from, id",
                )
                .map_err(map_sqlite_error)?;
            let rows = statement
                .query_map(params![habit_id.to_string()], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, Option<String>>(2)?,
                    ))
                })
                .map_err(map_sqlite_error)?;
            let mut versions = Vec::new();
            for row in rows {
                let (schedule_json, from, to) = row.map_err(map_sqlite_error)?;
                versions.push(HabitScheduleVersion {
                    schedule: serde_json::from_str(&schedule_json).map_err(data_error)?,
                    valid_from: codec::date_from_db(&from).map_err(data_error)?,
                    valid_to: to
                        .map(|value| codec::date_from_db(&value))
                        .transpose()
                        .map_err(data_error)?,
                });
            }
            Ok(versions)
        })
    }
}
