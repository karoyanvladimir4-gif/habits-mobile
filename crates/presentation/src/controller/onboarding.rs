//! First-launch onboarding: concept, starter templates and completion.

use std::rc::Rc;

use slint::{ComponentHandle as _, Model as _, ModelRc, VecModel};

use super::{AppController, fail, toast};
use crate::{Actions, AppState, TemplateChip};

impl AppController {
    pub(super) fn bind_onboarding(self: &Rc<Self>, actions: &Actions) {
        {
            let this = Rc::clone(self);
            actions.on_onboarding_next(move || this.onboarding_next());
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_onboarding_template(move |index| {
                this.toggle_onboarding_template(index);
            });
        }
        {
            let this = Rc::clone(self);
            actions.on_onboarding_finish(move || this.onboarding_finish());
        }
        {
            let this = Rc::clone(self);
            actions.on_onboarding_skip(move || this.onboarding_finish());
        }
        {
            let this = Rc::clone(self);
            actions.on_set_onboarding_goal(move |goal| this.set_onboarding_goal(goal.as_str()));
        }
    }

    pub(super) fn show_onboarding(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        // Starter templates that are not already present among active habits,
        // named in the active language, so replaying onboarding never creates
        // duplicates.
        let chips: Vec<TemplateChip> = self
            .starter_habits()
            .iter()
            .map(|starter| TemplateChip {
                label: starter.text.name.into(),
                selected: false,
            })
            .collect();
        let settings = self.state.borrow().settings.clone();
        let language = match settings.language {
            habits_domain::settings::Language::Hy => 1,
            habits_domain::settings::Language::En => 2,
            habits_domain::settings::Language::Ru => 0,
        };
        let state = ui.global::<AppState>();
        state.set_show_onboarding(true);
        state.set_onboarding_step(0);
        state.set_settings_language(language);
        state.set_onboarding_goal(settings.onboarding_goal.clone().into());
        state.set_onboarding_templates(ModelRc::new(VecModel::from(chips)));
    }

    /// Stores the goal chosen on the first screen and softly preselects
    /// matching starter habits (never forced: chips remain toggleable).
    fn set_onboarding_goal(&self, goal: &str) {
        let Some(ui) = self.ui() else {
            return;
        };
        if !matches!(goal, "" | "study" | "work" | "health" | "sleep" | "calm") {
            return;
        }
        if self
            .update_settings(|settings| goal.clone_into(&mut settings.onboarding_goal))
            .is_err()
        {
            return;
        }
        let state = ui.global::<AppState>();
        state.set_onboarding_goal(goal.into());
        let preferred: &[&str] = match goal {
            "study" => &["Чтение", "Английский", "Сон до 23:00"],
            "work" => &["Медитация", "Прогулка", "Сон до 23:00"],
            "health" => &["Вода", "Зарядка", "Прогулка"],
            "sleep" => &["Сон до 23:00", "Без сахара", "Медитация"],
            "calm" => &["Медитация", "Чтение", "Прогулка"],
            _ => &[],
        };
        let starters = self.starter_habits();
        let chips: Vec<TemplateChip> = starters
            .iter()
            .enumerate()
            .map(|(index, starter)| {
                let current = state
                    .get_onboarding_templates()
                    .iter()
                    .nth(index)
                    .is_some_and(|chip| chip.selected);
                let selected = if preferred.is_empty() {
                    current
                } else {
                    preferred.contains(&starter.text.name)
                };
                TemplateChip {
                    label: starter.text.name.into(),
                    selected,
                }
            })
            .collect();
        state.set_onboarding_templates(ModelRc::new(VecModel::from(chips)));
    }

    fn toggle_onboarding_template(&self, index: i32) {
        let Some(ui) = self.ui() else {
            return;
        };
        let state = ui.global::<AppState>();
        let model = state.get_onboarding_templates();
        let mut chips: Vec<TemplateChip> = model.iter().collect();
        if let Some(chip) = usize::try_from(index).ok().and_then(|i| chips.get_mut(i)) {
            chip.selected = !chip.selected;
            state.set_onboarding_templates(ModelRc::new(VecModel::from(chips)));
        }
    }

    fn onboarding_next(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let state = ui.global::<AppState>();
        let step = state.get_onboarding_step();
        if step == 0 {
            state.set_onboarding_step(1);
            return;
        }
        if step >= 2 {
            self.onboarding_finish();
            return;
        }
        // Step 1: create the selected starter habits, with names, units and
        // descriptions in the active language.
        let list = self.starter_habits();
        let chips = state.get_onboarding_templates();
        let selected_count = chips.iter().filter(|chip| chip.selected).count();
        if selected_count > 3 {
            toast(
                &ui,
                "Совет: начните с 3 привычек — остальные легко добавить позже",
                false,
            );
        }
        let mut created = 0_u32;
        for (index, chip) in chips.iter().enumerate() {
            if !chip.selected {
                continue;
            }
            let Some(starter) = list.get(index) else {
                continue;
            };
            let command = Self::template_command(&starter.template, &starter.text);
            match self.services.habits.create_habit(command) {
                Ok(_) => created += 1,
                Err(error) => {
                    fail(&ui, error.user_message());
                    return;
                }
            }
        }
        if created > 0 {
            toast(&ui, format!("Создано привычек: {created}"), false);
        }
        state.set_onboarding_step(2);
    }

    fn onboarding_finish(&self) {
        let first_time = !self.state.borrow().settings.onboarding_done;
        let _ = self.update_settings(|settings| {
            settings.onboarding_done = true;
            // New users start in simple mode: only Today and Habits are shown
            // until they turn other sections on in Settings.
            if first_time {
                settings.simple_mode = true;
            }
        });
        if let Some(ui) = self.ui() {
            ui.global::<AppState>().set_show_onboarding(false);
            super::request_refocus(&ui);
            self.show_page(0);
        }
    }
}
