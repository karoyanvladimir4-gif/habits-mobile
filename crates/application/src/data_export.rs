//! Full local data export as a single JSON document.
//!
//! The export is intentionally format-versioned so external tools (or a future
//! import) can recognise it.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use chrono::NaiveDate;
use habits_domain::habit::Habit;
use habits_domain::habit_entry::HabitEntry;
use habits_domain::ids::HabitEntryId;
use habits_domain::journal::JournalEntry;
use habits_domain::range::DateRange;
use habits_domain::settings::AppSettings;
use habits_domain::sleep::SleepRecord;
use habits_domain::time_entry::TimeEntry;
use serde_json::{Value, json};

use crate::error::{AppError, AppResult};
use crate::repositories::{AppRepositories, ReadRepositories};

pub const EXPORT_FORMAT: &str = "habits-export";
pub const EXPORT_VERSION: u32 = 1;

/// Largest import document accepted (protects against memory exhaustion from
/// a malformed or hostile file dropped into the import folder).
pub const MAX_IMPORT_BYTES: usize = 32 * 1024 * 1024;
/// Largest total number of records accepted in one import.
pub const MAX_IMPORT_RECORDS: usize = 200_000;

/// Which sections of the export to include. Everything is on by default;
/// unchecking a section removes it from the JSON document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)]
pub struct ExportSelection {
    pub settings: bool,
    pub habits: bool,
    pub habit_entries: bool,
    pub sleep_records: bool,
    pub time_entries: bool,
    pub journal_entries: bool,
}

impl Default for ExportSelection {
    fn default() -> Self {
        Self {
            settings: true,
            habits: true,
            habit_entries: true,
            sleep_records: true,
            time_entries: true,
            journal_entries: true,
        }
    }
}

impl ExportSelection {
    /// Only the diary section (useful for sharing a text backup).
    #[must_use]
    pub const fn journal_only() -> Self {
        Self {
            settings: false,
            habits: false,
            habit_entries: false,
            sleep_records: false,
            time_entries: false,
            journal_entries: true,
        }
    }

    /// Habits with their entries and settings, without personal modules.
    #[must_use]
    pub const fn habits_only() -> Self {
        Self {
            settings: true,
            habits: true,
            habit_entries: true,
            sleep_records: false,
            time_entries: false,
            journal_entries: false,
        }
    }
}

/// Collects every stored record into one pretty-printed JSON document.
///
/// The history window starts at year 1 (not at some "recent" year), so records
/// backdated before 2000 are never silently dropped from an export.
pub fn export_json(
    reads: &ReadRepositories,
    settings: &AppSettings,
    today: NaiveDate,
) -> AppResult<String> {
    export_json_selected(reads, settings, today, ExportSelection::default())
}

/// Selective export: only the checked sections are queried and written.
pub fn export_json_selected(
    reads: &ReadRepositories,
    settings: &AppSettings,
    today: NaiveDate,
    selection: ExportSelection,
) -> AppResult<String> {
    use serde_json::Map;
    let start = NaiveDate::from_ymd_opt(1, 1, 1).unwrap_or(today);
    let range = DateRange::new(start, today)?;
    let mut map = Map::new();
    map.insert("format".to_owned(), json!(EXPORT_FORMAT));
    map.insert("version".to_owned(), json!(EXPORT_VERSION));
    map.insert("exported_on".to_owned(), json!(today.to_string()));
    if selection.settings {
        map.insert("settings".to_owned(), json!(settings));
    }
    if selection.habits {
        map.insert("habits".to_owned(), json!(reads.habits.list(true)?));
    }
    if selection.habit_entries {
        map.insert(
            "habit_entries".to_owned(),
            json!(reads.habit_entries.list_between(range)?),
        );
    }
    if selection.sleep_records {
        map.insert(
            "sleep_records".to_owned(),
            json!(reads.sleep.list_between(range)?),
        );
    }
    if selection.time_entries {
        map.insert(
            "time_entries".to_owned(),
            json!(reads.time_entries.list_between(range)?),
        );
    }
    if selection.journal_entries {
        map.insert(
            "journal_entries".to_owned(),
            json!(reads.journal.list_between(range)?),
        );
    }
    let payload = Value::Object(map);
    serde_json::to_string_pretty(&payload).map_err(|error| AppError::Report(error.to_string()))
}

/// Minimal structural check used by tests and the UI preview.
#[must_use]
pub fn parse_export(document: &str) -> Option<Value> {
    serde_json::from_str::<Value>(document)
        .ok()
        .filter(|value| value.get("format").and_then(Value::as_str) == Some(EXPORT_FORMAT))
}

/// Counts of records written by an import.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct ImportSummary {
    pub habits: usize,
    pub habit_entries: usize,
    pub sleep_records: usize,
    pub time_entries: usize,
    pub journal_entries: usize,
    pub settings_updated: bool,
    /// CSV rows skipped because no matching habit exists or a row is invalid.
    pub rows_skipped: usize,
}

impl ImportSummary {
    #[must_use]
    pub fn total_records(&self) -> usize {
        self.habits
            + self.habit_entries
            + self.sleep_records
            + self.time_entries
            + self.journal_entries
    }
}

