//! Diary use cases: one page per day, edited in place.

use std::sync::Arc;

use std::collections::{BTreeMap, BTreeSet};

use chrono::{Datelike as _, NaiveDate, NaiveTime};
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
        self.save_detailed(date, title, content, mood, energy, tags, None, &[])
    }

    /// Saves a page including optional note time and emotion chips.
    #[allow(clippy::too_many_arguments)]
    pub fn save_detailed(
        &self,
        date: NaiveDate,
        title: &str,
        content: &str,
        mood: Option<u8>,
        energy: Option<u8>,
        tags: &[String],
        entry_time: Option<NaiveTime>,
        mood_tags: &[String],
    ) -> AppResult<JournalEntry> {
        let mood = mood.map(Rating::new).transpose()?;
        let energy = energy.map(Rating::new).transpose()?;
        let now = self.clock.now_utc();
        if let Some(mut entry) = self.journal.find_by_date(date)? {
            entry.edit(title, content, mood, tags, now)?;
            entry.set_energy(energy);
            if entry_time.is_some() || !mood_tags.is_empty() {
                entry.set_extras(entry_time.or(entry.entry_time), mood_tags)?;
            }
            entry.updated_at = now;
            self.journal.upsert(&entry)?;
            Ok(entry)
        } else {
            let mut entry = JournalEntry::new(date, title, content, mood, tags, now)?;
            entry.set_energy(energy);
            entry.set_extras(entry_time, mood_tags)?;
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

/// Offline question bank: one rotating prompt per day.
pub const QUESTION_BANK: [&str; 12] = [
    "Что сегодня дало мне энергию?",
    "Что я сделал лучше, чем вчера?",
    "О чём я думал чаще всего?",
    "За что я благодарен сегодня?",
    "Что меня расстроило и почему?",
    "Какое решение оказалось верным?",
    "Что я отложил и что мешает начать?",
    "Кому я помог сегодня?",
    "Чему новому я научился?",
    "Как я заботился о себе?",
    "Что стоит отпустить?",
    "Каким я хочу видеть завтрашний день?",
];

/// Deterministic daily question from the bank (same date → same question).
#[must_use]
pub fn prompt_for_day(date: NaiveDate) -> &'static str {
    let ordinal = date.num_days_from_ce().unsigned_abs() as usize;
    QUESTION_BANK[ordinal % QUESTION_BANK.len()]
}

/// "On this day" memories: entries from the same calendar day in earlier
/// years or months (at least 30 days older than `today`).
#[must_use]
pub fn on_this_day(entries: &[JournalEntry], today: NaiveDate) -> Vec<&JournalEntry> {
    let mut result: Vec<&JournalEntry> = entries
        .iter()
        .filter(|entry| entry.date < today && (today - entry.date).num_days() >= 30)
        .filter(|entry| entry.date.day() == today.day())
        .collect();
    result.sort_by_key(|entry| std::cmp::Reverse(entry.date));
    result
}

/// Comparison of average mood on days with a diary tag versus days without.
#[derive(Debug, Clone, PartialEq)]
pub struct MoodFactor {
    pub label: String,
    pub with_average: f64,
    pub without_average: f64,
    pub with_days: u32,
    pub without_days: u32,
    pub difference: f64,
}

/// Finds tags/mood chips that co-occur with a different average mood. Only
/// days with a 1..5 mood rating count, and a tag needs at least `min_days`
/// occurrences. Correlation is not causation: the UI wording must stay
/// descriptive ("связано в ваших данных").
#[must_use]
pub fn mood_factors(entries: &[JournalEntry], min_days: u32) -> Vec<MoodFactor> {
    let rated: Vec<(&JournalEntry, f64)> = entries
        .iter()
        .filter_map(|entry| entry.mood.map(|mood| (entry, f64::from(mood.value()))))
        .collect();
    if rated.len() < 5 {
        return Vec::new();
    }
    let total_sum: f64 = rated.iter().map(|(_, mood)| *mood).sum();
    let total_n = rated.len() as f64;
    let mut labels: BTreeSet<String> = BTreeSet::new();
    for (entry, _) in &rated {
        for tag in entry.tags.iter().chain(entry.mood_tags.iter()) {
            labels.insert(tag.to_lowercase());
        }
    }
    let mut factors = Vec::new();
    for label in labels {
        let with: Vec<f64> = rated
            .iter()
            .filter(|(entry, _)| {
                entry
                    .tags
                    .iter()
                    .chain(entry.mood_tags.iter())
                    .any(|tag| tag.eq_ignore_ascii_case(&label))
            })
            .map(|(_, mood)| *mood)
            .collect();
        if with.len() < min_days.max(1) as usize || with.len() == rated.len() {
            continue;
        }
        let with_n = with.len() as f64;
        let with_avg = with.iter().sum::<f64>() / with_n;
        let without_sum = total_sum - with.iter().sum::<f64>();
        let without_n = total_n - with_n;
        if without_n <= 0.0 {
            continue;
        }
        let without_avg = without_sum / without_n;
        factors.push(MoodFactor {
            label,
            with_average: with_avg,
            without_average: without_avg,
            with_days: with.len() as u32,
            without_days: without_n.round() as u32,
            difference: with_avg - without_avg,
        });
    }
    factors.sort_by(|a, b| {
        b.difference
            .abs()
            .total_cmp(&a.difference.abs())
            .then_with(|| a.label.cmp(&b.label))
    });
    factors
}

/// Filters diary entries for the search screen: query, tag, mood, energy and
/// optional date range.
#[must_use]
pub fn filter_journal<'a>(
    entries: &'a [JournalEntry],
    query: &str,
    tag: &str,
    mood: Option<u8>,
    energy: Option<u8>,
    range: Option<DateRange>,
) -> Vec<&'a JournalEntry> {
    let query = query.trim().to_lowercase();
    entries
        .iter()
        .filter(|entry| {
            if !query.is_empty() {
                let haystack =
                    format!("{} {} {}", entry.title, entry.content, entry.tags.join(" "))
                        .to_lowercase();
                if !haystack.contains(&query) {
                    return false;
                }
            }
            if !tag.is_empty() && !entry.tags.iter().any(|item| item.eq_ignore_ascii_case(tag)) {
                return false;
            }
            if mood.is_some_and(|value| entry.mood.map(Rating::value) != Some(value)) {
                return false;
            }
            if energy.is_some_and(|value| entry.energy.map(Rating::value) != Some(value)) {
                return false;
            }
            if let Some(range) = range
                && (entry.date < range.start() || entry.date > range.end())
            {
                return false;
            }
            true
        })
        .collect()
}

