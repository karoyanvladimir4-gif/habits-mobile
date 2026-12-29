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
        let state = ui.global::<AppState>();
        state.set_show_onboarding(true);
        state.set_onboarding_step(0);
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
        let _ = self.update_settings(|settings| settings.onboarding_done = true);
        if let Some(ui) = self.ui() {
            ui.global::<AppState>().set_show_onboarding(false);
            super::request_refocus(&ui);
            self.show_page(0);
        }
    }
}