fn validate_import_habits(habits: &[Habit]) -> AppResult<()> {
    let mut seen = BTreeSet::new();
    for habit in habits {
        if !seen.insert(habit.id) {
            return Err(AppError::invalid(format!(
                "В файле повторяется привычка {}",
                habit.id
            )));
        }
        if habit.description.chars().count() > 1_000
            || habit.category.chars().count() > 60
            || habit.unit.trim().is_empty()
            || habit.unit.chars().count() > 20
        {
            return Err(AppError::invalid(format!(
                "Привычка «{}»: слишком длинное описание, категория или единица",
                habit.name
            )));
        }
        if !habits_domain::values::is_hex_color(&habit.color) {
            return Err(AppError::invalid(format!(
                "Привычка «{}»: некорректный цвет",
                habit.name
            )));
        }
        if habit.next_habit_id == Some(habit.id) {
            return Err(AppError::invalid(format!(
                "Привычка «{}» ссылается сама на себя",
                habit.name
            )));
        }
        if habit.subtasks.len() > 20 {
            return Err(AppError::invalid(format!(
                "Привычка «{}»: больше 20 подзадач",
                habit.name
            )));
        }
        for subtask in &habit.subtasks {
            let name = subtask.name.trim();
            if name.is_empty()
                || name.chars().count() > 80
                || !(1..=10_000).contains(&subtask.sets)
                || !(1..=10_000).contains(&subtask.reps)
            {
                return Err(AppError::invalid(format!(
                    "Привычка «{}»: некорректная подзадача",
                    habit.name
                )));
            }
        }
        if let Some(goal) = habit.goal_total
            && (!goal.is_finite() || goal <= 0.0 || goal > 1_000_000_000.0)
        {
            return Err(AppError::invalid(format!(
                "Привычка «{}»: некорректная цель всего",
                habit.name
            )));
        }
        if let Some(days) = habit.challenge_days
            && !(1..=3_650).contains(&days)
        {
            return Err(AppError::invalid(format!(
                "Привычка «{}»: испытание должно быть от 1 до 3650 дней",
                habit.name
            )));
        }
        habit
            .schedule
            .validate()
            .map_err(|error| AppError::invalid(format!("Привычка «{}»: {error}", habit.name)))?;
        if !habit.target.value().is_finite() || habit.target.value() <= 0.0 {
            return Err(AppError::invalid(format!(
                "Привычка «{}»: некорректная цель",
                habit.name
            )));
        }
        if let Some(min) = habit.min_amount
            && (!min.is_finite() || min <= 0.0 || min > habit.target.value())
        {
            return Err(AppError::invalid(format!(
                "Привычка «{}»: минимум выше цели",
                habit.name
            )));
        }
        if let Some(stretch) = habit.stretch_amount
            && (!stretch.is_finite() || stretch < habit.target.value())
        {
            return Err(AppError::invalid(format!(
                "Привычка «{}»: уровень «сверх цели» ниже цели",
                habit.name
            )));
        }
        if !habit.routine.is_empty()
            && !habits_domain::habit::ROUTINES.contains(&habit.routine.as_str())
        {
            return Err(AppError::invalid(format!(
                "Привычка «{}»: неизвестный распорядок",
                habit.name
            )));
        }
        for (day, value) in &habit.weekday_targets {
            if !value.is_finite() || *value <= 0.0 {
                return Err(AppError::invalid(format!(
                    "Привычка «{}»: некорректная цель для дня {day:?}",
                    habit.name
                )));
            }
        }
    }
    Ok(())
}

