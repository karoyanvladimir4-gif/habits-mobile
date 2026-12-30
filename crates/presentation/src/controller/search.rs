//! Global search screen: queries habits, diary, tracked time and sleep notes.

use std::rc::Rc;
use std::time::Duration;

use habits_application::{SearchHit, SearchKind, SearchResults};
use habits_domain::ids::HabitId;
use slint::{ComponentHandle as _, ModelRc, VecModel};

use super::{AppController, UndoAction, fail, parse_date, parse_id, toast_undo};
use crate::{Actions, AppState, SearchRow};

impl AppController {
    pub(super) fn bind_search(self: &Rc<Self>, actions: &Actions) {
        {
            let this = Rc::clone(self);
            actions.on_run_search(move || this.run_search());
        }
        {
            let this = Rc::clone(self);
            actions.on_open_search_result(move |kind, reference| {
                this.open_search_result(kind, reference.as_str());
            });
        }
        {
            let this = Rc::clone(self);
            actions.on_quick_search_action(move |kind, reference| {
                this.quick_search_action(kind, reference.as_str());
            });
        }
    }

    pub(super) fn refresh_search(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let query = ui.global::<AppState>().get_search_query().to_string();
        let state = ui.global::<AppState>();
        let trimmed = query.trim();
        if trimmed.chars().count() < 2 {
            state.set_search_summary(
                "Введите минимум 2 символа — поиск идёт по всем данным на этом устройстве.".into(),
            );
            state.set_search_habits(empty_rows());
            state.set_search_journal(empty_rows());
            state.set_search_time(empty_rows());
            state.set_search_sleep(empty_rows());
            return;
        }
        match self.services.search.search(trimmed) {
            Ok(results) => populate_search(&state, &results),
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    /// Live global search: searches habits, journal, time and sleep in one
    /// query, but only once typing pauses for [`super::SEARCH_DEBOUNCE_MS`].
    fn run_search(self: &Rc<Self>) {
        let generation = {
            let mut state = self.state.borrow_mut();
            state.global_search_generation = state.global_search_generation.wrapping_add(1);
            state.global_search_generation
        };
        let weak = Rc::downgrade(self);
        slint::Timer::single_shot(
            Duration::from_millis(super::SEARCH_DEBOUNCE_MS),
            move || {
                if let Some(this) = weak.upgrade()
                    && this.state.borrow().global_search_generation == generation
                {
                    this.refresh_search();
                }
            },
        );
    }

    /// One-tap quick action from a search result. Habits are toggled for
    /// today; the search list and Today board refresh immediately, and the
    /// toast offers to undo the change.
    fn quick_search_action(&self, kind: i32, reference: &str) {
        let Some(ui) = self.ui() else {
            return;
        };
        if kind != 0 {
            return;
        }
        let habit_id: HabitId = match parse_id(reference, "habit") {
            Ok(value) => value,
            Err(message) => {
                fail(&ui, message);
                return;
            }
        };
        let today = self.today();
        let previous = self
            .services
            .habits
            .entry_for(habit_id, today)
            .ok()
            .flatten();
        let name = self
            .services
            .habits
            .get_habit(habit_id)
            .map_or_else(|_| "Привычка".to_owned(), |habit| habit.name.to_string());
        match self.services.habits.toggle_habit_with_offset(
            habit_id,
            today,
            Some(self.habit_offset_minutes()),
        ) {
            Ok(entry) => {
                let message = if entry.as_ref().is_some_and(|entry| entry.completed) {
                    format!("{name}: отмечено на сегодня")
                } else if entry.is_some() {
                    format!("{name}: пропуск на сегодня")
                } else {
                    format!("{name}: отметка снята")
                };
                self.state.borrow_mut().undo = Some(UndoAction::HabitEntry {
                    habit_id,
                    date: today,
                    previous: previous.map(Box::new),
                });
                toast_undo(&ui, message);
                self.refresh_search();
                if ui.global::<AppState>().get_page() == 0 {
                    self.refresh_today();
                }
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn open_search_result(&self, kind: i32, reference: &str) {
        let Some(ui) = self.ui() else {
            return;
        };
        match kind {
            0 => {
                self.navigate(1);
                self.edit_habit(reference);
            }
            1 => match parse_date(reference) {
                Ok(date) => {
                    if !self.state.borrow().settings.features.journal {
                        fail(&ui, "Дневник отключён в настройках");
                        return;
                    }
                    self.state.borrow_mut().journal_date = date;
                    self.navigate(3);
                }
                Err(message) => fail(&ui, message),
            },
            _ => self.navigate(0),
        }
    }
}

fn empty_rows() -> ModelRc<SearchRow> {
    ModelRc::new(VecModel::from(Vec::<SearchRow>::new()))
}

fn kind_code(kind: SearchKind) -> i32 {
    match kind {
        SearchKind::Habit => 0,
        SearchKind::Journal => 1,
        SearchKind::Time => 2,
        SearchKind::Sleep => 3,
    }
}

fn to_rows(hits: &[SearchHit]) -> Vec<SearchRow> {
    hits.iter()
        .map(|hit| SearchRow {
            kind: kind_code(hit.kind),
            title: hit.title.clone().into(),
            subtitle: hit.subtitle.clone().into(),
            meta: hit.meta.clone().into(),
            date_text: hit.date_text().into(),
            reference: hit.reference.clone().into(),
            quick_label: if hit.kind == SearchKind::Habit {
                crate::i18n::tr("Отметить").into()
            } else {
                slint::SharedString::new()
            },
        })
        .collect()
}

fn populate_search(state: &AppState, results: &SearchResults) {
    state.set_search_habits(ModelRc::new(VecModel::from(to_rows(&results.habits))));
    state.set_search_journal(ModelRc::new(VecModel::from(to_rows(&results.journal))));
    state.set_search_time(ModelRc::new(VecModel::from(to_rows(&results.time))));
    state.set_search_sleep(ModelRc::new(VecModel::from(to_rows(&results.sleep))));
    let summary = if results.is_empty() {
        format!(
            "По запросу «{}» ничего не найдено. Попробуйте другое слово.",
            results.query
        )
    } else {
        format!(
            "Найдено: {} · привычки {}, дневник {}, время {}, сон {}",
            results.total(),
            results.habits.len(),
            results.journal.len(),
            results.time.len(),
            results.sleep.len()
        )
    };
    state.set_search_summary(summary.into());
}
