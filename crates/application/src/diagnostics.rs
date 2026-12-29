//! Privacy-safe diagnostic report.
//!
//! The report contains app/OS/SQLite versions, record counts, database size
//! and integrity status — never habit names, notes, diary text or other
//! personal records. It is meant to be attached to bug reports.

use std::fmt::Write as _;

/// Technical facts collected by the composition root for one report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiagnosticsInput {
    pub generated_at: String,
    pub app_version: String,
    pub os: String,
    pub arch: String,
    pub schema_version: i64,
    pub db_size_bytes: u64,
    pub counts: DiagnosticsCounts,
    pub integrity_ok: bool,
    pub integrity_messages: Vec<String>,
    pub language: String,
    pub theme: String,
    pub font_scale: u32,
    pub compact_cards: bool,
    pub animations: bool,
    pub today_blocks: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DiagnosticsCounts {
    pub habits: u64,
    pub archived_habits: u64,
    pub habit_entries: u64,
    pub sleep_records: u64,
    pub time_entries: u64,
    pub journal_entries: u64,
    pub notifications: u64,
}

/// Renders the report as plain text. The caller is responsible for not
/// passing personal data in the first place: this struct has no fields for it.
#[must_use]
pub fn render_report(input: &DiagnosticsInput) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "Habits Mobile — диагностический отчёт");
    let _ = writeln!(out, "Дата: {}", input.generated_at);
    let _ = writeln!(out, "Версия приложения: {}", input.app_version);
    let _ = writeln!(out, "Платформа: {} ({})", input.os, input.arch);
    let _ = writeln!(out);
    let _ = writeln!(out, "[База данных]");
    let _ = writeln!(out, "Схема: v{}", input.schema_version);
    let _ = writeln!(out, "Размер файла: {} байт", input.db_size_bytes);
    let _ = writeln!(
        out,
        "Целостность: {}",
        if input.integrity_ok {
            "ok"
        } else {
            "ошибка"
        }
    );
    for message in &input.integrity_messages {
        let _ = writeln!(out, "  - {message}");
    }
    let _ = writeln!(out, "Привычки: {}", input.counts.habits);
    let _ = writeln!(out, "  в архиве: {}", input.counts.archived_habits);
    let _ = writeln!(out, "Отметки привычек: {}", input.counts.habit_entries);
    let _ = writeln!(out, "Записи сна: {}", input.counts.sleep_records);
    let _ = writeln!(out, "Записи времени: {}", input.counts.time_entries);
    let _ = writeln!(out, "Записи дневника: {}", input.counts.journal_entries);
    let _ = writeln!(out, "Уведомления: {}", input.counts.notifications);
    let _ = writeln!(out);
    let _ = writeln!(out, "[Настройки интерфейса]");
    let _ = writeln!(out, "Язык: {}", input.language);
    let _ = writeln!(out, "Тема: {}", input.theme);
    let _ = writeln!(out, "Масштаб шрифта: {}%", input.font_scale);
    let _ = writeln!(out, "Компактные карточки: {}", yes_no(input.compact_cards));
    let _ = writeln!(out, "Анимации: {}", yes_no(input.animations));
    let _ = writeln!(out, "Блоки «Сегодня»: {}", input.today_blocks.join(", "));
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "Личные записи (названия, заметки, текст дневника) в отчёт не включаются."
    );
    out
}

const fn yes_no(value: bool) -> &'static str {
    if value { "вкл" } else { "выкл" }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_contains_technical_facts_and_no_personal_fields() {
        let input = DiagnosticsInput {
            generated_at: "2026-12-28 10:00".into(),
            app_version: "0.3.0".into(),
            os: "android".into(),
            arch: "aarch64".into(),
            schema_version: 6,
            db_size_bytes: 4096,
            counts: DiagnosticsCounts {
                habits: 3,
                archived_habits: 1,
                habit_entries: 10,
                ..DiagnosticsCounts::default()
            },
            integrity_ok: true,
            integrity_messages: vec!["ok".into()],
            language: "ru".into(),
            theme: "dark".into(),
            font_scale: 100,
            compact_cards: true,
            animations: false,
            today_blocks: vec!["habits".into(), "balance".into()],
        };
        let text = render_report(&input);
        assert!(text.contains("Схема: v6"));
        assert!(text.contains("Привычки: 3"));
        assert!(text.contains("в архиве: 1"));
        assert!(text.contains("Язык: ru"));
        assert!(text.contains("Компактные карточки: вкл"));
        assert!(text.contains("Личные записи"));
        // The report has no free-form fields at all, so nothing personal can leak.
        assert!(!text.contains("note"));
        assert!(!text.contains("journal:"));
    }
}