/// Validates and imports a JSON document produced by [`export_json`].
///
/// Every collection is parsed and checked before the first write, so a
/// malformed file leaves the database untouched. Records are upserted by
/// their stable ids: importing the same file twice is safe and idempotent.
pub fn import_json(
    repos: &AppRepositories,
    document: &str,
    _today: NaiveDate,
) -> AppResult<ImportSummary> {
    if document.len() > MAX_IMPORT_BYTES {
        return Err(AppError::invalid(format!(
            "Файл импорта слишком большой: максимум {} МБ.",
            MAX_IMPORT_BYTES / (1024 * 1024)
        )));
    }
    let value = parse_export(document)
        .ok_or_else(|| AppError::invalid("Это не файл формата экспорта Habits."))?;
    let version = value.get("version").and_then(Value::as_u64).unwrap_or(0);
    if version == 0 || version > u64::from(EXPORT_VERSION) {
        return Err(AppError::invalid(format!(
            "Неподдерживаемая версия экспорта: {version} (поддерживается до {EXPORT_VERSION})."
        )));
    }
    let array = |key: &str| -> AppResult<Vec<Value>> {
        match value.get(key) {
            None | Some(Value::Null) => Ok(Vec::new()),
            Some(Value::Array(items)) => Ok(items.clone()),
            Some(_) => Err(AppError::invalid(format!(
                "Поле «{key}» должно быть списком."
            ))),
        }
    };
    let parse_list = |key: &str| -> AppResult<Vec<Value>> { array(key) };
    let habits: Vec<Habit> = parse_list("habits")?
        .into_iter()
        .enumerate()
        .map(|(index, item)| {
            serde_json::from_value::<Habit>(item)
                .map_err(|error| AppError::invalid(format!("Привычка №{}: {error}", index + 1)))
        })
        .collect::<AppResult<_>>()?;
    validate_import_habits(&habits)?;
    let habit_ids: BTreeSet<_> = habits.iter().map(|habit| habit.id).collect();

    let habit_entries: Vec<HabitEntry> = parse_list("habit_entries")?
        .into_iter()
        .enumerate()
        .map(|(index, item)| {
            let entry: HabitEntry = serde_json::from_value(item).map_err(|error| {
                AppError::invalid(format!("Отметка привычки №{}: {error}", index + 1))
            })?;
            if !entry.amount.is_finite() || entry.amount < 0.0 || entry.amount > 1e12 {
                return Err(AppError::invalid(format!(
                    "Отметка привычки №{}: некорректное количество",
                    index + 1
                )));
            }
            if !entry.target_snapshot.is_finite() || entry.target_snapshot <= 0.0 {
                return Err(AppError::invalid(format!(
                    "Отметка привычки №{}: некорректная цель",
                    index + 1
                )));
            }
            if entry.note.chars().count() > 2_000 {
                return Err(AppError::invalid(format!(
                    "Отметка привычки №{}: слишком длинная заметка",
                    index + 1
                )));
            }
            Ok(entry)
        })
        .collect::<AppResult<Vec<_>>>()?;
    let sleep_records: Vec<SleepRecord> = parse_list("sleep_records")?
        .into_iter()
        .enumerate()
        .map(|(index, item)| {
            let record: SleepRecord = serde_json::from_value(item).map_err(|error| {
                AppError::invalid(format!("Запись сна №{}: {error}", index + 1))
            })?;
            let duration = record.wake_time.with_timezone(&chrono::Utc)
                - record.bedtime.with_timezone(&chrono::Utc);
            if record.wake_time <= record.bedtime
                || record.quality.value() > 5
                || duration > chrono::TimeDelta::hours(24)
                || record.note.chars().count() > 2_000
            {
                return Err(AppError::invalid(format!(
                    "Запись сна №{}: некорректное время, заметка или качество",
                    index + 1
                )));
            }
            Ok(record)
        })
        .collect::<AppResult<Vec<_>>>()?;
    let time_entries: Vec<TimeEntry> = parse_list("time_entries")?
        .into_iter()
        .enumerate()
        .map(|(index, item)| {
            let entry: TimeEntry = serde_json::from_value(item).map_err(|error| {
                AppError::invalid(format!("Запись времени №{}: {error}", index + 1))
            })?;
            if entry.activity.trim().is_empty()
                || entry.activity.chars().count() > 120
                || entry.minutes.value() == 0
                || entry.minutes.value() > 1_440
                || entry.note.chars().count() > 2_000
            {
                return Err(AppError::invalid(format!(
                    "Запись времени №{}: некорректное занятие, длительность или заметка",
                    index + 1
                )));
            }
            Ok(entry)
        })
        .collect::<AppResult<Vec<_>>>()?;
    let journal_entries: Vec<JournalEntry> = parse_list("journal_entries")?
        .into_iter()
        .enumerate()
        .map(|(index, item)| {
            let entry = serde_json::from_value::<JournalEntry>(item).map_err(|error| {
                AppError::invalid(format!("Запись дневника №{}: {error}", index + 1))
            })?;
            if entry.title.chars().count() > 200
                || entry.content.trim().is_empty()
                || entry.content.chars().count() > 20_000
                || entry.tags.len() > 10
                || entry.tags.iter().any(|tag| tag.chars().count() > 30)
            {
                return Err(AppError::invalid(format!(
                    "Запись дневника №{}: слишком длинный текст или теги",
                    index + 1
                )));
            }
            Ok(entry)
        })
        .collect::<AppResult<_>>()?;
    let settings = match value.get("settings") {
        None | Some(Value::Null) => None,
        Some(raw) => {
            let settings: AppSettings = serde_json::from_value(raw.clone())
                .map_err(|error| AppError::invalid(format!("Настройки: {error}")))?;
            settings
                .validate()
                .map_err(|error| AppError::invalid(format!("Настройки: {error}")))?;
            Some(settings)
        }
    };
    let total = habits.len()
        + habit_entries.len()
        + sleep_records.len()
        + time_entries.len()
        + journal_entries.len();
    if total > MAX_IMPORT_RECORDS {
        return Err(AppError::invalid(format!(
            "В файле слишком много записей: {total} (максимум {MAX_IMPORT_RECORDS})."
        )));
    }

    // Referential checks run before the first write, so an invalid link can
    // never leave a partially imported file behind.
    let existing_ids: BTreeSet<_> = repos
        .habits
        .list(true)?
        .into_iter()
        .map(|habit| habit.id)
        .collect();
    let known_ids: BTreeSet<_> = existing_ids.union(&habit_ids).copied().collect();
    for habit in &habits {
        if let Some(next) = habit.next_habit_id
            && !known_ids.contains(&next)
        {
            return Err(AppError::invalid(format!(
                "Привычка «{}» ссылается на следующую привычку, которой нет ни в файле, ни в базе.",
                habit.name
            )));
        }
    }
    for entry in &habit_entries {
        if !known_ids.contains(&entry.habit_id) {
            return Err(AppError::invalid(format!(
                "Отметка от {date} ссылается на привычку, которой нет ни в файле, ни в базе.",
                date = entry.date
            )));
        }
    }

    // Every write shares one transaction: if anything fails mid-way, the
    // database is left exactly as it was before the import.
    repos.atomically(|| {
        for habit in &habits {
            repos.habits.upsert(habit)?;
        }
        for entry in &habit_entries {
            repos.habit_entries.upsert(entry)?;
        }
        for record in &sleep_records {
            repos.sleep.upsert(record)?;
        }
        for entry in &time_entries {
            repos.time_entries.upsert(entry)?;
        }
        for entry in &journal_entries {
            repos.journal.upsert(entry)?;
        }
        if let Some(settings) = &settings {
            repos.settings.save(settings)?;
        }
        Ok(())
    })?;
    let settings_updated = settings.is_some();
    Ok(ImportSummary {
        habits: habits.len(),
        habit_entries: habit_entries.len(),
        sleep_records: sleep_records.len(),
        time_entries: time_entries.len(),
        journal_entries: journal_entries.len(),
        settings_updated,
        rows_skipped: 0,
    })
}

