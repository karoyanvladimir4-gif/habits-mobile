//! Habits screen: list, archive, creation/editing form, filters and templates.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::rc::Rc;
use std::time::Duration;

use chrono::{Days, Local, NaiveDate, NaiveTime};
use habits_application::NewHabit;
use habits_application::templates::{
    HABIT_PALETTE, HabitTemplate, habit_sets, palette_index, templates,
};
use habits_domain::days::DayOfWeek;
use habits_domain::habit::{HabitSchedule, HabitSubtask};
use habits_domain::ids::HabitId;
use slint::{ComponentHandle as _, ModelRc, VecModel};

use super::draft::{HabitDraft, load_or_default};
use super::{
    AppController, SEARCH_DEBOUNCE_MS, UndoAction, change_line_ru, fail, hex_color, parse_date,
    parse_id, toast, toast_undo,
};
use crate::format;
use crate::{Actions, AppState, HabitCard, HeatCell, SuggestedHabit};

const ALL_CATEGORIES: &str = "Все";

/// Longest habit name accepted by the domain (`HabitName`); checked early so
/// the quick-add field can show a friendly, localised message.
const HABIT_NAME_MAX_CHARS: usize = 120;

/// A built-in template together with its text in the active language.
pub(super) struct StarterHabit {
    pub index: usize,
    pub template: HabitTemplate,
    pub text: format::TemplateText,
}

fn category_label(category: &str) -> String {
    format::truncate_chars(category.trim(), 12)
}

impl AppController {
    pub(super) fn bind_habits(self: &Rc<Self>, actions: &Actions) {
        {
            let this = Rc::clone(self);
            actions.on_open_habit_form(move || this.open_habit_form());
        }
        {
            let this = Rc::clone(self);
            actions.on_cancel_habit(move || this.cancel_habit());
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_new_day(move |index| this.toggle_new_day(index));
        }
        {
            let this = Rc::clone(self);
            actions.on_save_habit(move || this.save_habit());
        }
        {
            let this = Rc::clone(self);
            actions.on_archive_habit(move |id| this.archive_habit(id.as_str()));
        }
        {
            let this = Rc::clone(self);
            actions.on_unarchive_habit(move |id| this.unarchive_habit(id.as_str()));
        }
        {
            let this = Rc::clone(self);
            actions.on_edit_habit(move |id| this.edit_habit(id.as_str()));
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_habit_pin(move |id| this.toggle_habit_pin(id.as_str()));
        }
        {
            let this = Rc::clone(self);
            actions.on_quick_add_habit(move || this.quick_add_habit());
        }
        {
            let this = Rc::clone(self);
            actions.on_quick_add_name_edited(move || this.quick_add_name_edited());
        }
        {
            let this = Rc::clone(self);
            actions.on_quick_add_suggested(move |index| this.quick_add_suggested(index));
        }
        {
            let this = Rc::clone(self);
            actions.on_set_habit_color(move |index| this.set_habit_color(index));
        }
        {
            let this = Rc::clone(self);
            actions.on_set_habit_icon(move |index| this.set_habit_icon(index));
        }
        {
            let this = Rc::clone(self);
            actions.on_set_habit_tracking_kind(move |kind| this.set_habit_tracking_kind(kind));
        }
        {
            let this = Rc::clone(self);
            actions.on_select_habit_routine(move |index| this.select_habit_routine(index));
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_habit_negative(move || this.toggle_habit_negative());
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_habit_at_most(move || this.toggle_habit_at_most());
        }
        {
            let this = Rc::clone(self);
            actions.on_cycle_habit_next(move || this.cycle_habit_next());
        }
        {
            let this = Rc::clone(self);
            actions.on_discard_habit_draft(move || this.discard_habit_draft());
        }
        {
            let this = Rc::clone(self);
            actions.on_preview_habit_schedule(move || this.preview_habit_schedule());
        }
        {
            let this = Rc::clone(self);
            actions.on_quick_add_set(move |index| this.quick_add_set(index));
        }
        {
            let this = Rc::clone(self);
            actions.on_move_habit(move |id, delta| this.move_habit(id.as_str(), delta));
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_habit_category(move |category| {
                this.toggle_habit_category(category.as_str());
            });
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_habit_selection_mode(move || this.toggle_habit_selection_mode());
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_habit_selected(move |id| this.toggle_habit_selected(id.as_str()));
        }
        {
            let this = Rc::clone(self);
            actions.on_select_all_habits(move || this.select_all_habits());
        }
        {
            let this = Rc::clone(self);
            actions.on_bulk_archive_habits(move || this.bulk_archive_habits());
        }
        {
            let this = Rc::clone(self);
            actions.on_bulk_pin_habits(move |pinned| this.bulk_pin_habits(pinned));
        }
        {
            let this = Rc::clone(self);
            actions.on_bulk_set_category(move || this.bulk_set_category());
        }
        {
            let this = Rc::clone(self);
            actions.on_detail_accept_suggestion(move || this.detail_accept_suggestion());
        }
        {
            let this = Rc::clone(self);
            actions.on_detail_dismiss_suggestion(move || this.detail_dismiss_suggestion());
        }
        {
            let this = Rc::clone(self);
            actions.on_detail_toggle_day(move |date| this.detail_toggle_day(date.as_str()));
        }
        {
            let this = Rc::clone(self);
            actions.on_run_habit_search(move || this.run_habit_search());
        }
        {
            let this = Rc::clone(self);
            actions.on_filter_habit_category(move |label| {
                this.filter_habit_category(label.as_str());
            });
        }
        {
            let this = Rc::clone(self);
            actions.on_request_delete_habit(move |id| this.request_delete_habit(id.as_str()));
        }
        {
            let this = Rc::clone(self);
            actions.on_delete_habit(move |id| this.delete_habit(id.as_str()));
        }
        {
            let this = Rc::clone(self);
            actions.on_cancel_delete_habit(move || this.cancel_delete_habit());
        }
        {
            let this = Rc::clone(self);
            actions.on_toggle_archive_visibility(move || {
                if let Some(ui) = this.ui() {
                    let state = ui.global::<AppState>();
                    state.set_show_archive(!state.get_show_archive());
                }
            });
        }
        {
            let this = Rc::clone(self);
            actions.on_open_habit_detail(move |id| this.open_habit_detail(id.as_str()));
        }
        {
            let this = Rc::clone(self);
            actions.on_close_habit_detail(move || this.close_habit_detail());
        }
        {
            let this = Rc::clone(self);
            actions.on_detail_mark_today(move || this.detail_mark_today());
        }
        {
            let this = Rc::clone(self);
            actions.on_detail_mark_yesterday(move || this.detail_mark_yesterday());
        }
        {
            let this = Rc::clone(self);
            actions.on_detail_skip_today(move || this.detail_skip_today());
        }
        {
            let this = Rc::clone(self);
            actions.on_detail_pause_week(move || this.detail_pause_week());
        }
        {
            let this = Rc::clone(self);
            actions.on_detail_unpause(move || this.detail_unpause());
        }
        {
            let this = Rc::clone(self);
            actions.on_detail_save_note(move || this.detail_save_note());
        }
        {
            let this = Rc::clone(self);
            actions.on_detail_edit(move || this.detail_edit());
        }
    }

    /// Lower-cased names of active habits, used to hide suggested habits that
    /// are already in the user's list (in either the active or base language).
    fn active_habit_names(&self) -> std::collections::BTreeSet<String> {
        self.services
            .habits
            .list_habits(false)
            .unwrap_or_default()
            .into_iter()
            .map(|habit| habit.name.as_str().trim().to_lowercase())
            .collect()
    }

    /// Built-in templates that the user does not have yet, with text in the
    /// active language. Onboarding lists these as selectable chips; the Habits
    /// screen shows them as one-tap suggestions.
    pub(super) fn starter_habits(&self) -> Vec<StarterHabit> {
        let existing = self.active_habit_names();
        templates()
            .into_iter()
            .enumerate()
            .filter_map(|(index, template)| {
                let text = format::template_text(index);
                if existing.contains(&template.name.trim().to_lowercase())
                    || existing.contains(&text.name.trim().to_lowercase())
                {
                    return None;
                }
                Some(StarterHabit {
                    index,
                    template,
                    text,
                })
            })
            .collect()
    }

    /// `NewHabit` command for a built-in template in the active language.
    pub(super) fn template_command(
        template: &HabitTemplate,
        text: &format::TemplateText,
    ) -> NewHabit {
        NewHabit {
            name: text.name.to_owned(),
            schedule: template.schedule.clone(),
            target: template.target,
            description: text.description.to_owned(),
            category: text.category.to_owned(),
            unit: text.unit.to_owned(),
            color: template.color.to_owned(),
            icon: 0,
            reminder: None,
            paused_until: None,
            goal_total: None,
            challenge_days: None,
            min_amount: None,
            stretch_amount: None,
            goal_deadline: None,
            negative: false,
            routine: String::new(),
            subtasks: Vec::new(),
            weekday_targets: BTreeMap::new(),
            next_habit_id: None,
            start_date: None,
            end_date: None,
            direction: habits_domain::habit::HabitDirection::AtLeast,
            motivation: String::new(),
            cue: String::new(),
            if_then: String::new(),
            reminders: Vec::new(),
        }
    }

