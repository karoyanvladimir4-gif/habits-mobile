//! Diary use cases: one page per day, edited in place.

use std::sync::Arc;

use chrono::NaiveDate;
use habits_domain::journal::JournalEntry;
use habits_domain::ports::{Clock, JournalRepository};
use habits_domain::range::DateRange;
use habits_domain::values::Rating;

use crate::error::AppResult;

#[derive(Clone)]
pub struct JournalService {
    journal: Arc<dyn JournalRepository>,
    clock: Arc<dyn Clock>,
}

impl JournalService {
    #[must_use]
    pub fn new(journal: Arc<dyn JournalRepository>, clock: Arc<dyn Clock>) -> Self {
        Self { journal, clock }
    }

    /// Creates the page or edits the existing one, preserving its identity
    /// and creation timestamp.
    pub fn save(
        &self,
        date: NaiveDate,
        title: &str,
        content: &str,
        mood: Option<u8>,
        energy: Option<u8>,
        tags: &[String],
    ) -> AppResult<JournalEntry> {
        let mood = mood.map(Rating::new).transpose()?;
        let energy = energy.map(Rating::new).transpose()?;
        let now = self.clock.now_utc();
        if let Some(mut entry) = self.journal.find_by_date(date)? {
            entry.edit(title, content, mood, tags, now)?;
            entry.set_energy(energy);
            self.journal.upsert(&entry)?;
            Ok(entry)
        } else {
            let mut entry = JournalEntry::new(date, title, content, mood, tags, now)?;
            entry.set_energy(energy);
            self.journal.upsert(&entry)?;
            Ok(entry)
        }
    }

    /// Pins or unpins the page for `date`. Returns `false` when there is no page.
    pub fn set_pinned(&self, date: NaiveDate, pinned: bool) -> AppResult<bool> {
        let Some(mut entry) = self.journal.find_by_date(date)? else {
            return Ok(false);
        };
        entry.set_pinned(pinned);
        self.journal.upsert(&entry)?;
        Ok(true)
    }

    pub fn get(&self, date: NaiveDate) -> AppResult<Option<JournalEntry>> {
        Ok(self.journal.find_by_date(date)?)
    }

    pub fn list(&self, range: DateRange) -> AppResult<Vec<JournalEntry>> {
        Ok(self.journal.list_between(range)?)
    }

    pub fn delete(&self, date: NaiveDate) -> AppResult<bool> {
        Ok(self.journal.delete(date)?)
    }
}

/// Starter phrases offered above the diary editor.
pub const PROMPTS: [&str; 4] = [
    "Что сегодня получилось?\n",
    "За что я благодарен сегодня?\n",
    "Что можно улучшить завтра?\n",
    "Главное событие дня:\n",
];

/// Renders diary pages as one Markdown document, oldest first.
#[must_use]
#[allow(clippy::format_push_string)] // building a report with format! is the clearest form
pub fn render_markdown(entries: &[JournalEntry]) -> String {
    let mut sorted: Vec<&JournalEntry> = entries.iter().collect();
    sorted.sort_by_key(|entry| entry.date);
    let count = sorted.len();
    let mut out = String::from("# Дневник Habits\n\n");
    out.push_str(&format!("Записей: {count}\n\n"));
    for entry in sorted {
        let date = entry.date.format("%d.%m.%Y");
        if entry.title.is_empty() {
            out.push_str(&format!("## {date}\n\n"));
        } else {
            out.push_str(&format!("## {date} — {}\n\n", entry.title));
        }
        let mut meta = Vec::new();
        if let Some(mood) = entry.mood {
            meta.push(format!("настроение {}/5", mood.value()));
        }
        if !entry.tags.is_empty() {
            meta.push(format!("теги: {}", entry.tags.join(", ")));
        }
        if !meta.is_empty() {
            out.push_str(&format!("_{}_\n\n", meta.join(" · ")));
        }
        out.push_str(entry.content.trim());
        out.push_str("\n\n");
    }
    if count == 0 {
        out.push_str("_Записей пока нет._\n");
    }
    out.push_str("---\n_Экспортировано локально приложением Habits._\n");
    out
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chrono::{NaiveDate, TimeZone, Utc};

    use super::*;
    use crate::test_support::{FakeJournalRepository, fake_clock};

    fn date() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 2, 1).unwrap()
    }

    fn service_with(journal: Arc<FakeJournalRepository>, hour: u32) -> JournalService {
        let clock = fake_clock(
            Utc.with_ymd_and_hms(2026, 2, 1, hour, 0, 0).unwrap(),
            date(),
        );
        JournalService::new(journal, clock)
    }

    fn service(hour: u32) -> (JournalService, Arc<FakeJournalRepository>) {
        let journal = Arc::new(FakeJournalRepository::default());
        (service_with(journal.clone(), hour), journal)
    }

    #[test]
    fn editing_keeps_identity_and_creation_time() {
        let (first, repo) = service(10);
        let created = first
            .save(
                date(),
                "Утро",
                "Первый текст",
                Some(3),
                None,
                &["тег".to_owned()],
            )
            .unwrap();

        let second = service_with(repo.clone(), 20);
        let edited = second
            .save(date(), "Вечер", "Второй текст", None, None, &[])
            .unwrap();

        assert_eq!(edited.id, created.id);
        assert_eq!(edited.created_at, created.created_at);
        assert!(edited.updated_at > created.updated_at);
        assert_eq!(edited.content, "Второй текст");
        assert_eq!(repo.entries.lock().unwrap().len(), 1);
    }

    #[test]
    fn invalid_content_is_not_stored() {
        let (service, repo) = service(10);
        assert!(service.save(date(), "", "   ", None, None, &[]).is_err());
        assert!(repo.entries.lock().unwrap().is_empty());
    }

    #[test]
    fn delete_removes_the_page() {
        let (service, _) = service(10);
        service.save(date(), "", "Текст", None, None, &[]).unwrap();
        assert!(service.delete(date()).unwrap());
        assert!(service.get(date()).unwrap().is_none());
    }

    #[test]
    fn markdown_export_lists_entries_oldest_first_with_meta() {
        let first = JournalEntry::new(
            NaiveDate::from_ymd_opt(2026, 2, 1).unwrap(),
            "Утро",
            "Первый текст",
            Some(Rating::new(4).unwrap()),
            &["работа".to_owned()],
            Utc::now(),
        )
        .unwrap();
        let second = JournalEntry::new(
            NaiveDate::from_ymd_opt(2026, 2, 2).unwrap(),
            "",
            "Второй текст",
            None,
            &[],
            Utc::now(),
        )
        .unwrap();
        let markdown = render_markdown(&[second, first]);
        let first_pos = markdown.find("01.02.2026 — Утро").unwrap();
        let second_pos = markdown.find("## 02.02.2026").unwrap();
        assert!(first_pos < second_pos);
        assert!(markdown.contains("_настроение 4/5 · теги: работа_"));
        assert!(markdown.contains("Первый текст"));
        assert!(markdown.contains("Записей: 2"));
    }
}