/// Minimal RFC-4180-style CSV line parser (quoted cells, doubled quotes).
fn parse_csv_line(line: &str) -> Vec<String> {
    let mut cells = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    current.push('"');
                    let _ = chars.next();
                } else {
                    in_quotes = false;
                }
            } else {
                current.push(ch);
            }
        } else {
            match ch {
                '"' => in_quotes = true,
                ',' => {
                    cells.push(std::mem::take(&mut current));
                }
                _ => current.push(ch),
            }
        }
    }
    cells.push(current);
    cells
}

/// Imports habit marks from the CSV produced by [`render_habits_csv`].
///
/// Rows are matched to habits by name (the exported file carries names, not
/// ids). Unknown habit names and malformed rows are skipped and counted in
/// `rows_skipped`; valid rows are validated and upserted by `(habit, date)`.
pub fn import_habits_csv(
    repos: &AppRepositories,
    document: &str,
    _today: NaiveDate,
) -> AppResult<ImportSummary> {
    if document.len() > MAX_IMPORT_BYTES {
        return Err(AppError::invalid(format!(
            "CSV слишком большой: максимум {} МБ.",
            MAX_IMPORT_BYTES / (1024 * 1024)
        )));
    }
    let mut lines = document.lines();
    let header = lines
        .next()
        .ok_or_else(|| AppError::invalid("CSV пуст: нет строки заголовка."))?
        .trim_start_matches('\u{feff}');
    let header_cells: Vec<String> = parse_csv_line(header)
        .into_iter()
        .map(|cell| cell.trim().to_lowercase())
        .collect();
    let expected = [
        "habit",
        "date",
        "amount",
        "target",
        "completed",
        "skipped",
        "note",
    ];
    if !expected
        .iter()
        .all(|name| header_cells.iter().any(|cell| cell == name))
    {
        return Err(AppError::invalid(
            "CSV должен содержать колонки habit,date,amount,target,completed,skipped,note.",
        ));
    }
    let column = |name: &str| {
        header_cells
            .iter()
            .position(|cell| cell == name)
            .unwrap_or(0)
    };
    let (c_habit, c_date, c_amount, c_target, c_completed, c_skipped, c_note) = (
        column("habit"),
        column("date"),
        column("amount"),
        column("target"),
        column("completed"),
        column("skipped"),
        column("note"),
    );
    let habits = repos.habits.list(true)?;
    let mut summary = ImportSummary::default();
    let mut rows = 0_usize;
    let mut pending: Vec<HabitEntry> = Vec::new();
    for line in lines {
        if line.trim().is_empty() {
            continue;
        }
        rows += 1;
        if rows > MAX_IMPORT_RECORDS {
            return Err(AppError::invalid(format!(
                "В CSV слишком много строк: максимум {MAX_IMPORT_RECORDS}."
            )));
        }
        let cells = parse_csv_line(line);
        let cell = |index: usize| cells.get(index).map_or("", String::as_str).trim();
        let Some(habit) = habits.iter().find(|habit| {
            habit
                .name
                .as_str()
                .trim()
                .eq_ignore_ascii_case(cell(c_habit))
        }) else {
            summary.rows_skipped += 1;
            continue;
        };
        let Ok(date) = NaiveDate::parse_from_str(cell(c_date), "%Y-%m-%d") else {
            summary.rows_skipped += 1;
            continue;
        };
        let Ok(amount) = cell(c_amount).parse::<f64>() else {
            summary.rows_skipped += 1;
            continue;
        };
        let Ok(target) = cell(c_target).parse::<f64>() else {
            summary.rows_skipped += 1;
            continue;
        };
        if !amount.is_finite() || amount < 0.0 || !target.is_finite() || target <= 0.0 {
            summary.rows_skipped += 1;
            continue;
        }
        let skipped = matches!(cell(c_skipped), "1" | "true" | "TRUE" | "True");
        let completed = matches!(cell(c_completed), "1" | "true" | "TRUE" | "True");
        let note: String = cell(c_note).chars().take(2_000).collect();
        let logged_at = chrono::Utc::now();
        pending.push(HabitEntry {
            id: HabitEntryId::new(),
            habit_id: habit.id,
            date,
            amount: if skipped { 0.0 } else { amount },
            target_snapshot: target,
            completed: completed && !skipped,
            skipped,
            note,
            logged_at,
            updated_at: logged_at,
            difficulty: None,
            skip_reason: String::new(),
            timezone_offset_minutes: None,
            events: Vec::new(),
        });
    }
    // One transaction for all valid rows: a storage failure cannot leave a
    // half-imported history behind.
    let count = pending.len();
    repos.atomically(|| {
        for entry in &pending {
            repos.habit_entries.upsert(entry)?;
        }
        Ok(())
    })?;
    summary.habit_entries = count;
    Ok(summary)
}

