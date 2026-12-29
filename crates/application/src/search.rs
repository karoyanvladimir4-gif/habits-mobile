//! Offline full-text search across habits, diary, tracked time and sleep notes.
//!
//! Search is deliberately simple: case-insensitive substring matching over the
//! user's own rows. It never leaves the device and needs no index to maintain.

use std::sync::Arc;

use chrono::NaiveDate;
use habits_domain::ports::Clock;
use habits_domain::range::DateRange;
use serde::{Deserialize, Serialize};

use crate::error::AppResult;
use crate::repositories::ReadRepositories;

const LIMIT_PER_GROUP: usize = 8;
const MIN_QUERY_CHARS: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchKind {
    Habit,
    Journal,
    Time,
    Sleep,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchHit {
    pub kind: SearchKind,
    /// Habit id, ISO date (`YYYY-MM-DD`) or time-entry id, by kind.
    pub reference: String,
    pub date: Option<NaiveDate>,
    pub title: String,
    pub subtitle: String,
    pub meta: String,
}

impl SearchHit {
    #[must_use]
    pub fn date_text(&self) -> String {
        self.date
            .map(|date| date.format("%d.%m.%Y").to_string())
            .unwrap_or_default()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SearchResults {
    pub query: String,
    pub habits: Vec<SearchHit>,
    pub journal: Vec<SearchHit>,
    pub time: Vec<SearchHit>,
    pub sleep: Vec<SearchHit>,
}

impl SearchResults {
    #[must_use]
    pub fn total(&self) -> usize {
        self.habits.len() + self.journal.len() + self.time.len() + self.sleep.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.total() == 0
    }
}

#[derive(Clone)]
pub struct SearchService {
    reads: ReadRepositories,
    clock: Arc<dyn Clock>,
}

impl SearchService {
    #[must_use]
    pub fn new(reads: ReadRepositories, clock: Arc<dyn Clock>) -> Self {
        Self { reads, clock }
    }

    pub fn search(&self, raw_query: &str) -> AppResult<SearchResults> {
        let query = raw_query.trim().to_lowercase();
        let mut results = SearchResults {
            query: raw_query.trim().to_owned(),
            ..SearchResults::default()
        };
        if query.chars().count() < MIN_QUERY_CHARS {
            return Ok(results);
        }

        for habit in self.reads.habits.list(true)? {
            let matches = contains(habit.name.as_str(), &query)
                || contains(&habit.category, &query)
                || contains(&habit.description, &query);
            if !matches {
                continue;
            }
            let mut parts = Vec::new();
            if !habit.category.is_empty() {
                parts.push(habit.category.clone());
            }
            if !habit.description.is_empty() {
                parts.push(habit.description.clone());
            }
            results.habits.push(SearchHit {
                kind: SearchKind::Habit,
                reference: habit.id.to_string(),
                date: None,
                title: habit.name.to_string(),
                subtitle: if parts.is_empty() {
                    "Привычка".to_owned()
                } else {
                    parts.join(" · ")
                },
                meta: if habit.is_active() {
                    "активна".to_owned()
                } else {
                    "в архиве".to_owned()
                },
            });
            if results.habits.len() >= LIMIT_PER_GROUP {
                break;
            }
        }

        let today = self.clock.today();
        let start = NaiveDate::from_ymd_opt(2000, 1, 1).unwrap_or(today);
        let range = DateRange::new(start, today)?;

        for entry in self.reads.journal.list_between(range)?.into_iter().rev() {
            let haystack = format!("{} {} {}", entry.title, entry.content, entry.tags.join(" "))
                .to_lowercase();
            if !haystack.contains(&query) {
                continue;
            }
            results.journal.push(SearchHit {
                kind: SearchKind::Journal,
                reference: entry.date.to_string(),
                date: Some(entry.date),
                title: if entry.title.is_empty() {
                    "Запись дневника".to_owned()
                } else {
                    entry.title.clone()
                },
                subtitle: excerpt(&entry.content, 90),
                meta: "дневник".to_owned(),
            });
            if results.journal.len() >= LIMIT_PER_GROUP {
                break;
            }
        }

        for entry in self
            .reads
            .time_entries
            .list_between(range)?
            .into_iter()
            .rev()
        {
            if !contains(&entry.activity, &query) && !contains(&entry.note, &query) {
                continue;
            }
            results.time.push(SearchHit {
                kind: SearchKind::Time,
                reference: entry.id.to_string(),
                date: Some(entry.date),
                title: entry.activity.clone(),
                subtitle: if entry.note.is_empty() {
                    format!("{} мин", entry.minutes.value())
                } else {
                    format!(
                        "{} мин · {}",
                        entry.minutes.value(),
                        excerpt(&entry.note, 60)
                    )
                },
                meta: "время".to_owned(),
            });
            if results.time.len() >= LIMIT_PER_GROUP {
                break;
            }
        }

        for record in self.reads.sleep.list_between(range)?.into_iter().rev() {
            if !contains(&record.note, &query) {
                continue;
            }
            results.sleep.push(SearchHit {
                kind: SearchKind::Sleep,
                reference: record.date.to_string(),
                date: Some(record.date),
                title: format!("Сон · {}", duration_text(record.duration_minutes())),
                subtitle: excerpt(&record.note, 90),
                meta: "сон".to_owned(),
            });
            if results.sleep.len() >= LIMIT_PER_GROUP {
                break;
            }
        }

        Ok(results)
    }
}

fn contains(haystack: &str, lower_query: &str) -> bool {
    haystack.to_lowercase().contains(lower_query)
}

fn excerpt(text: &str, max: usize) -> String {
    let trimmed = text.trim();
    let mut result: String = trimmed.chars().take(max).collect();
    if trimmed.chars().count() > max {
        result.push('…');
    }
    result
}

fn duration_text(minutes: u32) -> String {
    let hours = minutes / 60;
    let rest = minutes % 60;
    if hours == 0 {
        format!("{rest} мин")
    } else if rest == 0 {
        format!("{hours} ч")
    } else {
        format!("{hours} ч {rest} мин")
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chrono::{FixedOffset, NaiveDate, TimeZone, Utc};
    use habits_domain::habit::{Habit, HabitSchedule};
    use habits_domain::journal::JournalEntry;
    use habits_domain::sleep::{SleepKind, SleepRecord};
    use habits_domain::time_entry::{TimeCategory, TimeEntry};
    use habits_domain::values::{HabitName, Minutes, Rating, TargetAmount};

    use super::*;
    use crate::test_support::{
        FakeHabitEntryRepository, FakeHabitRepository, FakeJournalRepository, FakeSleepRepository,
        FakeTimeEntryRepository, fake_clock,
    };

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    fn service() -> (
        SearchService,
        Arc<FakeHabitRepository>,
        Arc<FakeJournalRepository>,
        Arc<FakeTimeEntryRepository>,
        Arc<FakeSleepRepository>,
    ) {
        let habits = Arc::new(FakeHabitRepository::default());
        let entries = Arc::new(FakeHabitEntryRepository::default());
        let sleep = Arc::new(FakeSleepRepository::default());
        let time = Arc::new(FakeTimeEntryRepository::default());
        let journal = Arc::new(FakeJournalRepository::default());
        let clock = fake_clock(
            Utc.with_ymd_and_hms(2026, 2, 10, 12, 0, 0).unwrap(),
            date(2026, 2, 10),
        );
        let reads = ReadRepositories::new(
            habits.clone(),
            entries,
            sleep.clone(),
            time.clone(),
            journal.clone(),
        );
        (
            SearchService::new(reads, clock),
            habits,
            journal,
            time,
            sleep,
        )
    }

    #[test]
    fn short_or_blank_queries_return_nothing() {
        let (search, habits, ..) = service();
        habits.habits.lock().unwrap().push(
            Habit::new(
                HabitName::new("Чтение").unwrap(),
                HabitSchedule::Daily,
                TargetAmount::one(),
                Utc::now(),
            )
            .unwrap(),
        );
        assert!(search.search(" ").unwrap().is_empty());
        assert!(search.search("ч").unwrap().is_empty());
        assert_eq!(search.search("чт").unwrap().habits.len(), 1);
    }

    #[test]
    fn search_finds_habits_journal_time_and_sleep() {
        let (search, habits, journal, time, sleep) = service();
        let habit = Habit::new(
            HabitName::new("Утреннее чтение").unwrap(),
            HabitSchedule::Daily,
            TargetAmount::one(),
            Utc::now(),
        )
        .unwrap()
        .with_details("книга по утрам", "Развитие", "стр.", "#0071E3", None)
        .unwrap();
        let habit_id = habit.id;
        habits.habits.lock().unwrap().push(habit);

        let mut entry = JournalEntry::new(
            date(2026, 2, 9),
            "Тихий вечер",
            "Читал книгу",
            None,
            &["книга".into()],
            Utc::now(),
        )
        .unwrap();
        entry.mood = Some(Rating::new(4).unwrap());
        journal.entries.lock().unwrap().push(entry);

        time.entries.lock().unwrap().push(
            TimeEntry::new(
                date(2026, 2, 9),
                TimeCategory::Useful,
                "Чтение книги",
                Minutes::new(40).unwrap(),
                "",
                Utc::now(),
            )
            .unwrap(),
        );

        let offset = FixedOffset::east_opt(3 * 3600).unwrap();
        sleep.records.lock().unwrap().push(
            SleepRecord::new(
                date(2026, 2, 9),
                SleepKind::Night,
                offset.with_ymd_and_hms(2026, 2, 8, 23, 0, 0).unwrap(),
                offset.with_ymd_and_hms(2026, 2, 9, 7, 0, 0).unwrap(),
                Rating::new(4).unwrap(),
                "читал книгу перед сном",
            )
            .unwrap(),
        );

        let results = search.search("КНИГ").unwrap();
        assert_eq!(results.total(), 4);
        assert_eq!(results.habits[0].reference, habit_id.to_string());
        assert_eq!(results.journal[0].reference, "2026-02-09");
        assert_eq!(results.journal[0].date_text(), "09.02.2026");
        assert_eq!(results.time[0].title, "Чтение книги");
        assert!(results.sleep[0].subtitle.contains("книгу"));
        assert!(results.habits[0].subtitle.contains("Развитие"));
    }

    #[test]
    fn results_per_group_are_capped() {
        let (search, _, journal, ..) = service();
        {
            let mut entries = journal.entries.lock().unwrap();
            for day in 1..=12 {
                entries.push(
                    JournalEntry::new(
                        date(2026, 1, day),
                        "Запись",
                        "одна и та же мысль",
                        None,
                        &[],
                        Utc::now(),
                    )
                    .unwrap(),
                );
            }
        }
        let results = search.search("мысл").unwrap();
        assert_eq!(results.journal.len(), 8);
        assert_eq!(results.journal[0].reference, "2026-01-12");
    }
}
