//! Journal screen: one page per day, search, tag filter, prompts, stats and
//! Markdown export.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::time::Duration;

use chrono::{Days, Local, NaiveDate};
use habits_application::journal::{PROMPTS, render_markdown};
use habits_domain::range::DateRange;
use slint::{ComponentHandle as _, ModelRc, VecModel};

use super::{AppController, UndoAction, fail, parse_date, toast, toast_undo};
use crate::format;
use crate::{Actions, AppState, AppWindow, JournalRow, JournalTagRow};

impl AppController {
    pub(super) fn bind_journal(self: &Rc<Self>, actions: &Actions) {
        {
            let this = Rc::clone(self);
            actions.on_journal_prev(move || this.shift_journal_day(-1));
        }
        {
            let this = Rc::clone(self);
            actions.on_journal_next(move || this.shift_journal_day(1));
        }
        {
            let this = Rc::clone(self);
            actions.on_journal_today(move || this.journal_today());
        }
        {
            let this = Rc::clone(self);
            actions.on_save_journal(move || this.save_journal());
        }
        {
            let this = Rc::clone(self);
            actions.on_load_journal(move |date| this.load_journal(date.as_str()));
        }
        {
            let this = Rc::clone(self);
            actions.on_set_journal_mood(move |value| this.set_journal_mood(value));
        }
        {
            let this = Rc::clone(self);
            actions.on_run_journal_search(move || this.run_journal_search());
        }
        {
            let this = Rc::clone(self);
            actions.on_filter_journal_tag(move |label| this.filter_journal_tag(label.as_str()));
        }
        {
            let this = Rc::clone(self);
            actions.on_apply_journal_prompt(move |index| this.apply_journal_prompt(index));
        }
        {
            let this = Rc::clone(self);
            actions.on_recount_journal(move || this.recount_journal());
        }
        {
            let this = Rc::clone(self);
            actions.on_request_delete_journal(move || this.request_delete_journal());
        }
        {
            let this = Rc::clone(self);
            actions.on_delete_journal(move || this.delete_journal());
        }
        {
            let this = Rc::clone(self);
            actions.on_cancel_delete_journal(move || this.cancel_delete_journal());
        }
        {
            let this = Rc::clone(self);
            actions.on_export_journal(move || this.export_journal());
        }
        {
            let this = Rc::clone(self);
            actions.on_journal_edited(move || {
                this.state.borrow_mut().journal_dirty = true;
            });
        }
        {
            let this = Rc::clone(self);
            actions.on_set_journal_energy(move |value| this.set_journal_energy(value));
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_journal_pin(move || this.toggle_journal_pin());
        }
        {
            let this = Rc::clone(self);
            actions.on_open_journal_memory(move || this.open_journal_memory());
        }
    }

    pub(super) fn refresh_journal(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let date = self.state.borrow().journal_date;
        self.state.borrow_mut().journal_dirty = false;
        let state = ui.global::<AppState>();
        state.set_journal_date_label(format::weekday_date_ru(date).into());
        state.set_journal_status("".into());
        state.set_confirm_delete_journal(false);

        match self.services.journal.get(date) {
            Ok(Some(entry)) => {
                state.set_journal_has_entry(true);
                state.set_journal_pinned(entry.pinned);
                state.set_journal_title(entry.title.clone().into());
                state.set_journal_content(entry.content.clone().into());
                state.set_journal_tags(entry.tags.join(", ").into());
                state.set_journal_count(format::words_chars_ru(&entry.content).into());
                let mood = entry.mood.map_or(0, |rating| i32::from(rating.value()));
                state.set_journal_mood(mood);
                state.set_journal_mood_label(format::mood_label_ru(mood).into());
                let energy = entry.energy.map_or(0, |rating| i32::from(rating.value()));
                state.set_journal_energy(energy);
                state.set_journal_energy_label(format::energy_label_ru(energy).into());
            }
            Ok(None) => {
                state.set_journal_has_entry(false);
                state.set_journal_pinned(false);
                state.set_journal_title("".into());
                state.set_journal_content("".into());
                state.set_journal_tags("".into());
                state.set_journal_count(format::words_chars_ru("").into());
                state.set_journal_mood(0);
                state.set_journal_mood_label(format::mood_label_ru(0).into());
                state.set_journal_energy(0);
                state.set_journal_energy_label(format::energy_label_ru(0).into());
            }
            Err(error) => fail(&ui, error.user_message()),
        }

        self.refresh_journal_list(&ui);
    }