fn csv_cell(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}

/// One row per habit entry, with the habit name for spreadsheet analysis.
pub fn render_habits_csv(reads: &ReadRepositories, today: NaiveDate) -> AppResult<String> {
    let start = NaiveDate::from_ymd_opt(2000, 1, 1).unwrap_or(today);
    let range = DateRange::new(start, today)?;
    let habits = reads.habits.list(true)?;
    let entries = reads.habit_entries.list_between(range)?;
    let name_of = |id: habits_domain::ids::HabitId| {
        habits
            .iter()
            .find(|habit| habit.id == id)
            .map_or_else(String::new, |habit| habit.name.to_string())
    };
    let mut out = String::from("habit,date,amount,target,completed,skipped,note\n");
    for entry in entries {
        let _ = writeln!(
            out,
            "{},{},{},{},{},{},{}",
            csv_cell(&name_of(entry.habit_id)),
            entry.date,
            entry.amount,
            entry.target_snapshot,
            u8::from(entry.completed),
            u8::from(entry.skipped),
            csv_cell(&entry.note),
        );
    }
    Ok(out)
}

/// Tracked time as CSV: one row per entry.
pub fn render_time_csv(reads: &ReadRepositories, today: NaiveDate) -> AppResult<String> {
    let start = NaiveDate::from_ymd_opt(2000, 1, 1).unwrap_or(today);
    let range = DateRange::new(start, today)?;
    let mut out = String::from("date,category,activity,minutes,note\n");
    for entry in reads.time_entries.list_between(range)? {
        let _ = writeln!(
            out,
            "{},{},{},{},{}",
            entry.date,
            entry.category.as_str(),
            csv_cell(&entry.activity),
            entry.minutes.value(),
            csv_cell(&entry.note),
        );
    }
    Ok(out)
}

/// Sleep records as CSV: one row per night or nap.
pub fn render_sleep_csv(reads: &ReadRepositories, today: NaiveDate) -> AppResult<String> {
    let start = NaiveDate::from_ymd_opt(2000, 1, 1).unwrap_or(today);
    let range = DateRange::new(start, today)?;
    let mut out = String::from("date,kind,bedtime,wake_time,minutes,quality,note\n");
    for record in reads.sleep.list_between(range)? {
        let _ = writeln!(
            out,
            "{},{},{},{},{},{},{}",
            record.date,
            record.kind.as_str(),
            record.bedtime.format("%Y-%m-%dT%H:%M%:z"),
            record.wake_time.format("%Y-%m-%dT%H:%M%:z"),
            record.duration_minutes(),
            record.quality.value(),
            csv_cell(&record.note),
        );
    }
    Ok(out)
}

fn ics_text(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace(['\n', '\r'], " ")
}

/// Exports active habits as all-day recurring events (RFC 5545, offline).
#[must_use]
pub fn habits_ics(habits: &[habits_domain::habit::Habit], today: NaiveDate) -> String {
    use habits_domain::habit::HabitSchedule;
    let mut out = String::from(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Habits//Habits 0.1//RU\r\nCALSCALE:GREGORIAN\r\n",
    );
    for habit in habits.iter().filter(|habit| habit.is_active()) {
        let (start, rrule) = match &habit.schedule {
            HabitSchedule::Daily => (today, "RRULE:FREQ=DAILY".to_owned()),
            HabitSchedule::Weekdays { days } => {
                let codes: Vec<&str> = days
                    .iter()
                    .map(|day| ["MO", "TU", "WE", "TH", "FR", "SA", "SU"][day.index()])
                    .collect();
                (
                    today,
                    format!("RRULE:FREQ=WEEKLY;BYDAY={}", codes.join(",")),
                )
            }
            HabitSchedule::TimesPerWeek { times } => (
                today,
                format!("RRULE:FREQ=WEEKLY;COUNT={}", u32::from(*times) * 52),
            ),
            HabitSchedule::EveryNDays { interval, anchor } => (
                (*anchor).max(today),
                format!("RRULE:FREQ=DAILY;INTERVAL={interval}"),
            ),
            HabitSchedule::MonthDays { days } => {
                let list: Vec<String> = days.iter().map(u8::to_string).collect();
                (
                    today,
                    format!("RRULE:FREQ=MONTHLY;BYMONTHDAY={}", list.join(",")),
                )
            }
            HabitSchedule::TimesPerMonth { times } => (
                today,
                format!("RRULE:FREQ=MONTHLY;COUNT={}", u32::from(*times) * 12),
            ),
            HabitSchedule::NthWeekdayOfMonth { ordinal, weekday } => {
                let codes = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];
                let by_day = if *ordinal == -1 {
                    format!("-1{}", codes[weekday.index()])
                } else {
                    format!("{}{}", ordinal, codes[weekday.index()])
                };
                (today, format!("RRULE:FREQ=MONTHLY;BYDAY={by_day}"))
            }
        };
        let target = format!("{} {}", crate_number(habit.target.value()), habit.unit);
        let _ = write!(
            out,
            "BEGIN:VEVENT\r\nUID:{}@habits.local\r\nDTSTAMP:{}T000000Z\r\nDTSTART;VALUE=DATE:{}\r\nSUMMARY:{}\r\nDESCRIPTION:{}\r\n{}\r\nEND:VEVENT\r\n",
            habit.id,
            today.format("%Y%m%d"),
            start.format("%Y%m%d"),
            ics_text(habit.name.as_str()),
            ics_text(&format!("Цель: {target}. {}", habit.description)),
            rrule,
        );
    }
    out.push_str("END:VCALENDAR\r\n");
    out
}