    pub(super) fn refresh_habits(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let today = self.today();
        let week_start = self.week_start();
        let overview = match self.services.habits.overview(true, today, week_start) {
            Ok(overview) => overview,
            Err(error) => {
                fail(&ui, error.user_message());
                return;
            }
        };

        // Suggested habits: built-in templates that are not in the list yet,
        // already formatted as chip labels ("+ Вода · 8 стаканов").
        let active_names: std::collections::BTreeSet<String> = overview
            .iter()
            .filter(|item| item.habit.is_active())
            .map(|item| item.habit.name.as_str().trim().to_lowercase())
            .collect();
        let suggestions: Vec<SuggestedHabit> = templates()
            .into_iter()
            .enumerate()
            .filter_map(|(index, template)| {
                let text = format::template_text(index);
                if active_names.contains(&template.name.trim().to_lowercase())
                    || active_names.contains(&text.name.trim().to_lowercase())
                {
                    return None;
                }
                let hint = if (template.target - 1.0).abs() > f64::EPSILON {
                    format!(" · {}", format::target_ru(template.target, text.unit))
                } else {
                    String::new()
                };
                Some(SuggestedHabit {
                    index: i32::try_from(index).unwrap_or(0),
                    label: format!("+ {}{hint}", text.name).into(),
                })
            })
            .collect();

        // Category chips: the most used categories, truncated for compactness.
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for item in &overview {
            let label = category_label(&item.habit.category);
            if !label.is_empty() {
                *counts.entry(label).or_default() += 1;
            }
        }
        let mut ranked: Vec<(String, usize)> = counts.into_iter().collect();
        ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let mut categories = vec![ALL_CATEGORIES.to_owned()];
        categories.extend(ranked.into_iter().take(4).map(|(label, _)| label));

        let (search, mut category_filter) = {
            let state = self.state.borrow();
            (
                state.habit_search.clone(),
                state.habit_category_filter.clone(),
            )
        };
        if !categories.contains(&category_filter) {
            ALL_CATEGORIES.clone_into(&mut category_filter);
            self.state
                .borrow_mut()
                .habit_category_filter
                .clone_from(&category_filter);
        }
        let query = search.trim().to_lowercase();

        let (collapsed_categories, selection, selection_mode) = {
            let state = self.state.borrow();
            (
                state.settings.collapsed_categories.clone(),
                state.habit_selection.clone(),
                state.habit_selection_mode,
            )
        };
        let mut grouped: Vec<(String, Vec<HabitCard>)> = Vec::new();
        let mut archived = Vec::new();
        let mut active_total = 0_i32;
        for item in overview {
            let habit = item.habit;
            let is_active = habit.is_active();
            if is_active {
                active_total += 1;
            }
            if category_filter != ALL_CATEGORIES
                && category_label(&habit.category) != category_filter
            {
                continue;
            }
            if !query.is_empty() {
                let haystack = format!(
                    "{} {} {}",
                    habit.name.as_str(),
                    habit.category,
                    habit.description
                )
                .to_lowercase();
                if !haystack.contains(&query) {
                    continue;
                }
            }
            let mut detail_parts = vec![if habit.negative {
                if item.total_completed == 0 {
                    "Дней без срыва: 0".to_owned()
                } else {
                    format!("Дней без срыва: {}", item.total_completed)
                }
            } else if item.total_completed == 0 {
                "Пока без отметок".to_owned()
            } else {
                format!(
                    "Выполнено: {} · рекорд: {}",
                    item.total_completed,
                    format::streak_ru(item.longest_streak.max(1), item.streak_unit)
                )
            }];
            if let Some(min) = habit.min_amount {
                detail_parts.push(format!("минимум {}", format::number_ru(min)));
            }
            if let Some(stretch) = habit.stretch_amount {
                detail_parts.push(format!("сверх цели {}", format::number_ru(stretch)));
            }
            if let Some(until) = item.paused_until
                && until >= today
            {
                detail_parts.push(format!("пауза до {}", format::short_date_ru(until)));
            }
            if let Some(goal) = item.goal_total {
                let mut goal_text = format!(
                    "цель: {} из {}",
                    format::number_ru(item.goal_amount.min(goal)),
                    format::number_ru(goal)
                );
                if let Some(deadline) = item.goal_deadline {
                    let _ = write!(goal_text, " к {}", format::short_date_ru(deadline));
                }
                if let Some(forecast) = item.goal_forecast_date
                    && item.goal_amount < goal
                {
                    let _ = write!(goal_text, " · прогноз {}", format::short_date_ru(forecast));
                }
                detail_parts.push(goal_text);
            }
            if let Some(days) = item.challenge_days {
                detail_parts.push(format!(
                    "испытание: {} из {} дн.",
                    item.challenge_done.min(u32::from(days)),
                    days
                ));
            }
            let details = detail_parts.join(" · ");
            let progress = item.week_quota.map_or_else(String::new, |quota| {
                format!("{} из {} на неделе", item.week_done, quota)
            });
            let card = HabitCard {
                id: habit.id.to_string().into(),
                name: habit.name.to_string().into(),
                schedule: format::schedule_ru(&habit.schedule).into(),
                target: format::target_ru(habit.target.value(), &habit.unit).into(),
                streak: if item.current_streak > 0 {
                    format::streak_ru(item.current_streak, item.streak_unit).into()
                } else {
                    slint::SharedString::new()
                },
                category: habit.category.clone().into(),
                archived: !is_active,
                color: hex_color(&habit.color),
                icon: i32::try_from(habit.icon).unwrap_or(0),
                pinned: habit.pinned,
                details: details.into(),
                progress: progress.into(),
                has_entries: item.has_entries,
                is_header: false,
                collapsed: false,
                header_count: slint::SharedString::new(),
                selected: selection.contains(&habit.id),
            };
            if is_active {
                let group = if habit.category.trim().is_empty() {
                    crate::i18n::tr("Без категории")
                } else {
                    habit.category.trim().to_owned()
                };
                if let Some((_, cards)) = grouped.iter_mut().find(|(key, _)| *key == group) {
                    cards.push(card);
                } else {
                    grouped.push((group, vec![card]));
                }
            } else {
                archived.push(card);
            }
        }
        // Flatten category groups into the ledger with a collapsible header
        // row before each group.
        let mut active: Vec<HabitCard> = Vec::new();
        for (group, cards) in grouped {
            let count = cards.len();
            let collapsed = collapsed_categories.contains(&group);
            active.push(HabitCard {
                id: slint::SharedString::new(),
                name: group.clone().into(),
                schedule: slint::SharedString::new(),
                target: slint::SharedString::new(),
                streak: slint::SharedString::new(),
                category: group.clone().into(),
                archived: false,
                color: hex_color("#918879"),
                icon: 0,
                pinned: false,
                details: slint::SharedString::new(),
                progress: slint::SharedString::new(),
                has_entries: false,
                is_header: true,
                collapsed,
                header_count: format!("{count}").into(),
                selected: false,
            });
            if !collapsed {
                active.extend(cards);
            }
        }

        // Starter sets: whole mini-routines that can be added with one tap.
        let set_rows: Vec<SuggestedHabit> = habit_sets()
            .iter()
            .enumerate()
            .filter_map(|(index, set)| {
                let missing = set
                    .habit_indices
                    .iter()
                    .filter(|&&template_index| {
                        let Some(template) = templates().get(template_index).cloned() else {
                            return false;
                        };
                        let text = format::template_text(template_index);
                        !active_names.contains(&template.name.trim().to_lowercase())
                            && !active_names.contains(&text.name.trim().to_lowercase())
                    })
                    .count();
                if missing == 0 {
                    return None;
                }
                Some(SuggestedHabit {
                    index: i32::try_from(index).unwrap_or(0),
                    label: format!(
                        "{} · {} из {}",
                        crate::i18n::tr(set.title),
                        missing,
                        set.habit_indices.len()
                    )
                    .into(),
                })
            })
            .collect();

        let state = ui.global::<AppState>();
        state.set_habits(ModelRc::new(VecModel::from(active)));
        state.set_archived_habits(ModelRc::new(VecModel::from(archived)));
        state.set_habits_total(active_total);
        state.set_suggested_habits(ModelRc::new(VecModel::from(suggestions)));
        state.set_habit_sets(ModelRc::new(VecModel::from(set_rows)));
        state.set_habits_selection_mode(selection_mode);
        state.set_habits_selected_count(selection.len().to_string().into());
        let category_model: Vec<slint::SharedString> =
            categories.into_iter().map(Into::into).collect();
        state.set_habit_categories(ModelRc::new(VecModel::from(category_model)));
        state.set_habit_category_filter(category_filter.into());
        if active_total == 0 {
            state.set_habits_empty_title(crate::i18n::tr("Пока нет активных привычек").into());
            state.set_habits_empty_body(
                crate::i18n::tr(
                    "Начните с одной: маленькая ежедневная привычка надёжнее большой цели.",
                )
                .into(),
            );
        } else {
            state.set_habits_empty_title(crate::i18n::tr("Ничего не найдено").into());
            state.set_habits_empty_body(
                crate::i18n::tr(
                    "Измените запрос или выберите другую категорию — или добавьте привычку выше.",
                )
                .into(),
            );
        }
    }

    pub(super) fn open_habit_form(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        self.state.borrow_mut().habit_form_editing = None;
        let default_reminder = self
            .state
            .borrow()
            .settings
            .default_habit_reminder
            .map_or_else(String::new, |time| time.format("%H:%M").to_string());
        let state = ui.global::<AppState>();
        // Anything typed in the quick-add field travels into the editor as the
        // starting name, so "Настроить подробнее" continues where the user left off.
        let draft = format::collapse_whitespace(state.get_habit_draft_name().as_str());
        state.set_habit_draft_name("".into());
        state.set_show_habit_form(true);
        state.set_habit_form_editing(false);
        state.set_habit_form_title(crate::i18n::tr("Новая привычка").into());
        state.set_habit_form_submit(crate::i18n::tr("Создать").into());
        state.set_new_habit_name(draft.clone().into());
        state.set_new_habit_target("1".into());
        state.set_new_habit_unit(crate::i18n::tr("раз").into());
        state.set_new_habit_category("".into());
        state.set_new_habit_description("".into());
        state.set_new_habit_reminder(default_reminder.into());
        state.set_new_habit_pause("".into());
        state.set_new_habit_goal("".into());
        state.set_new_habit_challenge("".into());
        state.set_new_habit_min("".into());
        state.set_new_habit_stretch("".into());
        state.set_new_habit_goal_deadline("".into());
        state.set_new_habit_subtasks("".into());
        clear_weekday_target_fields(&state);
        state.set_new_habit_month_days("".into());
        state.set_new_habit_routine(0);
        state.set_new_habit_negative(false);
        state.set_new_habit_color(0);
        state.set_new_habit_icon(0);
        state.set_new_habit_kind(0);
        state.set_new_habit_schedule(0);
        state.set_new_habit_number("".into());
        state.set_new_day_0(false);
        state.set_new_day_1(false);
        state.set_new_day_2(false);
        state.set_new_day_3(false);
        state.set_new_day_4(false);
        state.set_new_day_5(false);
        state.set_new_day_6(false);
        state.set_confirm_delete_habit("".into());
        state.set_habit_draft_restored(false);
        self.populate_next_habit(&state, None);

        // Restore an unsaved draft (autosaved while typing or kept on Cancel).
        let draft_path = HabitDraft::path_in(&self.services.data_dir);
        if let Some(mut restored) = load_or_default(&draft_path) {
            if restored.name.is_empty() && !draft.is_empty() {
                restored.name.clone_from(&draft);
            }
            apply_habit_draft(&state, &restored);
            let selected = restored.next_habit.parse::<HabitId>().ok();
            self.populate_next_habit(&state, selected);
            state.set_habit_draft_restored(true);
            let snapshot = serde_json::to_string(&restored).ok();
            self.state.borrow_mut().habit_draft_snapshot = snapshot;
        }
        let _ = self.update_form_preview(&state);
    }

    fn cancel_habit(&self) {
        // Keep what the user typed: the draft is saved and offered next time.
        self.autosave_habit_draft_if_needed();
        self.state.borrow_mut().habit_form_editing = None;
        if let Some(ui) = self.ui() {
            let state = ui.global::<AppState>();
            state.set_show_habit_form(false);
            state.set_habit_form_editing(false);
        }
    }

    /// Persists the open "New habit" form as a draft when it changed since the
    /// last write. Edit mode never touches the draft.
    pub(super) fn autosave_habit_draft_if_needed(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let state = ui.global::<AppState>();
        if !state.get_show_habit_form() || state.get_habit_form_editing() {
            return;
        }
        let next_habit = {
            let internal = self.state.borrow();
            if internal.form_next_index == 0 {
                String::new()
            } else {
                internal
                    .form_next_candidates
                    .get(internal.form_next_index - 1)
                    .map(|(id, _)| id.to_string())
                    .unwrap_or_default()
            }
        };
        let draft = capture_habit_draft(&state, next_habit);
        let serialized = if draft.is_meaningful() {
            serde_json::to_string(&draft).ok()
        } else {
            None
        };
        if self.state.borrow().habit_draft_snapshot == serialized {
            return;
        }
        let path = HabitDraft::path_in(&self.services.data_dir);
        match &serialized {
            Some(_) => {
                if draft.save(&path).is_err() {
                    return;
                }
            }
            None => HabitDraft::clear(&path),
        }
        self.state.borrow_mut().habit_draft_snapshot = serialized;
    }