/// Compact per-tag mood summary used by the analytics "mood map".
#[must_use]
pub fn mood_tag_totals(entries: &[JournalEntry]) -> BTreeMap<String, (f64, u32)> {
    let mut sums: BTreeMap<String, (f64, u32)> = BTreeMap::new();
    for entry in entries {
        let Some(mood) = entry.mood else { continue };
        for tag in entry.tags.iter().chain(entry.mood_tags.iter()) {
            let key = tag.to_lowercase();
            let slot = sums.entry(key).or_insert((0.0, 0));
            slot.0 += f64::from(mood.value());
            slot.1 += 1;
        }
    }
    sums
}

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

    #[test]
    fn detailed_save_keeps_time_and_mood_chips() {
        let (service, _) = service(10);
        let saved = service
            .save_detailed(
                date(),
                "",
                "Текст",
                Some(4),
                Some(3),
                &["работа".into()],
                Some(NaiveTime::from_hms_opt(21, 15, 0).unwrap()),
                &["спокойствие".into()],
            )
            .unwrap();
        assert_eq!(saved.entry_time, NaiveTime::from_hms_opt(21, 15, 0));
        assert_eq!(saved.mood_tags, vec!["спокойствие"]);
        // A plain save updates the text without clearing the extras.
        let updated = service
            .save(date(), "", "Новый текст", Some(5), None, &["работа".into()])
            .unwrap();
        assert_eq!(updated.mood_tags, vec!["спокойствие"]);
        assert_eq!(updated.entry_time, NaiveTime::from_hms_opt(21, 15, 0));
    }

    #[test]
    fn mood_factors_compare_days_with_and_without_tags() {
        let mut entries = Vec::new();
        for day in 1..=10 {
            let date = NaiveDate::from_ymd_opt(2026, 2, day).unwrap();
            let mut entry = JournalEntry::new(date, "", "Запись", None, &[], Utc::now()).unwrap();
            if day <= 4 {
                entry
                    .edit(
                        "",
                        "Запись",
                        Some(Rating::new(5).unwrap()),
                        &["спорт".into()],
                        Utc::now(),
                    )
                    .unwrap();
            } else {
                entry
                    .edit("", "Запись", Some(Rating::new(2).unwrap()), &[], Utc::now())
                    .unwrap();
            }
            entries.push(entry);
        }
        let factors = mood_factors(&entries, 3);
        let sport = factors.iter().find(|item| item.label == "спорт").unwrap();
        assert_eq!(sport.with_days, 4);
        assert_eq!(sport.without_days, 6);
        assert!(sport.difference > 2.5);
        assert_eq!(mood_factors(&entries[..3], 3).len(), 0);
    }

    #[test]
    fn on_this_day_and_filter_helpers_work() {
        let make = |day: u32, year: i32, mood: u8, tag: &str| {
            let date = NaiveDate::from_ymd_opt(year, 2, day).unwrap();
            let mut entry = JournalEntry::new(date, "", "Текст", None, &[], Utc::now()).unwrap();
            entry
                .edit(
                    "",
                    "Текст",
                    Some(Rating::new(mood).unwrap()),
                    &[tag.into()],
                    Utc::now(),
                )
                .unwrap();
            entry
        };
        let entries = vec![
            make(2, 2026, 4, "работа"),
            make(2, 2025, 3, "дом"),
            make(10, 2025, 5, "работа"),
        ];
        let today = NaiveDate::from_ymd_opt(2026, 2, 2).unwrap();
        let memories = on_this_day(&entries, today);
        assert_eq!(memories.len(), 1);
        assert_eq!(
            memories[0].date,
            NaiveDate::from_ymd_opt(2025, 2, 2).unwrap()
        );
        let filtered = filter_journal(
            &entries,
            "текст",
            "работа",
            Some(5),
            None,
            Some(DateRange::single(
                NaiveDate::from_ymd_opt(2025, 2, 10).unwrap(),
            )),
        );
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].mood.unwrap().value(), 5);
        // The daily question is stable for one date.
        assert_eq!(prompt_for_day(today), prompt_for_day(today));
    }
}