    /// Rebuilds the right card: recent entries or search results, tag chips
    /// and the 30-day stats. Reads at most 180 days in one query.
    fn refresh_journal_list(&self, ui: &AppWindow) {
        let today = self.today();
        let start = NaiveDate::from_ymd_opt(2000, 1, 1).unwrap_or(today);
        let Ok(range) = DateRange::new(start, today) else {
            return;
        };
        let entries = match self.services.journal.list(range) {
            Ok(entries) => entries,
            Err(error) => {
                fail(ui, error.user_message());
                return;
            }
        };
        let state = ui.global::<AppState>();
        let query = self.state.borrow().journal_search.trim().to_lowercase();
        let mut tag_filter = self.state.borrow().journal_tag_filter.clone();

        // ---- 30-day stats --------------------------------------------------
        let cutoff = today - Days::new(29);
        let recent: Vec<_> = entries
            .iter()
            .filter(|entry| entry.date >= cutoff)
            .collect();
        let moods: Vec<f64> = recent
            .iter()
            .filter_map(|entry| entry.mood.map(|rating| f64::from(rating.value())))
            .collect();
        let mood_text = if moods.is_empty() {
            "—".to_owned()
        } else {
            format!("{:.1}/5", moods.iter().sum::<f64>() / moods.len() as f64)
        };
        let energies: Vec<f64> = recent
            .iter()
            .filter_map(|entry| entry.energy.map(|rating| f64::from(rating.value())))
            .collect();
        let energy_text = if energies.is_empty() {
            "—".to_owned()
        } else {
            format!(
                "{:.1}/5",
                energies.iter().sum::<f64>() / energies.len() as f64
            )
        };
        let dates: BTreeSet<_> = entries.iter().map(|entry| entry.date).collect();
        let mut streak = 0_u32;
        let mut cursor = if dates.contains(&today) {
            Some(today)
        } else {
            today.pred_opt()
        };
        while let Some(day) = cursor {
            if dates.contains(&day) {
                streak += 1;
                cursor = day.pred_opt();
            } else {
                break;
            }
        }
        let summary_text = if recent.is_empty() {
            "За 30 дней записей нет.".to_owned()
        } else {
            format!(
                "За 30 дней: записей {} · серия {} дн. · настроение {mood_text} · энергия {energy_text}",
                recent.len(),
                streak
            )
        };
        state.set_journal_stats(summary_text.into());

        // "Memory of the day": an entry closest to 30 days ago (older than a week).
        let memory_cutoff = today - Days::new(7);
        let target = today - Days::new(30);
        let memory = entries
            .iter()
            .filter(|entry| entry.date <= memory_cutoff)
            .min_by_key(|entry| (entry.date - target).num_days().abs());
        if let Some(entry) = memory {
            state.set_journal_memory_label(
                format!("Воспоминание · {}", format::short_date_ru(entry.date)).into(),
            );
            state.set_journal_memory_date(entry.date.to_string().into());
            let excerpt = if entry.title.is_empty() {
                format::journal_excerpt(&entry.content)
            } else {
                format!(
                    "{} — {}",
                    entry.title,
                    format::journal_excerpt(&entry.content)
                )
            };
            state.set_journal_memory_text(excerpt.into());
        } else {
            state.set_journal_memory_label("".into());
            state.set_journal_memory_date("".into());
            state.set_journal_memory_text("".into());
        }

        // ---- tag chips (top four) ------------------------------------------
        let mut tag_counts: BTreeMap<String, (String, usize)> = BTreeMap::new();
        for entry in &entries {
            for tag in &entry.tags {
                let key = tag.to_lowercase();
                tag_counts
                    .entry(key)
                    .and_modify(|(_, count)| *count += 1)
                    .or_insert_with(|| (tag.clone(), 1));
            }
        }
        let mut ranked: Vec<(String, String, usize)> = tag_counts
            .into_iter()
            .map(|(key, (display, count))| (key, display, count))
            .collect();
        ranked.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.1.cmp(&b.1)));
        ranked.truncate(4);
        if !tag_filter.is_empty()
            && !ranked
                .iter()
                .any(|(key, _, _)| key.eq_ignore_ascii_case(&tag_filter))
        {
            tag_filter.clear();
            self.state.borrow_mut().journal_tag_filter.clear();
        }
        let tag_rows: Vec<JournalTagRow> = ranked
            .iter()
            .map(|(key, display, _)| JournalTagRow {
                tag: display.clone().into(),
                label: format::truncate_chars(display, 12).into(),
                selected: key.eq_ignore_ascii_case(&tag_filter),
            })
            .collect();
        state.set_journal_tag_filters(ModelRc::new(VecModel::from(tag_rows)));

        // ---- list: last two weeks, or search results across 180 days ------
        let filtered = !query.is_empty() || !tag_filter.is_empty();
        let recent_cutoff = today - Days::new(13);
        let mut selected_entries: Vec<&habits_domain::journal::JournalEntry> = entries
            .iter()
            .filter(|entry| filtered || entry.date >= recent_cutoff || entry.pinned)
            .filter(|entry| {
                if query.is_empty() {
                    true
                } else {
                    format!("{} {} {}", entry.title, entry.content, entry.tags.join(" "))
                        .to_lowercase()
                        .contains(&query)
                }
            })
            .filter(|entry| {
                tag_filter.is_empty()
                    || entry
                        .tags
                        .iter()
                        .any(|tag| tag.eq_ignore_ascii_case(&tag_filter))
            })
            .collect();
        // Pinned entries stay on top; the rest are newest first.
        selected_entries.sort_by(|a, b| b.pinned.cmp(&a.pinned).then_with(|| b.date.cmp(&a.date)));
        let rows: Vec<JournalRow> = selected_entries
            .into_iter()
            .take(50)
            .map(|entry| JournalRow {
                date: entry.date.to_string().into(),
                label: format::short_date_ru(entry.date).into(),
                excerpt: format::journal_excerpt(&entry.content).into(),
                pinned: entry.pinned,
            })
            .collect();
        let empty = rows.is_empty();
        state.set_journal_entries(ModelRc::new(VecModel::from(rows)));
        if empty && filtered {
            state.set_journal_empty_title("Ничего не найдено".into());
            state.set_journal_empty_body(
                "Попробуйте изменить запрос или сбросить фильтр по тегу.".into(),
            );
        } else {
            state.set_journal_empty_title("Дневник пуст".into());
            state.set_journal_empty_body(
                "Одна строка в день уже даёт материал для закономерностей.".into(),
            );
        }
    }

    fn shift_journal_day(&self, delta: i64) {
        self.autosave_journal_if_dirty();
        {
            let mut state = self.state.borrow_mut();
            let shifted = if delta >= 0 {
                state.journal_date + Days::new(delta as u64)
            } else {
                state.journal_date - Days::new((-delta) as u64)
            };
            state.journal_date = shifted;
        }
        self.refresh_journal();
    }

    fn journal_today(&self) {
        self.autosave_journal_if_dirty();
        let today = self.today();
        self.state.borrow_mut().journal_date = today;
        self.refresh_journal();
    }

    fn load_journal(&self, date: &str) {
        let Some(ui) = self.ui() else {
            return;
        };
        match parse_date(date) {
            Ok(date) => {
                self.autosave_journal_if_dirty();
                self.state.borrow_mut().journal_date = date;
                self.refresh_journal();
            }
            Err(message) => fail(&ui, message),
        }
    }

    /// Saves the current page if the user typed something and did not press
    /// "Сохранить" before switching dates or leaving the screen.
    pub(super) fn autosave_journal_if_dirty(&self) {
        if !self.state.borrow().journal_dirty {
            return;
        }
        if !self.state.borrow().settings.features.journal_autosave {
            return;
        }
        let _ = self.save_journal_editor_now();
    }

    /// Writes the editor contents to the open page right now, regardless of
    /// the autosave preference. The Quick panel calls this before appending a
    /// quick note, so unsaved typing on the journal screen is neither lost nor
    /// overwritten by the refresh that follows.
    pub(super) fn flush_journal_editor(&self) {
        if self.state.borrow().journal_dirty {
            let _ = self.save_journal_editor_now();
        }
    }

    fn save_journal_editor_now(&self) -> bool {
        let Some(ui) = self.ui() else {
            return false;
        };
        let state = ui.global::<AppState>();
        let content = state.get_journal_content().to_string();
        self.state.borrow_mut().journal_dirty = false;
        if content.trim().is_empty() {
            return false;
        }
        let title = state.get_journal_title().to_string();
        let tags_text = state.get_journal_tags();
        let tags: Vec<String> = tags_text
            .as_str()
            .split(',')
            .map(str::trim)
            .filter(|tag| !tag.is_empty())
            .map(str::to_owned)
            .collect();
        let mood = state.get_journal_mood();
        let mood = (mood > 0).then(|| u8::try_from(mood).unwrap_or(0));
        let energy = state.get_journal_energy();
        let energy = (energy > 0).then(|| u8::try_from(energy).unwrap_or(0));
        let date = self.state.borrow().journal_date;
        match self
            .services
            .journal
            .save(date, &title, &content, mood, energy, &tags)
        {
            Ok(_) => {
                if let Some(ui) = self.ui() {
                    ui.global::<AppState>().set_journal_status(
                        format!("Сохранено · {}", Local::now().format("%H:%M")).into(),
                    );
                }
                true
            }
            Err(error) => {
                tracing::warn!(%error, "journal autosave failed");
                false
            }
        }
    }

    fn set_journal_energy(&self, value: i32) {
        let Some(ui) = self.ui() else {
            return;
        };
        let state = ui.global::<AppState>();
        let next = if state.get_journal_energy() == value {
            0
        } else {
            value
        };
        state.set_journal_energy(next);
        state.set_journal_energy_label(format::energy_label_ru(next).into());
        self.state.borrow_mut().journal_dirty = true;
    }

    fn toggle_journal_pin(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        self.autosave_journal_if_dirty();
        let date = self.state.borrow().journal_date;
        let pinned = ui.global::<AppState>().get_journal_pinned();
        match self.services.journal.set_pinned(date, !pinned) {
            Ok(true) => {
                self.refresh_journal();
                toast(
                    &ui,
                    if pinned {
                        "Запись откреплена"
                    } else {
                        "Запись закреплена и останется сверху"
                    },
                    false,
                );
            }
            Ok(false) => fail(&ui, "Сначала сохраните запись"),
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn open_journal_memory(&self) {
        let date = self
            .ui()
            .map(|ui| {
                ui.global::<AppState>()
                    .get_journal_memory_date()
                    .to_string()
            })
            .unwrap_or_default();
        if !date.is_empty() {
            self.load_journal(&date);
        }
    }

    fn set_journal_mood(&self, value: i32) {
        let Some(ui) = self.ui() else {
            return;
        };
        let state = ui.global::<AppState>();
        let next = if state.get_journal_mood() == value {
            0
        } else {
            value
        };
        state.set_journal_mood(next);
        state.set_journal_mood_label(format::mood_label_ru(next).into());
        self.state.borrow_mut().journal_dirty = true;
    }

    fn save_journal(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let state = ui.global::<AppState>();
        let title = state.get_journal_title().to_string();
        let content = state.get_journal_content().to_string();
        let tags_text = state.get_journal_tags().to_string();
        let tags: Vec<String> = tags_text
            .split(',')
            .map(str::trim)
            .filter(|tag| !tag.is_empty())
            .map(str::to_owned)
            .collect();
        let mood = state.get_journal_mood();
        let mood = if mood <= 0 {
            None
        } else {
            Some(u8::try_from(mood).unwrap_or(0))
        };
        let energy = state.get_journal_energy();
        let energy = if energy <= 0 {
            None
        } else {
            Some(u8::try_from(energy).unwrap_or(0))
        };
        let date = self.state.borrow().journal_date;

        match self
            .services
            .journal
            .save(date, &title, &content, mood, energy, &tags)
        {
            Ok(_) => {
                self.refresh_journal();
                let state = ui.global::<AppState>();
                state.set_journal_status(
                    format!("Сохранено · {}", Local::now().format("%H:%M")).into(),
                );
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    /// Live diary search: the query is stored at once and the list is rebuilt
    /// after a short pause, so fast typing never waits on the database.
    fn run_journal_search(self: &Rc<Self>) {
        let Some(ui) = self.ui() else {
            return;
        };
        let query = ui.global::<AppState>().get_journal_search().to_string();
        let generation = {
            let mut state = self.state.borrow_mut();
            state.journal_search = query;
            state.journal_search_generation = state.journal_search_generation.wrapping_add(1);
            state.journal_search_generation
        };
        let weak = Rc::downgrade(self);
        slint::Timer::single_shot(
            Duration::from_millis(super::SEARCH_DEBOUNCE_MS),
            move || {
                if let Some(this) = weak.upgrade()
                    && this.state.borrow().journal_search_generation == generation
                    && let Some(ui) = this.ui()
                {
                    this.refresh_journal_list(&ui);
                }
            },
        );
    }

    fn filter_journal_tag(&self, label: &str) {
        {
            let mut state = self.state.borrow_mut();
            if state.journal_tag_filter.eq_ignore_ascii_case(label) {
                state.journal_tag_filter.clear();
            } else {
                label.clone_into(&mut state.journal_tag_filter);
            }
        }
        if let Some(ui) = self.ui() {
            self.refresh_journal_list(&ui);
        }
    }

    fn apply_journal_prompt(&self, index: i32) {
        let Some(ui) = self.ui() else {
            return;
        };
        let Some(prompt) = usize::try_from(index).ok().and_then(|i| PROMPTS.get(i)) else {
            return;
        };
        let state = ui.global::<AppState>();
        let current = state.get_journal_content().to_string();
        let next = if current.trim().is_empty() {
            (*prompt).to_owned()
        } else if current.ends_with('\n') {
            format!("{current}{prompt}")
        } else {
            format!("{current}\n\n{prompt}")
        };
        state.set_journal_count(format::words_chars_ru(&next).into());
        state.set_journal_content(next.into());
        // A prompt changes the text, so leaving the screen must autosave it.
        self.state.borrow_mut().journal_dirty = true;
    }

    fn recount_journal(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let state = ui.global::<AppState>();
        let content = state.get_journal_content().to_string();
        state.set_journal_count(format::words_chars_ru(&content).into());
    }

    fn request_delete_journal(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let state = ui.global::<AppState>();
        if state.get_journal_has_entry() {
            state.set_confirm_delete_journal(true);
        }
    }

    fn cancel_delete_journal(&self) {
        if let Some(ui) = self.ui() {
            ui.global::<AppState>().set_confirm_delete_journal(false);
        }
    }

    fn delete_journal(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let date = self.state.borrow().journal_date;
        let removed = self.services.journal.get(date).ok().flatten();
        match self.services.journal.delete(date) {
            Ok(deleted) => {
                if deleted && let Some(entry) = removed {
                    self.state.borrow_mut().undo = Some(UndoAction::Journal(entry));
                }
                self.refresh_journal();
                if deleted {
                    toast_undo(&ui, "Запись дневника удалена");
                }
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn export_journal(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let today = self.today();
        let start = NaiveDate::from_ymd_opt(2000, 1, 1).unwrap_or(today);
        let Some(range) = DateRange::new(start, today).ok() else {
            return;
        };
        let entries = match self.services.journal.list(range) {
            Ok(entries) => entries,
            Err(error) => {
                fail(&ui, error.user_message());
                return;
            }
        };
        if entries.is_empty() {
            fail(&ui, "Дневник пуст — нечего экспортировать");
            return;
        }
        let markdown = render_markdown(&entries);
        let directory = self.services.exports_dir.join("reports");
        let path = directory.join(format!("journal-{today}.md"));
        let written =
            std::fs::create_dir_all(&directory).and_then(|()| std::fs::write(&path, markdown));
        match written {
            Ok(()) => toast(&ui, format!("Дневник сохранён: {}", path.display()), false),
            Err(error) => fail(&ui, format!("Не удалось сохранить дневник: {error}")),
        }
    }
}