    fn discard_habit_draft(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let path = HabitDraft::path_in(&self.services.data_dir);
        HabitDraft::clear(&path);
        self.state.borrow_mut().habit_draft_snapshot = None;
        self.open_habit_form();
        toast(&ui, "Черновик сброшен", false);
    }

    /// Fills the "next habit" picker with all active habits except the one
    /// being edited and selects `selected` (index 0 means "none").
    fn populate_next_habit(&self, state: &AppState, selected: Option<HabitId>) {
        let editing = self.state.borrow().habit_form_editing;
        let candidates: Vec<(HabitId, String)> = self
            .services
            .habits
            .list_habits(false)
            .unwrap_or_default()
            .into_iter()
            .filter(|habit| Some(habit.id) != editing)
            .map(|habit| (habit.id, habit.name.to_string()))
            .collect();
        let index = selected
            .and_then(|id| candidates.iter().position(|(cid, _)| *cid == id))
            .map_or(0, |position| position + 1);
        {
            let mut internal = self.state.borrow_mut();
            internal.form_next_candidates = candidates;
            internal.form_next_index = index;
        }
        self.update_next_habit_label(state);
    }

    fn update_next_habit_label(&self, state: &AppState) {
        let label = {
            let internal = self.state.borrow();
            if internal.form_next_index == 0 {
                "Нет".to_owned()
            } else {
                internal
                    .form_next_candidates
                    .get(internal.form_next_index - 1)
                    .map_or_else(|| "Нет".to_owned(), |(_, name)| name.clone())
            }
        };
        state.set_new_habit_next_label(label.into());
    }

    fn cycle_habit_next(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let state = ui.global::<AppState>();
        {
            let mut internal = self.state.borrow_mut();
            let count = internal.form_next_candidates.len() + 1;
            internal.form_next_index = (internal.form_next_index + 1) % count;
        }
        self.update_next_habit_label(&state);
    }

    pub(super) fn edit_habit(&self, id: &str) {
        let Some(ui) = self.ui() else {
            return;
        };
        let habit_id: HabitId = match parse_id(id, "habit") {
            Ok(value) => value,
            Err(message) => {
                fail(&ui, message);
                return;
            }
        };
        let habit = match self.services.habits.get_habit(habit_id) {
            Ok(habit) => habit,
            Err(error) => {
                fail(&ui, error.user_message());
                return;
            }
        };
        let (schedule_index, number, days) = match &habit.schedule {
            HabitSchedule::Daily => (0, String::new(), [false; 7]),
            HabitSchedule::Weekdays { days } => (
                1,
                String::new(),
                [
                    days.contains(&DayOfWeek::Monday),
                    days.contains(&DayOfWeek::Tuesday),
                    days.contains(&DayOfWeek::Wednesday),
                    days.contains(&DayOfWeek::Thursday),
                    days.contains(&DayOfWeek::Friday),
                    days.contains(&DayOfWeek::Saturday),
                    days.contains(&DayOfWeek::Sunday),
                ],
            ),
            HabitSchedule::TimesPerWeek { times } => (2, times.to_string(), [false; 7]),
            HabitSchedule::EveryNDays { interval, .. } => (3, interval.to_string(), [false; 7]),
            HabitSchedule::MonthDays { .. } => {
                let days = match &habit.schedule {
                    HabitSchedule::MonthDays { days } => days
                        .iter()
                        .map(u8::to_string)
                        .collect::<Vec<_>>()
                        .join(", "),
                    _ => String::new(),
                };
                (4, days, [false; 7])
            }
            HabitSchedule::TimesPerMonth { times } => (5, times.to_string(), [false; 7]),
            HabitSchedule::NthWeekdayOfMonth { ordinal, weekday } => {
                (6, format!("{ordinal},{}", weekday.index()), [false; 7])
            }
        };
        self.state.borrow_mut().habit_form_editing = Some(habit_id);
        let state = ui.global::<AppState>();
        state.set_show_habit_form(true);
        state.set_habit_form_editing(true);
        state.set_habit_form_title(crate::i18n::tr("Изменить привычку").into());
        state.set_habit_form_submit(crate::i18n::tr("Сохранить").into());
        state.set_new_habit_name(habit.name.to_string().into());
        state.set_new_habit_target(format::number_ru(habit.target.value()).into());
        state.set_new_habit_unit(habit.unit.clone().into());
        state.set_new_habit_category(habit.category.clone().into());
        state.set_new_habit_description(habit.description.clone().into());
        state.set_new_habit_reminder(
            habit
                .reminder
                .map_or_else(String::new, |time| time.format("%H:%M").to_string())
                .into(),
        );
        state.set_new_habit_pause(
            habit
                .paused_until
                .map_or_else(String::new, |date| date.to_string())
                .into(),
        );
        state.set_new_habit_goal(
            habit
                .goal_total
                .map_or_else(String::new, format::number_ru)
                .into(),
        );
        state.set_new_habit_challenge(
            habit
                .challenge_days
                .map_or_else(String::new, |days| days.to_string())
                .into(),
        );
        state.set_new_habit_color(i32::try_from(palette_index(&habit.color)).unwrap_or(0));
        state.set_new_habit_icon(i32::try_from(habit.icon.min(20)).unwrap_or(0));
        state.set_new_habit_kind(tracking_kind(habit.target.value(), &habit.unit));
        state.set_new_habit_schedule(schedule_index);
        state.set_new_habit_number(number.into());
        state.set_new_habit_min(
            habit
                .min_amount
                .map_or_else(String::new, format::number_ru)
                .into(),
        );
        state.set_new_habit_stretch(
            habit
                .stretch_amount
                .map_or_else(String::new, format::number_ru)
                .into(),
        );
        state.set_new_habit_goal_deadline(
            habit
                .goal_deadline
                .map_or_else(String::new, |date| date.to_string())
                .into(),
        );
        state.set_new_habit_subtasks(
            habit
                .subtasks
                .iter()
                .map(HabitSubtask::summary)
                .collect::<Vec<_>>()
                .join("; ")
                .into(),
        );
        set_weekday_target_fields(&state, &habit.weekday_targets);
        state.set_new_habit_routine(routine_index(&habit.routine));
        state.set_new_habit_negative(habit.negative);
        state
            .set_new_habit_at_most(habit.direction == habits_domain::habit::HabitDirection::AtMost);
        state.set_new_day_0(days[0]);
        state.set_new_day_1(days[1]);
        state.set_new_day_2(days[2]);
        state.set_new_day_3(days[3]);
        state.set_new_day_4(days[4]);
        state.set_new_day_5(days[5]);
        state.set_new_day_6(days[6]);
        state.set_confirm_delete_habit("".into());
        state.set_habit_draft_restored(false);
        self.populate_next_habit(&state, habit.next_habit_id);
        let _ = self.update_form_preview(&state);
    }

    fn toggle_new_day(&self, index: i32) {
        let Some(ui) = self.ui() else {
            return;
        };
        let state = ui.global::<AppState>();
        match index {
            0 => state.set_new_day_0(!state.get_new_day_0()),
            1 => state.set_new_day_1(!state.get_new_day_1()),
            2 => state.set_new_day_2(!state.get_new_day_2()),
            3 => state.set_new_day_3(!state.get_new_day_3()),
            4 => state.set_new_day_4(!state.get_new_day_4()),
            5 => state.set_new_day_5(!state.get_new_day_5()),
            6 => state.set_new_day_6(!state.get_new_day_6()),
            _ => {}
        }
        let _ = self.update_form_preview(&state);
    }

    fn select_habit_routine(&self, index: i32) {
        if let Some(ui) = self.ui() {
            ui.global::<AppState>()
                .set_new_habit_routine(index.clamp(0, 3));
        }
    }

    fn toggle_habit_at_most(&self) {
        if let Some(ui) = self.ui() {
            let state = ui.global::<AppState>();
            state.set_new_habit_at_most(!state.get_new_habit_at_most());
        }
    }

    fn toggle_habit_negative(&self) {
        if let Some(ui) = self.ui() {
            let state = ui.global::<AppState>();
            let next = !state.get_new_habit_negative();
            state.set_new_habit_negative(next);
            if next {
                state.set_new_habit_target("1".into());
                state.set_new_habit_unit(crate::i18n::tr("день").into());
            }
            let _ = self.update_form_preview(&state);
        }
    }

    fn preview_habit_schedule(&self) {
        if let Some(ui) = self.ui() {
            let state = ui.global::<AppState>();
            let _ = self.update_form_preview(&state);
        }
    }

    /// Updates the schedule preview line under the schedule picker.
    fn update_form_preview(&self, state: &AppState) -> Result<(), String> {
        let today = self.today();
        let schedule = form_schedule_from_state(state, today)?;
        state.set_new_habit_preview(schedule_preview(&schedule, today).into());
        Ok(())
    }

    /// Clears the habits search and category filter so a freshly added habit
    /// is visible in the list right away.
    fn show_all_habits(&self, state: &AppState) {
        {
            let mut internal = self.state.borrow_mut();
            internal.habit_search.clear();
            ALL_CATEGORIES.clone_into(&mut internal.habit_category_filter);
        }
        state.set_habits_search("".into());
    }