fn crate_number(value: f64) -> String {
    if (value - value.round()).abs() < 1e-6 {
        format!("{}", value.round() as i64)
    } else {
        format!("{value:.1}")
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chrono::{NaiveDate, TimeZone, Utc};
    use habits_domain::habit::{Habit, HabitSchedule};
    use habits_domain::journal::JournalEntry;
    use habits_domain::values::{HabitName, TargetAmount};

    use super::*;
    use crate::test_support::{
        FakeHabitEntryRepository, FakeHabitRepository, FakeJournalRepository,
        FakeSettingsRepository, FakeSleepRepository, FakeTimeEntryRepository,
    };

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn export_contains_all_collections_and_settings() {
        let habits = Arc::new(FakeHabitRepository::default());
        let journal = Arc::new(FakeJournalRepository::default());
        habits.habits.lock().unwrap().push(
            Habit::new(
                HabitName::new("Бег").unwrap(),
                HabitSchedule::Daily,
                TargetAmount::one(),
                Utc.with_ymd_and_hms(2026, 1, 1, 9, 0, 0).unwrap(),
            )
            .unwrap(),
        );
        journal.entries.lock().unwrap().push(
            JournalEntry::new(date(2026, 2, 1), "День", "Текст", None, &[], Utc::now()).unwrap(),
        );
        let reads = ReadRepositories::new(
            habits,
            Arc::new(FakeHabitEntryRepository::default()),
            Arc::new(FakeSleepRepository::default()),
            Arc::new(FakeTimeEntryRepository::default()),
            journal,
        );
        let text = export_json(&reads, &AppSettings::default(), date(2026, 2, 10)).unwrap();
        let value = parse_export(&text).expect("valid export");
        assert_eq!(value["version"], 1);
        assert_eq!(value["habits"].as_array().unwrap().len(), 1);
        assert_eq!(value["journal_entries"].as_array().unwrap().len(), 1);
        assert_eq!(value["habit_entries"].as_array().unwrap().len(), 0);
        assert_eq!(value["settings"]["insights_period"], 30);
        assert!(value["habits"][0].get("pinned").is_some());
        assert!(value["habits"][0].get("paused_until").is_some());
    }

    #[test]
    fn csv_helpers_escape_and_include_rows() {
        let habits = Arc::new(FakeHabitRepository::default());
        let times = Arc::new(FakeTimeEntryRepository::default());
        let sleeps = Arc::new(FakeSleepRepository::default());
        let habit = Habit::new(
            HabitName::new("Бег").unwrap(),
            HabitSchedule::Daily,
            TargetAmount::one(),
            Utc.with_ymd_and_hms(2026, 1, 1, 9, 0, 0).unwrap(),
        )
        .unwrap();
        let entry = habits_domain::habit_entry::HabitEntry::log(
            &habit,
            date(2026, 2, 1),
            1.0,
            "утром, в парке",
            Utc::now(),
        )
        .unwrap();
        habits.habits.lock().unwrap().push(habit);
        let entries = Arc::new(FakeHabitEntryRepository::default());
        entries.entries.lock().unwrap().push(entry);
        times.entries.lock().unwrap().push(
            habits_domain::time_entry::TimeEntry::new(
                date(2026, 2, 1),
                habits_domain::time_entry::TimeCategory::Useful,
                "Работа",
                habits_domain::values::Minutes::new(45).unwrap(),
                "",
                Utc::now(),
            )
            .unwrap(),
        );
        let reads = ReadRepositories::new(
            habits,
            entries,
            sleeps,
            times,
            Arc::new(FakeJournalRepository::default()),
        );
        let habits_csv = render_habits_csv(&reads, date(2026, 2, 10)).unwrap();
        assert!(habits_csv.contains("habit,date,amount,target"));
        assert!(habits_csv.contains("Бег,2026-02-01,1,1,1,0,\"утром, в парке\""));
        let time_csv = render_time_csv(&reads, date(2026, 2, 10)).unwrap();
        assert!(time_csv.contains("2026-02-01,useful,Работа,45,"));
        let sleep_csv = render_sleep_csv(&reads, date(2026, 2, 10)).unwrap();
        assert!(sleep_csv.starts_with("date,kind,bedtime"));
    }

    fn writable_repos() -> (
        AppRepositories,
        Arc<FakeHabitRepository>,
        Arc<FakeHabitEntryRepository>,
        Arc<FakeJournalRepository>,
        Arc<FakeSettingsRepository>,
    ) {
        let habits = Arc::new(FakeHabitRepository::default());
        let entries = Arc::new(FakeHabitEntryRepository::default());
        let journal = Arc::new(FakeJournalRepository::default());
        let settings = Arc::new(FakeSettingsRepository::default());
        let repos = AppRepositories::new(
            habits.clone(),
            entries.clone(),
            Arc::new(FakeSleepRepository::default()),
            Arc::new(FakeTimeEntryRepository::default()),
            journal.clone(),
            settings.clone(),
            Arc::new(crate::test_support::FakeNotificationRepository::default()),
        );
        (repos, habits, entries, journal, settings)
    }

    fn export_document_with(habit_and_note: (&str, &str)) -> String {
        let (name, note) = habit_and_note;
        let habits = Arc::new(FakeHabitRepository::default());
        let journal = Arc::new(FakeJournalRepository::default());
        habits.habits.lock().unwrap().push(
            Habit::new(
                HabitName::new(name).unwrap(),
                HabitSchedule::Daily,
                TargetAmount::one(),
                Utc.with_ymd_and_hms(2026, 1, 1, 9, 0, 0).unwrap(),
            )
            .unwrap(),
        );
        journal.entries.lock().unwrap().push(
            JournalEntry::new(date(2026, 2, 1), "День", note, None, &[], Utc::now()).unwrap(),
        );
        let reads = ReadRepositories::new(
            habits,
            Arc::new(FakeHabitEntryRepository::default()),
            Arc::new(FakeSleepRepository::default()),
            Arc::new(FakeTimeEntryRepository::default()),
            journal,
        );
        export_json(&reads, &AppSettings::default(), date(2026, 2, 10)).unwrap()
    }

    #[test]
    fn json_import_restores_exported_records_idempotently() {
        let document = export_document_with(("Бег", "Пробежка утром, 5 км"));
        let (repos, habits, _entries, journal, settings) = writable_repos();
        let first = import_json(&repos, &document, date(2026, 2, 10)).unwrap();
        assert_eq!(first.habits, 1);
        assert_eq!(first.journal_entries, 1);
        assert!(first.settings_updated);
        assert_eq!(habits.habits.lock().unwrap()[0].name.as_str(), "Бег");
        assert_eq!(
            journal.entries.lock().unwrap()[0].content,
            "Пробежка утром, 5 км"
        );
        assert!(settings.settings.lock().unwrap().auto_backup);
        // Importing the same document again updates in place (no duplicates).
        let second = import_json(&repos, &document, date(2026, 2, 10)).unwrap();
        assert_eq!(second.habits, 1);
        assert_eq!(habits.habits.lock().unwrap().len(), 1);
        assert_eq!(journal.entries.lock().unwrap().len(), 1);
    }

    #[test]
    fn invalid_json_import_is_rejected_before_any_write() {
        let (repos, habits, _entries, _journal, _settings) = writable_repos();
        // Wrong format marker.
        let error = import_json(
            &repos,
            "{\"format\":\"other\",\"version\":1}",
            date(2026, 2, 10),
        )
        .unwrap_err();
        assert!(error.user_message().contains("экспорта"));
        // Future version.
        let error = import_json(
            &repos,
            "{\"format\":\"habits-export\",\"version\":99}",
            date(2026, 2, 10),
        )
        .unwrap_err();
        assert!(error.user_message().contains("версия") || error.user_message().contains("версии"));
        // Minimum above target in the second habit: nothing may be written,
        // not even the valid first habit or settings.
        let mut document: Value =
            serde_json::from_str(&export_document_with(("Бег", "Текст"))).unwrap();
        document["habits"][0]["min_amount"] = json!(5.0);
        let error = import_json(&repos, &document.to_string(), date(2026, 2, 10)).unwrap_err();
        assert!(error.user_message().contains("минимум"));
        assert!(habits.habits.lock().unwrap().is_empty());
        // Entry referencing an unknown habit is rejected too.
        let mut document: Value =
            serde_json::from_str(&export_document_with(("Бег", "Текст"))).unwrap();
        document["habit_entries"] = json!([{
            "id": habits_domain::ids::HabitEntryId::new().to_string(),
            "habit_id": habits_domain::ids::HabitId::new().to_string(),
            "date": "2026-02-01",
            "amount": 1.0,
            "target_snapshot": 1.0,
            "completed": true,
            "skipped": false,
            "note": "",
            "logged_at": "2026-02-01T10:00:00Z"
        }]);
        let error = import_json(&repos, &document.to_string(), date(2026, 2, 10)).unwrap_err();
        assert!(error.user_message().contains("ссылается"));
    }

    #[test]
    fn csv_import_matches_habits_by_name_and_skips_bad_rows() {
        let (repos, habits, entries, ..) = writable_repos();
        habits.habits.lock().unwrap().push(
            Habit::new(
                HabitName::new("Бег").unwrap(),
                HabitSchedule::Daily,
                TargetAmount::one(),
                Utc.with_ymd_and_hms(2026, 1, 1, 9, 0, 0).unwrap(),
            )
            .unwrap(),
        );
        let csv = "habit,date,amount,target,completed,skipped,note\n\
                   Бег,2026-02-01,1,1,1,0,\"утром, в парке\"\n\
                   Неизвестная,2026-02-02,1,1,1,0,\n\
                   Бег,не-дата,1,1,1,0,\n\
                   Бег,2026-02-03,0,1,0,1,пропуск\n";
        let summary = import_habits_csv(&repos, csv, date(2026, 2, 10)).unwrap();
        assert_eq!(summary.habit_entries, 2);
        assert_eq!(summary.rows_skipped, 2);
        let saved = entries.entries.lock().unwrap();
        assert_eq!(saved.len(), 2);
        let first = saved
            .iter()
            .find(|entry| entry.date == date(2026, 2, 1))
            .unwrap();
        assert!(first.completed);
        assert_eq!(first.note, "утром, в парке");
        let skipped = saved
            .iter()
            .find(|entry| entry.date == date(2026, 2, 3))
            .unwrap();
        assert!(skipped.skipped);
        assert!(!skipped.completed);
        drop(saved);
        // Missing header columns are rejected.
        assert!(import_habits_csv(&repos, "a,b,c\n1,2,3\n", date(2026, 2, 10)).is_err());
    }

    #[test]
    fn export_keeps_records_older_than_2000() {
        let habits = Arc::new(FakeHabitRepository::default());
        let journal = Arc::new(FakeJournalRepository::default());
        journal.entries.lock().unwrap().push(
            JournalEntry::new(
                date(1999, 12, 31),
                "Старый год",
                "Архивная запись",
                None,
                &[],
                Utc::now(),
            )
            .unwrap(),
        );
        let reads = ReadRepositories::new(
            habits,
            Arc::new(FakeHabitEntryRepository::default()),
            Arc::new(FakeSleepRepository::default()),
            Arc::new(FakeTimeEntryRepository::default()),
            journal,
        );
        let text = export_json(&reads, &AppSettings::default(), date(2026, 2, 10)).unwrap();
        assert!(
            text.contains("Архивная запись"),
            "pre-2000 history must be exported"
        );
    }

    #[test]
    fn oversized_and_self_referencing_imports_are_rejected() {
        let (repos, habits, ..) = writable_repos();
        let oversized = "x".repeat(MAX_IMPORT_BYTES + 1);
        let error = import_json(&repos, &oversized, date(2026, 2, 10)).unwrap_err();
        assert!(
            error.user_message().contains("большой") || error.user_message().contains("экспорта")
        );
        assert!(import_habits_csv(&repos, &oversized, date(2026, 2, 10)).is_err());

        let mut document: Value =
            serde_json::from_str(&export_document_with(("Бег", "Текст"))).unwrap();
        let own_id = document["habits"][0]["id"].clone();
        document["habits"][0]["next_habit_id"] = own_id;
        let error = import_json(&repos, &document.to_string(), date(2026, 2, 10)).unwrap_err();
        assert!(error.user_message().contains("сама на себя"));
        assert!(habits.habits.lock().unwrap().is_empty());
    }

    #[test]
    fn injection_like_names_round_trip_as_plain_text() {
        let hostile = "'; DROP TABLE habits; --";
        let document = export_document_with((hostile, "<script>alert(1)</script>"));
        let (repos, habits, _entries, journal, _settings) = writable_repos();
        let summary = import_json(&repos, &document, date(2026, 2, 10)).unwrap();
        assert_eq!(summary.habits, 1);
        assert_eq!(habits.habits.lock().unwrap()[0].name.as_str(), hostile);
        assert_eq!(
            journal.entries.lock().unwrap()[0].content,
            "<script>alert(1)</script>"
        );
        // A second import still works, so the table was not dropped.
        import_json(&repos, &document, date(2026, 2, 10)).unwrap();
    }

    #[test]
    fn ics_export_contains_recurring_events() {
        use habits_domain::habit::{Habit, HabitSchedule};
        use habits_domain::values::{HabitName, TargetAmount};

        let habit = Habit::new(
            HabitName::new("Чтение, вечером").unwrap(),
            HabitSchedule::weekdays([habits_domain::days::DayOfWeek::Monday]).unwrap(),
            TargetAmount::one(),
            Utc::now(),
        )
        .unwrap();
        let ics = habits_ics(&[habit], date(2026, 2, 1));
        assert!(ics.starts_with("BEGIN:VCALENDAR"));
        assert!(ics.contains("SUMMARY:Чтение\\, вечером"));
        assert!(ics.contains("RRULE:FREQ=WEEKLY;BYDAY=MO"));
        assert!(ics.ends_with("END:VCALENDAR\r\n"));
    }

    #[test]
    fn selective_export_omits_unchecked_sections() {
        let habits = Arc::new(FakeHabitRepository::default());
        let journal = Arc::new(FakeJournalRepository::default());
        habits.habits.lock().unwrap().push(
            Habit::new(
                HabitName::new("Вода").unwrap(),
                HabitSchedule::Daily,
                TargetAmount::one(),
                Utc.with_ymd_and_hms(2026, 1, 1, 9, 0, 0).unwrap(),
            )
            .unwrap(),
        );
        journal.entries.lock().unwrap().push(
            JournalEntry::new(date(2026, 2, 1), "", "Личное", None, &[], Utc::now()).unwrap(),
        );
        let reads = ReadRepositories::new(
            habits,
            Arc::new(FakeHabitEntryRepository::default()),
            Arc::new(FakeSleepRepository::default()),
            Arc::new(FakeTimeEntryRepository::default()),
            journal,
        );
        let text = export_json_selected(
            &reads,
            &AppSettings::default(),
            date(2026, 2, 10),
            ExportSelection::journal_only(),
        )
        .unwrap();
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["format"], "habits-export");
        assert!(value.get("journal_entries").is_some());
        assert!(value.get("habits").is_none());
        assert!(value.get("settings").is_none());
        assert!(value.get("habit_entries").is_none());
        // The selective file is still importable: missing sections are empty.
        let (repos, _habits, _entries, journal, _settings) = writable_repos();
        let summary = import_json(&repos, &text, date(2026, 2, 10)).unwrap();
        assert_eq!(summary.journal_entries, 1);
        assert_eq!(summary.habits, 0);
        assert_eq!(journal.entries.lock().unwrap().len(), 1);
    }
}