    /// Creates a plain daily habit straight from the quick-add field: one
    /// name, the next palette colour, a sensible default target. Everything
    /// else can be refined later in the habit editor.
    fn quick_add_habit(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let state = ui.global::<AppState>();
        let name = format::collapse_whitespace(state.get_habit_draft_name().as_str());
        if name.is_empty() {
            fail(&ui, crate::i18n::tr("Введите название привычки"));
            return;
        }
        if name.chars().count() > HABIT_NAME_MAX_CHARS {
            fail(
                &ui,
                crate::i18n::tr("Название слишком длинное (до 120 символов)"),
            );
            return;
        }
        if self.active_habit_names().contains(&name.to_lowercase()) {
            fail(&ui, crate::i18n::tr("Такая привычка уже есть в списке"));
            return;
        }
        // Spread the six palette accents across the list instead of making
        // every quick-added habit ultramarine.
        let active_count = self
            .services
            .habits
            .list_habits(false)
            .map_or(0, |list| list.len());
        let color = HABIT_PALETTE[active_count % HABIT_PALETTE.len()].to_owned();
        let command = NewHabit {
            name,
            schedule: HabitSchedule::Daily,
            target: 1.0,
            description: String::new(),
            category: String::new(),
            unit: crate::i18n::tr("раз"),
            color,
            icon: 0,
            reminder: None,
            paused_until: None,
            goal_total: None,
            challenge_days: None,
            min_amount: None,
            stretch_amount: None,
            goal_deadline: None,
            negative: false,
            routine: String::new(),
            subtasks: Vec::new(),
            weekday_targets: BTreeMap::new(),
            next_habit_id: None,
            start_date: None,
            end_date: None,
            direction: habits_domain::habit::HabitDirection::AtLeast,
            motivation: String::new(),
            cue: String::new(),
            if_then: String::new(),
            reminders: Vec::new(),
        };
        match self.services.habits.create_habit(command) {
            Ok(_) => {
                state.set_habit_draft_name("".into());
                self.show_all_habits(&state);
                self.refresh_habits();
                toast(&ui, crate::i18n::tr("Привычка добавлена"), false);
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    /// Live edit hook of the quick-add field. Soft keyboards commit Enter
    /// during word composition as a "\n" text commit; the field keeps the
    /// input multi-line-capable so that commit arrives as a line break here
    /// instead of being silently replaced with a trailing space. A line break
    /// therefore means "the user pressed Enter": clean the name and add it.
    fn quick_add_name_edited(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let raw = ui.global::<AppState>().get_habit_draft_name();
        if !format::has_line_break(raw.as_str()) {
            return;
        }
        let cleaned = format::collapse_whitespace(raw.as_str());
        ui.global::<AppState>().set_habit_draft_name(cleaned.into());
        self.quick_add_habit();
    }

    /// One tap on a suggested chip: creates the template habit immediately.
    fn quick_add_suggested(&self, index: i32) {
        let Some(ui) = self.ui() else {
            return;
        };
        let Ok(index) = usize::try_from(index) else {
            return;
        };
        let Some(starter) = self
            .starter_habits()
            .into_iter()
            .find(|starter| starter.index == index)
        else {
            // Already in the list (or an unknown template id).
            toast(
                &ui,
                crate::i18n::tr("Такая привычка уже есть в списке"),
                false,
            );
            return;
        };
        let command = Self::template_command(&starter.template, &starter.text);
        match self.services.habits.create_habit(command) {
            Ok(_) => {
                self.show_all_habits(&ui.global::<AppState>());
                self.refresh_habits();
                toast(&ui, crate::i18n::tr("Привычка добавлена"), false);
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn set_habit_color(&self, index: i32) {
        if let Some(ui) = self.ui() {
            ui.global::<AppState>()
                .set_new_habit_color(index.clamp(0, 5));
        }
    }

    fn set_habit_icon(&self, index: i32) {
        if let Some(ui) = self.ui() {
            ui.global::<AppState>()
                .set_new_habit_icon(index.clamp(0, 20));
        }
    }

    /// Tracking type preset: 0 = simple tick, 1 = quantity, 2 = duration in
    /// minutes. It sets sensible target/unit defaults; both stay editable.
    fn set_habit_tracking_kind(&self, kind: i32) {
        let Some(ui) = self.ui() else {
            return;
        };
        let state = ui.global::<AppState>();
        let target = state.get_new_habit_target().trim().to_string();
        let unit = state.get_new_habit_unit().trim().to_string();
        match kind {
            0 => {
                state.set_new_habit_kind(0);
                state.set_new_habit_target("1".into());
                state.set_new_habit_unit("раз".into());
            }
            2 => {
                state.set_new_habit_kind(2);
                if target.is_empty() || target == "1" {
                    state.set_new_habit_target("30".into());
                }
                if unit.is_empty() || unit == "раз" || unit == "шт" {
                    state.set_new_habit_unit("мин".into());
                }
            }
            _ => {
                state.set_new_habit_kind(1);
                if target == "1" {
                    state.set_new_habit_target("8".into());
                }
                if unit.is_empty() || unit == "раз" {
                    state.set_new_habit_unit("шт".into());
                }
            }
        }
    }

    /// Live habit filter. The query is stored at once; the list is rebuilt once
    /// the typing pauses for [`SEARCH_DEBOUNCE_MS`], so keystrokes never wait
    /// for the database and the field keeps its caret while results refresh.
    fn run_habit_search(self: &Rc<Self>) {
        let Some(ui) = self.ui() else {
            return;
        };
        let query = ui.global::<AppState>().get_habits_search().to_string();
        let generation = {
            let mut state = self.state.borrow_mut();
            state.habit_search = query;
            state.habits_search_generation = state.habits_search_generation.wrapping_add(1);
            state.habits_search_generation
        };
        let weak = Rc::downgrade(self);
        slint::Timer::single_shot(Duration::from_millis(SEARCH_DEBOUNCE_MS), move || {
            if let Some(this) = weak.upgrade()
                && this.state.borrow().habits_search_generation == generation
            {
                this.refresh_habits();
            }
        });
    }

    fn filter_habit_category(&self, label: &str) {
        label.clone_into(&mut self.state.borrow_mut().habit_category_filter);
        self.refresh_habits();
    }

    fn save_habit(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let state = ui.global::<AppState>();
        let name = state.get_new_habit_name().to_string();
        let unit = state.get_new_habit_unit().to_string();
        let target_text = state.get_new_habit_target().trim().replace(',', ".");
        let Ok(target) = target_text.parse::<f64>() else {
            fail(&ui, "Цель должна быть числом");
            return;
        };
        let negative = state.get_new_habit_negative();

        let reminder_text = state.get_new_habit_reminder().trim().to_string();
        let reminder = if reminder_text.is_empty() {
            None
        } else if let Ok(time) = NaiveTime::parse_from_str(&reminder_text, "%H:%M") {
            Some(time)
        } else {
            fail(&ui, "Напоминание должно быть в формате ЧЧ:ММ");
            return;
        };

        let schedule = match form_schedule_from_state(&state, self.today()) {
            Ok(value) => value,
            Err(message) => {
                fail(&ui, message);
                return;
            }
        };

        let pause_text = state.get_new_habit_pause().trim().to_string();
        let paused_until = if pause_text.is_empty() {
            None
        } else if let Ok(date) = parse_date(&pause_text) {
            Some(date)
        } else {
            fail(&ui, "Пауза должна быть датой в формате ГГГГ-ММ-ДД");
            return;
        };
        let goal_text = state.get_new_habit_goal().trim().replace(',', ".");
        let goal_total = if goal_text.is_empty() {
            None
        } else {
            match goal_text.parse::<f64>() {
                Ok(value) if value.is_finite() && value > 0.0 => Some(value),
                _ => {
                    fail(&ui, "Цель всего должна быть положительным числом");
                    return;
                }
            }
        };
        let deadline_text = state.get_new_habit_goal_deadline().trim().to_string();
        let goal_deadline = if deadline_text.is_empty() {
            None
        } else if let Ok(date) = parse_date(&deadline_text) {
            Some(date)
        } else {
            fail(&ui, "Дедлайн цели должен быть датой в формате ГГГГ-ММ-ДД");
            return;
        };
        let challenge_text = state.get_new_habit_challenge().trim().to_string();
        let challenge_days = if challenge_text.is_empty() {
            None
        } else {
            match challenge_text.parse::<u16>() {
                Ok(days) if (1..=3650).contains(&days) => Some(days),
                _ => {
                    fail(&ui, "Испытание должно быть числом дней от 1 до 3650");
                    return;
                }
            }
        };

        let optional_amount =
            |raw: slint::SharedString, label: &str| -> Result<Option<f64>, String> {
                let text = raw.trim().replace(',', ".");
                if text.is_empty() {
                    return Ok(None);
                }
                match text.parse::<f64>() {
                    Ok(value) if value.is_finite() && value > 0.0 => Ok(Some(value)),
                    _ => Err(format!("{label} должна быть положительным числом")),
                }
            };
        let min_amount = match optional_amount(state.get_new_habit_min(), "Минимальная версия")
        {
            Ok(value) => value,
            Err(message) => {
                fail(&ui, message);
                return;
            }
        };
        let stretch_amount = match optional_amount(state.get_new_habit_stretch(), "Цель «сверх»")
        {
            Ok(value) => value,
            Err(message) => {
                fail(&ui, message);
                return;
            }
        };
        let weekday_targets = match weekday_targets_from_state(&state, target) {
            Ok(value) => value,
            Err(message) => {
                fail(&ui, message);
                return;
            }
        };
        let subtasks = match parse_subtasks(&state.get_new_habit_subtasks()) {
            Ok(value) => value,
            Err(message) => {
                fail(&ui, message);
                return;
            }
        };
        let routine = match state.get_new_habit_routine() {
            1 => "morning",
            2 => "day",
            3 => "evening",
            _ => "",
        }
        .to_owned();

        let color_index = usize::try_from(state.get_new_habit_color()).unwrap_or(0);
        let color = HABIT_PALETTE
            .get(color_index)
            .copied()
            .unwrap_or(HABIT_PALETTE[0])
            .to_owned();
        let next_habit_id = {
            let internal = self.state.borrow();
            if internal.form_next_index == 0 {
                None
            } else {
                internal
                    .form_next_candidates
                    .get(internal.form_next_index - 1)
                    .map(|(id, _)| *id)
            }
        };
        let existing = self
            .state
            .borrow()
            .habit_form_editing
            .and_then(|id| self.services.habits.get_habit(id).ok());
        let command = NewHabit {
            name,
            schedule,
            target: if negative { 1.0 } else { target },
            description: state.get_new_habit_description().to_string(),
            category: state.get_new_habit_category().to_string(),
            unit,
            color,
            icon: u32::try_from(state.get_new_habit_icon().clamp(0, 20)).unwrap_or(0),
            reminder,
            paused_until,
            goal_total,
            challenge_days,
            min_amount: if negative { None } else { min_amount },
            stretch_amount: if negative { None } else { stretch_amount },
            goal_deadline,
            negative,
            routine,
            subtasks,
            weekday_targets: if negative {
                BTreeMap::new()
            } else {
                weekday_targets
            },
            next_habit_id,
            start_date: existing.as_ref().and_then(|habit| habit.start_date),
            end_date: existing.as_ref().and_then(|habit| habit.end_date),
            direction: if state.get_new_habit_at_most() {
                habits_domain::habit::HabitDirection::AtMost
            } else {
                habits_domain::habit::HabitDirection::AtLeast
            },
            motivation: existing
                .as_ref()
                .map_or_else(String::new, |habit| habit.motivation.clone()),
            cue: existing
                .as_ref()
                .map_or_else(String::new, |habit| habit.cue.clone()),
            if_then: existing
                .as_ref()
                .map_or_else(String::new, |habit| habit.if_then.clone()),
            reminders: existing
                .as_ref()
                .map_or_else(Vec::new, |habit| habit.reminders.clone()),
        };

        let editing = self.state.borrow().habit_form_editing;
        let result = match editing {
            Some(id) => self
                .services
                .habits
                .update_habit(id, command)
                .map(|_| crate::i18n::tr("Привычка сохранена")),
            None => self
                .services
                .habits
                .create_habit(command)
                .map(|_| crate::i18n::tr("Привычка создана")),
        };
        match result {
            Ok(message) => {
                if editing.is_none() {
                    // The habit is stored: the draft is no longer needed.
                    HabitDraft::clear(&HabitDraft::path_in(&self.services.data_dir));
                    self.state.borrow_mut().habit_draft_snapshot = None;
                    state.set_habit_draft_restored(false);
                    self.show_all_habits(&state);
                }
                self.state.borrow_mut().habit_form_editing = None;
                state.set_show_habit_form(false);
                state.set_habit_form_editing(false);
                toast(&ui, message, false);
                self.refresh_habits();
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    // ---- habit sets, reordering, categories, bulk editing ---------------

    /// Adds every missing habit of a starter set in one tap.
    fn quick_add_set(&self, index: i32) {
        let Some(ui) = self.ui() else {
            return;
        };
        let Ok(index) = usize::try_from(index) else {
            return;
        };
        let Some(set) = habit_sets().get(index).cloned() else {
            return;
        };
        let existing = self.active_habit_names();
        let mut added = 0_u32;
        for template_index in set.habit_indices {
            let Some(template) = templates().get(*template_index).cloned() else {
                continue;
            };
            let text = format::template_text(*template_index);
            if existing.contains(&template.name.trim().to_lowercase())
                || existing.contains(&text.name.trim().to_lowercase())
            {
                continue;
            }
            let command = Self::template_command(&template, &text);
            if self.services.habits.create_habit(command).is_ok() {
                added += 1;
            }
        }
        if added == 0 {
            toast(&ui, crate::i18n::tr("Все привычки набора уже есть"), false);
            return;
        }
        self.show_all_habits(&ui.global::<AppState>());
        self.refresh_habits();
        toast(
            &ui,
            format!(
                "{} {} · {}",
                crate::i18n::tr("Набор добавлен:"),
                crate::i18n::tr(set.title),
                added
            ),
            false,
        );
    }

    fn move_habit(&self, id: &str, delta: i32) {
        let Some(ui) = self.ui() else {
            return;
        };
        let habit_id: HabitId = match parse_id(id, "habit") {
            Ok(value) => value,
            Err(message) => {
                fail(&ui, message);
                return;
            }
        };
        let delta = i8::try_from(delta.signum()).unwrap_or(0);
        if delta == 0 {
            return;
        }
        match self.services.habits.reorder_habit(habit_id, delta) {
            Ok(_) => self.refresh_habits(),
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn toggle_habit_category(&self, category: &str) {
        let category = category.to_owned();
        let already = self
            .state
            .borrow()
            .settings
            .collapsed_categories
            .contains(&category);
        let result = self.update_settings(|settings| {
            if let Some(position) = settings
                .collapsed_categories
                .iter()
                .position(|item| *item == category)
            {
                settings.collapsed_categories.remove(position);
            } else if already {
                // already contains, handled above
            } else {
                settings.collapsed_categories.push(category);
            }
        });
        match result {
            Ok(_) => self.refresh_habits(),
            Err(error) => {
                if let Some(ui) = self.ui() {
                    fail(&ui, error.user_message());
                }
            }
        }
    }

    fn toggle_habit_selection_mode(&self) {
        {
            let mut state = self.state.borrow_mut();
            state.habit_selection_mode = !state.habit_selection_mode;
            if !state.habit_selection_mode {
                state.habit_selection.clear();
            }
        }
        self.refresh_habits();
    }

    fn toggle_habit_selected(&self, id: &str) {
        let Ok(habit_id) = parse_id::<HabitId>(id, "habit") else {
            return;
        };
        {
            let mut state = self.state.borrow_mut();
            if !state.habit_selection.remove(&habit_id) {
                state.habit_selection.insert(habit_id);
            }
        }
        self.refresh_habits();
    }

    fn select_all_habits(&self) {
        let active: Vec<HabitId> = self
            .services
            .habits
            .list_habits(false)
            .unwrap_or_default()
            .into_iter()
            .map(|habit| habit.id)
            .collect();
        {
            let mut state = self.state.borrow_mut();
            let all_selected =
                !active.is_empty() && active.iter().all(|id| state.habit_selection.contains(id));
            if all_selected {
                state.habit_selection.clear();
            } else {
                state.habit_selection = active.into_iter().collect();
            }
        }
        self.refresh_habits();
    }

    fn bulk_archive_habits(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let selected: Vec<HabitId> = self
            .state
            .borrow()
            .habit_selection
            .iter()
            .copied()
            .collect();
        if selected.is_empty() {
            fail(&ui, "Отметьте хотя бы одну привычку");
            return;
        }
        let mut archived = 0_u32;
        for id in selected {
            if self.services.habits.archive_habit(id).is_ok() {
                archived += 1;
            }
        }
        {
            let mut state = self.state.borrow_mut();
            state.habit_selection.clear();
            state.habit_selection_mode = false;
        }
        self.refresh_habits();
        if ui.global::<AppState>().get_page() == 0 {
            self.refresh_today();
        }
        toast(&ui, format!("В архив отправлено: {archived}"), false);
    }

    fn bulk_pin_habits(&self, pinned: bool) {
        let selected: Vec<HabitId> = self
            .state
            .borrow()
            .habit_selection
            .iter()
            .copied()
            .collect();
        if selected.is_empty() {
            if let Some(ui) = self.ui() {
                fail(&ui, "Отметьте хотя бы одну привычку");
            }
            return;
        }
        for id in &selected {
            if let Err(error) = self.services.habits.set_pinned(*id, pinned) {
                if let Some(ui) = self.ui() {
                    fail(&ui, error.user_message());
                }
                return;
            }
        }
        self.refresh_habits();
        if let Some(ui) = self.ui() {
            toast(
                &ui,
                format!(
                    "{}: {}",
                    if pinned {
                        "Закреплено"
                    } else {
                        "Откреплено"
                    },
                    selected.len()
                ),
                false,
            );
        }
    }

    fn bulk_set_category(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let category = ui.global::<AppState>().get_bulk_category().to_string();
        let selected: Vec<HabitId> = self
            .state
            .borrow()
            .habit_selection
            .iter()
            .copied()
            .collect();
        if selected.is_empty() {
            fail(&ui, "Отметьте хотя бы одну привычку");
            return;
        }
        let mut updated = 0_u32;
        for id in selected {
            match self.services.habits.set_category(id, category.trim()) {
                Ok(_) => updated += 1,
                Err(error) => {
                    fail(&ui, error.user_message());
                    return;
                }
            }
        }
        ui.global::<AppState>().set_bulk_category("".into());
        self.refresh_habits();
        toast(&ui, format!("Категория обновлена: {updated}"), false);
    }

    fn archive_habit(&self, id: &str) {
        let Some(ui) = self.ui() else {
            return;
        };
        let habit_id: HabitId = match parse_id(id, "habit") {
            Ok(value) => value,
            Err(message) => {
                fail(&ui, message);
                return;
            }
        };
        let habit = match self.services.habits.get_habit(habit_id) {
            Ok(habit) => habit,
            Err(error) => {
                fail(&ui, error.user_message());
                return;
            }
        };
        match self.services.habits.archive_habit(habit_id) {
            Ok(()) => {
                self.state.borrow_mut().undo = Some(UndoAction::HabitArchived(Box::new(habit)));
                self.refresh_habits();
                toast_undo(&ui, "Привычка в архиве. История сохранена.");
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn unarchive_habit(&self, id: &str) {
        let Some(ui) = self.ui() else {
            return;
        };
        let habit_id: HabitId = match parse_id(id, "habit") {
            Ok(value) => value,
            Err(message) => {
                fail(&ui, message);
                return;
            }
        };
        match self.services.habits.unarchive_habit(habit_id) {
            Ok(()) => {
                self.refresh_habits();
                toast(&ui, "Привычка возвращена", false);
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn toggle_habit_pin(&self, id: &str) {
        let Some(ui) = self.ui() else {
            return;
        };
        let habit_id: HabitId = match parse_id(id, "habit") {
            Ok(value) => value,
            Err(message) => {
                fail(&ui, message);
                return;
            }
        };
        let habit = match self.services.habits.get_habit(habit_id) {
            Ok(habit) => habit,
            Err(error) => {
                fail(&ui, error.user_message());
                return;
            }
        };
        match self.services.habits.set_pinned(habit_id, !habit.pinned) {
            Ok(()) => self.refresh_habits(),
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn request_delete_habit(&self, id: &str) {
        if let Some(ui) = self.ui() {
            ui.global::<AppState>().set_confirm_delete_habit(id.into());
        }
    }

    fn cancel_delete_habit(&self) {
        if let Some(ui) = self.ui() {
            ui.global::<AppState>().set_confirm_delete_habit("".into());
        }
    }

    fn delete_habit(&self, id: &str) {
        let Some(ui) = self.ui() else {
            return;
        };
        ui.global::<AppState>().set_confirm_delete_habit("".into());
        let habit_id: HabitId = match parse_id(id, "habit") {
            Ok(value) => value,
            Err(message) => {
                fail(&ui, message);
                return;
            }
        };
        match self.services.habits.delete_habit(habit_id) {
            Ok(()) => {
                self.refresh_habits();
                toast(&ui, "Привычка удалена", false);
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    // ---- habit detail overlay ---------------------------------------------

    fn open_habit_detail(&self, id: &str) {
        let Some(ui) = self.ui() else {
            return;
        };
        let habit_id: HabitId = match parse_id(id, "habit") {
            Ok(value) => value,
            Err(message) => {
                fail(&ui, message);
                return;
            }
        };
        self.state.borrow_mut().detail_habit = Some(habit_id);
        ui.global::<AppState>().set_show_habit_detail(true);
        self.refresh_habit_detail();
    }

    fn close_habit_detail(&self) {
        self.state.borrow_mut().detail_habit = None;
        if let Some(ui) = self.ui() {
            let state = ui.global::<AppState>();
            if state.get_show_habit_detail() {
                state.set_show_habit_detail(false);
                super::request_refocus(&ui);
            }
        }
    }

    pub(super) fn refresh_habit_detail(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let Some(habit_id) = self.state.borrow().detail_habit else {
            return;
        };
        let today = self.today();
        let week_start = self.week_start();
        let habit = match self.services.habits.get_habit(habit_id) {
            Ok(habit) => habit,
            Err(error) => {
                fail(&ui, error.user_message());
                return;
            }
        };
        let overview = self
            .services
            .habits
            .overview(true, today, week_start)
            .ok()
            .and_then(|list| list.into_iter().find(|item| item.habit.id == habit_id));
        let entries = self
            .services
            .habits
            .entries_for_habit(habit_id)
            .unwrap_or_default();
        let versions = self
            .services
            .habits
            .schedule_history(habit_id)
            .unwrap_or_default();
        let settings = self.state.borrow().settings.clone();
        let global_pause = settings
            .global_pause_from
            .zip(settings.global_pause_until)
            .filter(|(from, until)| from <= until);
        let today_entry = entries.iter().find(|entry| entry.date == today);
        let skipped_count = entries.iter().filter(|entry| entry.skipped).count();
        let (current, longest, unit) = overview
            .as_ref()
            .map_or((0, 0, habits_domain::streak::StreakUnit::Days), |item| {
                (item.current_streak, item.longest_streak, item.streak_unit)
            });
        let total_completed = overview.as_ref().map_or(0, |item| item.total_completed);
        let goal_amount = overview.as_ref().map_or(0.0, |item| item.goal_amount);

        let mut goal_parts = Vec::new();
        if let Some(goal) = habit.goal_total {
            goal_parts.push(format!(
                "Цель всего: {} из {} {}",
                format::number_ru(goal_amount.min(goal)),
                format::number_ru(goal),
                habit.unit
            ));
            if let Some(deadline) = habit.goal_deadline {
                if goal_amount < goal && deadline < today {
                    goal_parts.push(format!(
                        "срок {} уже прошёл",
                        format::long_date_ru(deadline)
                    ));
                } else {
                    goal_parts.push(format!("срок: {}", format::long_date_ru(deadline)));
                }
            }
            if goal_amount >= goal {
                goal_parts.push("цель достигнута".to_owned());
            } else if let Some(forecast) =
                overview.as_ref().and_then(|item| item.goal_forecast_date)
            {
                goal_parts.push(format!(
                    "прогноз достижения: {}",
                    format::long_date_ru(forecast)
                ));
            } else {
                goal_parts.push("прогноз появится после первых отметок".to_owned());
            }
        }
        if let Some(days) = habit.challenge_days {
            goal_parts.push(format!(
                "Испытание: {} из {} дн.",
                total_completed.min(u32::from(days)),
                days
            ));
        }
        if let Some(min) = habit.min_amount {
            goal_parts.push(format!(
                "Минимум на сложный день: {} {}",
                format::number_ru(min),
                habit.unit
            ));
        }
        if let Some(stretch) = habit.stretch_amount {
            goal_parts.push(format!(
                "Сверх цели: {} {}",
                format::number_ru(stretch),
                habit.unit
            ));
        }
        if let Some(weekend) = habit.weekday_targets.get(&DayOfWeek::Saturday) {
            goal_parts.push(format!(
                "Выходные: {} {}",
                format::number_ru(*weekend),
                habit.unit
            ));
        }
        let paused = habit.is_paused_on(today)
            || global_pause.is_some_and(|(from, until)| from <= today && today <= until);
        let pause_text = if paused {
            habit.paused_until.map_or_else(String::new, |until| {
                format!("На паузе до {}", format::long_date_ru(until))
            })
        } else {
            String::new()
        };
        let today_status = if habit.negative {
            match today_entry {
                Some(entry) if entry.completed => "Сегодня: чистый день".to_owned(),
                Some(entry) if entry.skipped => "Сегодня: пропуск".to_owned(),
                Some(_) => "Сегодня: зафиксирован срыв".to_owned(),
                None => "Сегодня: ещё не отмечено".to_owned(),
            }
        } else {
            match today_entry {
                Some(entry) if entry.completed => "Сегодня: выполнено".to_owned(),
                Some(entry) if entry.skipped => {
                    "Сегодня: пропуск по уважительной причине".to_owned()
                }
                Some(entry) => match habit.level_for(today, entry.amount) {
                    habits_domain::habit::HabitLevel::Minimum => {
                        "Сегодня: выполнено по минимуму".to_owned()
                    }
                    _ => "Сегодня: отмечено частично".to_owned(),
                },
                None if habit.is_due_on_with(today, &versions, global_pause) => {
                    "Сегодня: ещё не отмечено".to_owned()
                }
                None => "Сегодня: по графику не требуется".to_owned(),
            }
        };
        let suggestion = self
            .services
            .habits
            .difficulty_suggestion(habit_id, today)
            .ok()
            .flatten();
        let (suggestion_text, suggestion_kind) = match &suggestion {
            Some(item) if item.is_raise() => (
                format!(
                    "Вы справляетесь с запасом ({} из {} дн. за 2 недели). Повысить цель с {} до {} {}?",
                    (item.completion_rate * f64::from(item.due_days)).round(),
                    item.due_days,
                    format::number_ru(item.current_target),
                    format::number_ru(item.suggested_target),
                    habit.unit
                ),
                1,
            ),
            Some(item) => (
                format!(
                    "Цель выполняется редко ({} из {} дн. за 2 недели). Снизить её с {} до {} {}?",
                    (item.completion_rate * f64::from(item.due_days)).round(),
                    item.due_days,
                    format::number_ru(item.current_target),
                    format::number_ru(item.suggested_target),
                    habit.unit
                ),
                2,
            ),
            None => (String::new(), 0),
        };
        let subtasks_text = habit
            .subtasks
            .iter()
            .map(HabitSubtask::summary)
            .collect::<Vec<_>>()
            .join(" · ");
        let changes = self
            .services
            .habits
            .history_for_habit(habit_id, 8)
            .unwrap_or_default();
        let history_text = changes
            .iter()
            .map(|change| {
                change_line_ru(
                    change,
                    &format::short_date_ru(change.changed_at.with_timezone(&Local).date_naive()),
                )
            })
            .collect::<Vec<_>>()
            .join("\n");

        // 12 weeks (84 days) ending today, column-major: col * 7 + row.
        let start = today - Days::new(83);
        let created = habit.created_at.date_naive();
        let cells: Vec<HeatCell> = (0..84)
            .map(|offset| {
                let date = start + Days::new(offset);
                let due = date >= created && habit.is_due_on_with(date, &versions, global_pause);
                let level = if date > today {
                    0
                } else if let Some(entry) = entries.iter().find(|entry| entry.date == date) {
                    if entry.skipped {
                        4
                    } else if entry.completed {
                        3
                    } else if !due {
                        0
                    } else if entry.amount > 0.0 {
                        2
                    } else {
                        1
                    }
                } else if habit.negative && due && date < today {
                    3
                } else {
                    i32::from(due)
                };
                HeatCell { level }
            })
            .collect();

        let state = ui.global::<AppState>();
        state.set_detail_title(habit.name.to_string().into());
        let mut subtitle = format!(
            "{} · {}",
            format::schedule_ru(&habit.schedule),
            format::target_ru(habit.target.value(), &habit.unit)
        );
        if !habit.category.is_empty() {
            let _ = write!(subtitle, " · {}", habit.category);
        }
        state.set_detail_subtitle(subtitle.into());
        let mut summary = if habit.negative {
            format!(
                "Дней без срыва: {} · рекорд {} · срывов {}",
                total_completed,
                format::streak_ru(longest, unit),
                entries
                    .iter()
                    .filter(|entry| !entry.skipped && !entry.completed && entry.amount > 0.0)
                    .count()
            )
        } else {
            format!(
                "Серия {} · рекорд {} · выполнено {} · пропусков {}",
                format::streak_ru(current, unit),
                format::streak_ru(longest, unit),
                total_completed,
                skipped_count
            )
        };
        if let Some(item) = &overview {
            if item.minimum_days > 0 {
                let _ = write!(summary, " · по минимуму {}", item.minimum_days);
            }
            if item.stretch_days > 0 {
                let _ = write!(summary, " · сверх цели {}", item.stretch_days);
            }
            if item.partial_days > 0 {
                let _ = write!(summary, " · частично {}", item.partial_days);
            }
        }
        state.set_detail_stats(summary.into());
        state.set_detail_suggestion(suggestion_text.into());
        state.set_detail_suggestion_kind(suggestion_kind);
        state.set_detail_subtasks(subtasks_text.into());
        state.set_detail_history(history_text.into());
        self.state.borrow_mut().detail_suggestion = suggestion;
        state.set_detail_goal(goal_parts.join(" · ").into());
        state.set_detail_pause(pause_text.into());
        state.set_detail_paused(paused);
        state.set_detail_today_status(today_status.into());
        state.set_detail_has_entry(today_entry.is_some());
        state.set_detail_done_today(today_entry.is_some_and(|entry| entry.completed));
        state.set_detail_skipped(today_entry.is_some_and(|entry| entry.skipped));
        state.set_detail_note(
            today_entry
                .map_or_else(String::new, |entry| entry.note.clone())
                .into(),
        );
        state.set_detail_heatmap(ModelRc::new(VecModel::from(cells)));
        // Quick-fill strip: the last seven days, oldest first.
        let mut quick_dates = Vec::with_capacity(7);
        let mut quick_labels = Vec::with_capacity(7);
        let mut quick_done = Vec::with_capacity(7);
        for offset in (0..7_u64).rev() {
            let date = today - Days::new(offset);
            let done = entries
                .iter()
                .any(|entry| entry.date == date && (entry.completed || entry.skipped));
            quick_dates.push(slint::SharedString::from(date.to_string()));
            quick_labels.push(slint::SharedString::from(format::weekday_short_date_ru(
                date,
            )));
            quick_done.push(done);
        }
        state.set_detail_quick_dates(ModelRc::new(VecModel::from(quick_dates)));
        state.set_detail_quick_labels(ModelRc::new(VecModel::from(quick_labels)));
        state.set_detail_quick_done(ModelRc::new(VecModel::from(quick_done)));
    }

    fn detail_habit_id(&self) -> Option<HabitId> {
        self.state.borrow().detail_habit
    }

    fn after_detail_change(&self) {
        self.refresh_habit_detail();
        if let Some(ui) = self.ui()
            && ui.global::<AppState>().get_page() == 1
        {
            self.refresh_habits();
        }
    }

    fn detail_mark_today(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let Some(habit_id) = self.detail_habit_id() else {
            return;
        };
        let today = self.today();
        let entry = self
            .services
            .habits
            .entry_for(habit_id, today)
            .ok()
            .flatten();
        let result = if entry.as_ref().is_some_and(|entry| entry.completed) {
            self.services
                .habits
                .unlog_habit(habit_id, today)
                .map(|_| ())
        } else {
            self.services
                .habits
                .log_habit_detailed(
                    habit_id,
                    today,
                    None,
                    "",
                    None,
                    Some(self.habit_offset_minutes()),
                )
                .map(|_| ())
        };
        match result {
            Ok(()) => self.after_detail_change(),
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn detail_mark_yesterday(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let Some(habit_id) = self.detail_habit_id() else {
            return;
        };
        let Some(yesterday) = self.today().pred_opt() else {
            return;
        };
        let entry = self
            .services
            .habits
            .entry_for(habit_id, yesterday)
            .ok()
            .flatten();
        let result = if entry.as_ref().is_some_and(|entry| entry.completed) {
            self.services
                .habits
                .unlog_habit(habit_id, yesterday)
                .map(|_| ())
        } else {
            self.services
                .habits
                .log_habit_detailed(
                    habit_id,
                    yesterday,
                    None,
                    "",
                    None,
                    Some(self.habit_offset_minutes()),
                )
                .map(|_| ())
        };
        match result {
            Ok(()) => {
                self.after_detail_change();
                toast(&ui, "Отметка за вчера обновлена", false);
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn detail_skip_today(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let Some(habit_id) = self.detail_habit_id() else {
            return;
        };
        let today = self.today();
        let entry = self
            .services
            .habits
            .entry_for(habit_id, today)
            .ok()
            .flatten();
        let was_skipped = entry.as_ref().is_some_and(|entry| entry.skipped);
        let result = if was_skipped {
            self.services
                .habits
                .unlog_habit(habit_id, today)
                .map(|_| ())
        } else {
            self.services
                .habits
                .skip_habit(habit_id, today, "")
                .map(|_| ())
        };
        match result {
            Ok(()) => {
                self.after_detail_change();
                toast(
                    &ui,
                    if was_skipped {
                        "Пропуск снят"
                    } else {
                        "Пропуск сохранён: серия не прервётся"
                    },
                    false,
                );
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn detail_pause_week(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let Some(habit_id) = self.detail_habit_id() else {
            return;
        };
        let until = self.today() + Days::new(6);
        match self.services.habits.set_paused_until(habit_id, Some(until)) {
            Ok(()) => {
                self.after_detail_change();
                toast(
                    &ui,
                    format!("Пауза до {}", format::long_date_ru(until)),
                    false,
                );
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn detail_unpause(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let Some(habit_id) = self.detail_habit_id() else {
            return;
        };
        match self.services.habits.set_paused_until(habit_id, None) {
            Ok(()) => {
                self.after_detail_change();
                toast(&ui, "Пауза снята", false);
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn detail_save_note(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let Some(habit_id) = self.detail_habit_id() else {
            return;
        };
        let note = ui.global::<AppState>().get_detail_note().to_string();
        match self
            .services
            .habits
            .set_entry_note(habit_id, self.today(), &note)
        {
            Ok(_) => {
                self.refresh_habit_detail();
                toast(&ui, "Заметка сохранена", false);
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn detail_edit(&self) {
        let Some(habit_id) = self.detail_habit_id() else {
            return;
        };
        let id = habit_id.to_string();
        self.close_habit_detail();
        self.edit_habit(&id);
    }

    /// Accepts the pending difficulty suggestion: changes the target and
    /// writes a "Цель" entry to the habit's change log.
    fn detail_accept_suggestion(&self) {
        let Some(ui) = self.ui() else {
            return;
        };
        let Some(habit_id) = self.detail_habit_id() else {
            return;
        };
        let Some(suggestion) = self.state.borrow_mut().detail_suggestion.take() else {
            return;
        };
        match self
            .services
            .habits
            .adjust_target(habit_id, suggestion.suggested_target)
        {
            Ok(habit) => {
                self.after_detail_change();
                self.refresh_habits_if_open();
                toast(
                    &ui,
                    format!(
                        "Новая цель: {} {}",
                        format::number_ru(habit.target.value()),
                        habit.unit
                    ),
                    false,
                );
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn detail_dismiss_suggestion(&self) {
        self.state.borrow_mut().detail_suggestion = None;
        if let Some(ui) = self.ui() {
            let state = ui.global::<AppState>();
            state.set_detail_suggestion("".into());
            state.set_detail_suggestion_kind(0);
        }
    }

    /// Marks or unmarks a concrete day from the quick-fill grid in the habit
    /// card (fast history correction).
    fn detail_toggle_day(&self, date_text: &str) {
        let Some(ui) = self.ui() else {
            return;
        };
        let Some(habit_id) = self.detail_habit_id() else {
            return;
        };
        let Ok(date) = parse_date(date_text) else {
            fail(&ui, "Некорректная дата");
            return;
        };
        let previous = self
            .services
            .habits
            .entry_for(habit_id, date)
            .ok()
            .flatten();
        let is_done = previous
            .as_ref()
            .is_some_and(|entry| entry.completed || entry.skipped);
        let result = if is_done {
            self.services.habits.unlog_habit(habit_id, date).map(|_| ())
        } else {
            self.services
                .habits
                .log_habit_detailed(
                    habit_id,
                    date,
                    None,
                    "",
                    None,
                    Some(self.habit_offset_minutes()),
                )
                .map(|_| ())
        };
        match result {
            Ok(()) => {
                self.state.borrow_mut().undo = Some(UndoAction::HabitEntry {
                    habit_id,
                    date,
                    previous: previous.map(Box::new),
                });
                self.after_detail_change();
                self.refresh_habits_if_open();
                toast_undo(
                    &ui,
                    format!("День {}: отметка изменена", format::short_date_ru(date)),
                );
            }
            Err(error) => fail(&ui, error.user_message()),
        }
    }

    fn refresh_habits_if_open(&self) {
        if let Some(ui) = self.ui()
            && ui.global::<AppState>().get_page() == 1
        {
            self.refresh_habits();
        }
        if let Some(ui) = self.ui()
            && ui.global::<AppState>().get_page() == 0
        {
            self.refresh_today();
        }
    }
}

fn routine_index(routine: &str) -> i32 {
    match routine {
        "morning" => 1,
        "day" => 2,
        "evening" => 3,
        _ => 0,
    }
}

/// Parses "1, 15, 31" / "1 15 31" into unique days of month (`1..=31`).
fn parse_month_days(raw: &str) -> Result<Vec<u8>, String> {
    let mut days = BTreeSet::new();
    for token in raw.split([',', ';', ' ', '\n', '\t']) {
        let token = token.trim();
        if token.is_empty() {
            continue;
        }
        let day: u8 = token
            .parse()
            .map_err(|_| "Числа месяца должны быть числами от 1 до 31".to_owned())?;
        if !(1..=31).contains(&day) {
            return Err("Числа месяца должны быть от 1 до 31".to_owned());
        }
        days.insert(day);
    }
    if days.is_empty() {
        return Err("Укажите хотя бы одно число месяца, например 1 и 15".to_owned());
    }
    Ok(days.into_iter().collect())
}

/// Parses subtasks separated by `;` or line breaks. Each item may end with
/// `3x12`, `3х12`, `3*12` (sets × reps) or a single number (reps).
fn parse_subtasks(raw: &str) -> Result<Vec<HabitSubtask>, String> {
    let mut result = Vec::new();
    for part in raw.split([';', '\n']) {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        if result.len() >= 20 {
            return Err("Не больше 20 подзадач".to_owned());
        }
        let words: Vec<&str> = part.split_whitespace().collect();
        let mut sets = 1_u16;
        let mut reps = 1_u16;
        let mut name_words = words.as_slice();
        if let Some(last) = words.last().copied() {
            if let Some((left, right)) = last.split_once(['x', 'х', 'X', 'Х', '*', '×']) {
                if left.is_empty() || right.is_empty() {
                    return Err(format!(
                        "Укажите подходы и повторения полностью, например «3x12», в «{part}»"
                    ));
                }
                let parsed_sets: u16 = left
                    .parse()
                    .map_err(|_| format!("Не удалось разобрать подходы в «{part}»"))?;
                let parsed_reps: u16 = right
                    .parse()
                    .map_err(|_| format!("Не удалось разобрать повторения в «{part}»"))?;
                sets = parsed_sets;
                reps = parsed_reps;
                name_words = &words[..words.len() - 1];
            } else if let Ok(parsed_reps) = last.parse::<u16>()
                && words.len() > 1
                && {
                    // Only treat the token as reps when a name precedes it.
                    let name_candidate = words[..words.len() - 1].join(" ");
                    !name_candidate.trim().is_empty()
                }
            {
                reps = parsed_reps;
                name_words = &words[..words.len() - 1];
            }
        }
        let name = name_words.join(" ").trim().to_owned();
        if name.is_empty() {
            return Err(format!("У подзадачи «{part}» нет названия"));
        }
        if sets == 0 || reps == 0 || sets > 10_000 || reps > 10_000 {
            return Err("Подходы и повторения должны быть от 1 до 10000".to_owned());
        }
        result.push(HabitSubtask { name, sets, reps });
    }
    Ok(result)
}

/// Builds the schedule currently described by the habit form. Returns a
/// user-facing error message explaining what is missing or invalid.
fn form_schedule_from_state(state: &AppState, today: NaiveDate) -> Result<HabitSchedule, String> {
    let number = state.get_new_habit_number().to_string();
    match state.get_new_habit_schedule() {
        1 => {
            let mut days = Vec::new();
            for (selected, day) in [
                (state.get_new_day_0(), DayOfWeek::Monday),
                (state.get_new_day_1(), DayOfWeek::Tuesday),
                (state.get_new_day_2(), DayOfWeek::Wednesday),
                (state.get_new_day_3(), DayOfWeek::Thursday),
                (state.get_new_day_4(), DayOfWeek::Friday),
                (state.get_new_day_5(), DayOfWeek::Saturday),
                (state.get_new_day_6(), DayOfWeek::Sunday),
            ] {
                if selected {
                    days.push(day);
                }
            }
            HabitSchedule::weekdays(days).map_err(|error| crate::i18n::tr(&error.to_string()))
        }
        2 => number
            .trim()
            .parse::<u8>()
            .map_err(|_| "Норма должна быть числом от 1 до 7".to_owned())
            .and_then(|times| {
                HabitSchedule::times_per_week(times)
                    .map_err(|error| crate::i18n::tr(&error.to_string()))
            }),
        3 => number
            .trim()
            .parse::<u16>()
            .map_err(|_| "Интервал должен быть числом от 1 до 365".to_owned())
            .and_then(|interval| {
                HabitSchedule::every_n_days(interval, today)
                    .map_err(|error| crate::i18n::tr(&error.to_string()))
            }),
        4 => parse_month_days(&state.get_new_habit_month_days()).and_then(|days| {
            HabitSchedule::month_days(days).map_err(|error| crate::i18n::tr(&error.to_string()))
        }),
        5 => number
            .trim()
            .parse::<u8>()
            .map_err(|_| "Норма должна быть числом от 1 до 31".to_owned())
            .and_then(|times| {
                HabitSchedule::times_per_month(times)
                    .map_err(|error| crate::i18n::tr(&error.to_string()))
            }),
        6 => {
            let mut parts = number.trim().split(',');
            let ordinal = parts
                .next()
                .and_then(|value| value.trim().parse::<i8>().ok())
                .ok_or_else(|| "Укажите порядок дня: 1–5 или -1".to_owned())?;
            let weekday = parts
                .next()
                .and_then(|value| value.trim().parse::<usize>().ok())
                .filter(|index| *index < 7)
                .map(DayOfWeek::from_index)
                .ok_or_else(|| "Укажите день недели 0–6".to_owned())?;
            HabitSchedule::nth_weekday_of_month(ordinal, weekday)
                .map_err(|error| crate::i18n::tr(&error.to_string()))
        }
        _ => Ok(HabitSchedule::Daily),
    }
}

/// Human preview of the next due dates for the schedule selected in the form.
fn schedule_preview(schedule: &HabitSchedule, today: NaiveDate) -> String {
    if let HabitSchedule::TimesPerWeek { times } = schedule {
        return format!("Гибкий график: {times} раз в неделю — отмечайте в любой день.");
    }
    if let HabitSchedule::TimesPerMonth { times } = schedule {
        return format!("Гибкий график: {times} раз в месяц — отмечайте в любой день.");
    }
    let mut dates = Vec::new();
    let mut day = today;
    for _ in 0..366 {
        if dates.len() >= 6 {
            break;
        }
        if schedule.is_due_on(day) {
            dates.push(format::weekday_short_date_ru(day));
        }
        let Some(next) = day.succ_opt() else {
            break;
        };
        day = next;
    }
    if dates.is_empty() {
        "В ближайший год нет подходящих дат — проверьте настройки расписания.".to_owned()
    } else {
        format!("Ближайшие даты: {}", dates.join(" · "))
    }
}

/// Derives the tracking type preset from the stored target and unit.
fn tracking_kind(target: f64, unit: &str) -> i32 {
    if unit.trim() == "мин" {
        2
    } else {
        i32::from(
            !((target - 1.0).abs() < f64::EPSILON
                && (unit.trim().is_empty() || unit.trim() == "раз")),
        )
    }
}

/// Copies every field of the new-habit form into a serialisable draft.
fn capture_habit_draft(state: &AppState, next_habit: String) -> HabitDraft {
    HabitDraft {
        name: state.get_new_habit_name().to_string(),
        target: state.get_new_habit_target().to_string(),
        unit: state.get_new_habit_unit().to_string(),
        category: state.get_new_habit_category().to_string(),
        description: state.get_new_habit_description().to_string(),
        reminder: state.get_new_habit_reminder().to_string(),
        pause: state.get_new_habit_pause().to_string(),
        goal: state.get_new_habit_goal().to_string(),
        challenge: state.get_new_habit_challenge().to_string(),
        min: state.get_new_habit_min().to_string(),
        stretch: state.get_new_habit_stretch().to_string(),
        goal_deadline: state.get_new_habit_goal_deadline().to_string(),
        subtasks: state.get_new_habit_subtasks().to_string(),
        month_days: state.get_new_habit_month_days().to_string(),
        number: state.get_new_habit_number().to_string(),
        color: state.get_new_habit_color(),
        icon: state.get_new_habit_icon(),
        kind: state.get_new_habit_kind(),
        schedule: state.get_new_habit_schedule(),
        routine: state.get_new_habit_routine(),
        negative: state.get_new_habit_negative(),
        days: [
            state.get_new_day_0(),
            state.get_new_day_1(),
            state.get_new_day_2(),
            state.get_new_day_3(),
            state.get_new_day_4(),
            state.get_new_day_5(),
            state.get_new_day_6(),
        ],
        weekday_targets: [
            state.get_new_habit_target_mon().to_string(),
            state.get_new_habit_target_tue().to_string(),
            state.get_new_habit_target_wed().to_string(),
            state.get_new_habit_target_thu().to_string(),
            state.get_new_habit_target_fri().to_string(),
            state.get_new_habit_target_sat().to_string(),
            state.get_new_habit_target_sun().to_string(),
        ],
        next_habit,
    }
}

/// Fills the form fields from a restored draft. `next_habit` is resolved by
/// the controller (the label is derived from candidate habit ids).
fn apply_habit_draft(state: &AppState, draft: &HabitDraft) {
    state.set_new_habit_name(draft.name.clone().into());
    state.set_new_habit_target(draft.target.clone().into());
    state.set_new_habit_unit(draft.unit.clone().into());
    state.set_new_habit_category(draft.category.clone().into());
    state.set_new_habit_description(draft.description.clone().into());
    state.set_new_habit_reminder(draft.reminder.clone().into());
    state.set_new_habit_pause(draft.pause.clone().into());
    state.set_new_habit_goal(draft.goal.clone().into());
    state.set_new_habit_challenge(draft.challenge.clone().into());
    state.set_new_habit_min(draft.min.clone().into());
    state.set_new_habit_stretch(draft.stretch.clone().into());
    state.set_new_habit_goal_deadline(draft.goal_deadline.clone().into());
    state.set_new_habit_subtasks(draft.subtasks.clone().into());
    state.set_new_habit_month_days(draft.month_days.clone().into());
    state.set_new_habit_number(draft.number.clone().into());
    state.set_new_habit_color(draft.color.clamp(0, 5));
    state.set_new_habit_icon(draft.icon.clamp(0, 20));
    state.set_new_habit_kind(draft.kind.clamp(0, 2));
    state.set_new_habit_schedule(draft.schedule.clamp(0, 4));
    state.set_new_habit_routine(draft.routine.clamp(0, 3));
    state.set_new_habit_negative(draft.negative);
    state.set_new_day_0(draft.days[0]);
    state.set_new_day_1(draft.days[1]);
    state.set_new_day_2(draft.days[2]);
    state.set_new_day_3(draft.days[3]);
    state.set_new_day_4(draft.days[4]);
    state.set_new_day_5(draft.days[5]);
    state.set_new_day_6(draft.days[6]);
    state.set_new_habit_target_mon(draft.weekday_targets[0].clone().into());
    state.set_new_habit_target_tue(draft.weekday_targets[1].clone().into());
    state.set_new_habit_target_wed(draft.weekday_targets[2].clone().into());
    state.set_new_habit_target_thu(draft.weekday_targets[3].clone().into());
    state.set_new_habit_target_fri(draft.weekday_targets[4].clone().into());
    state.set_new_habit_target_sat(draft.weekday_targets[5].clone().into());
    state.set_new_habit_target_sun(draft.weekday_targets[6].clone().into());
}

const WEEKDAYS_ORDER: [DayOfWeek; 7] = [
    DayOfWeek::Monday,
    DayOfWeek::Tuesday,
    DayOfWeek::Wednesday,
    DayOfWeek::Thursday,
    DayOfWeek::Friday,
    DayOfWeek::Saturday,
    DayOfWeek::Sunday,
];

fn clear_weekday_target_fields(state: &AppState) {
    state.set_new_habit_target_mon("".into());
    state.set_new_habit_target_tue("".into());
    state.set_new_habit_target_wed("".into());
    state.set_new_habit_target_thu("".into());
    state.set_new_habit_target_fri("".into());
    state.set_new_habit_target_sat("".into());
    state.set_new_habit_target_sun("".into());
}

fn set_weekday_target_fields(state: &AppState, targets: &BTreeMap<DayOfWeek, f64>) {
    let text = |day: DayOfWeek| {
        targets
            .get(&day)
            .copied()
            .map_or_else(String::new, format::number_ru)
    };
    state.set_new_habit_target_mon(text(DayOfWeek::Monday).into());
    state.set_new_habit_target_tue(text(DayOfWeek::Tuesday).into());
    state.set_new_habit_target_wed(text(DayOfWeek::Wednesday).into());
    state.set_new_habit_target_thu(text(DayOfWeek::Thursday).into());
    state.set_new_habit_target_fri(text(DayOfWeek::Friday).into());
    state.set_new_habit_target_sat(text(DayOfWeek::Saturday).into());
    state.set_new_habit_target_sun(text(DayOfWeek::Sunday).into());
}

fn weekday_targets_from_state(
    state: &AppState,
    base_target: f64,
) -> Result<BTreeMap<DayOfWeek, f64>, String> {
    let mon = state.get_new_habit_target_mon();
    let tue = state.get_new_habit_target_tue();
    let wed = state.get_new_habit_target_wed();
    let thu = state.get_new_habit_target_thu();
    let fri = state.get_new_habit_target_fri();
    let sat = state.get_new_habit_target_sat();
    let sun = state.get_new_habit_target_sun();
    weekday_targets_from_texts(
        base_target,
        [
            mon.as_str(),
            tue.as_str(),
            wed.as_str(),
            thu.as_str(),
            fri.as_str(),
            sat.as_str(),
            sun.as_str(),
        ],
    )
}

/// Parses seven optional per-weekday targets (Mon..Sun). Empty fields mean
/// "use the base target"; values equal to the base target are not stored as
/// redundant overrides. Invalid values produce a user-facing message.
fn weekday_targets_from_texts(
    base_target: f64,
    texts: [&str; 7],
) -> Result<BTreeMap<DayOfWeek, f64>, String> {
    let mut targets = BTreeMap::new();
    for (day, raw) in WEEKDAYS_ORDER.iter().zip(texts) {
        let text = raw.trim().replace(',', ".");
        if text.is_empty() {
            continue;
        }
        let Ok(value) = text.parse::<f64>() else {
            return Err(format!(
                "Цель на {} должна быть числом",
                weekday_edit_label(*day)
            ));
        };
        if !value.is_finite() || value <= 0.0 || value > 1_000_000.0 {
            return Err(format!(
                "Цель на {} должна быть положительным числом",
                weekday_edit_label(*day)
            ));
        }
        if (value - base_target).abs() > 1e-6 {
            targets.insert(*day, value);
        }
    }
    Ok(targets)
}

fn weekday_edit_label(day: DayOfWeek) -> &'static str {
    match day {
        DayOfWeek::Monday => "понедельник",
        DayOfWeek::Tuesday => "вторник",
        DayOfWeek::Wednesday => "среду",
        DayOfWeek::Thursday => "четверг",
        DayOfWeek::Friday => "пятницу",
        DayOfWeek::Saturday => "субботу",
        DayOfWeek::Sunday => "воскресенье",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subtasks_parse_variants_and_reject_garbage() {
        let parsed =
            parse_subtasks("Отжимания 3x12; Планка 3х30; Приседания 20; Растяжка").unwrap();
        assert_eq!(parsed.len(), 4);
        assert_eq!((parsed[0].sets, parsed[0].reps), (3, 12));
        assert_eq!(parsed[0].name, "Отжимания");
        assert_eq!((parsed[1].sets, parsed[1].reps), (3, 30));
        assert_eq!((parsed[2].sets, parsed[2].reps), (1, 20));
        assert_eq!((parsed[3].sets, parsed[3].reps), (1, 1));
        assert_eq!(parsed[0].summary(), "Отжимания 3×12");
        assert_eq!(parse_subtasks("; ;").unwrap().len(), 0);
        assert!(parse_subtasks("Бег 0x10").is_err());
        assert!(parse_subtasks("Бег 3x").is_err());
        assert!(parse_subtasks("x10").is_err());
    }

    #[test]
    fn month_days_parse_deduplicates_and_validates() {
        assert_eq!(parse_month_days("1, 15 31;1").unwrap(), vec![1, 15, 31]);
        assert!(parse_month_days("0").is_err());
        assert!(parse_month_days("32").is_err());
        assert!(parse_month_days("  ").is_err());
    }

    #[test]
    fn weekday_targets_parse_optional_overrides() {
        let targets = weekday_targets_from_texts(8.0, ["", "8", " 10 ", "8,5", "", "abc", "0"]);
        assert!(targets.is_err(), "non-numeric / zero values are rejected");
        let targets =
            weekday_targets_from_texts(8.0, ["", "8", " 10 ", "8,5", "", "", ""]).unwrap();
        assert_eq!(targets.get(&DayOfWeek::Wednesday), Some(&10.0));
        assert_eq!(targets.get(&DayOfWeek::Thursday), Some(&8.5));
        // Equal to the base target is not stored as a redundant override.
        assert!(!targets.contains_key(&DayOfWeek::Tuesday));
        assert_eq!(targets.len(), 2);
        assert!(
            weekday_targets_from_texts(8.0, ["", "", "", "", "", "", ""])
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn schedule_preview_lists_next_due_dates() {
        let today = NaiveDate::from_ymd_opt(2026, 2, 2).unwrap(); // Monday
        let weekdays = HabitSchedule::weekdays([DayOfWeek::Monday, DayOfWeek::Friday]).unwrap();
        let preview = schedule_preview(&weekdays, today);
        assert!(preview.contains("Ближайшие даты:"));
        assert!(preview.contains("Пн"));
        assert!(preview.contains("Пт"));
        let monthly = HabitSchedule::month_days([1, 15]).unwrap();
        let preview = schedule_preview(&monthly, today);
        assert!(preview.contains("15"));
        let flexible = HabitSchedule::times_per_week(3).unwrap();
        assert!(schedule_preview(&flexible, today).contains("3 раз в неделю"));
    }
}
