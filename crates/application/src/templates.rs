//! Built-in habit templates and the colour palette used by the habit form.

use habits_domain::habit::HabitSchedule;
use serde::{Deserialize, Serialize};

/// Six "Очаг" (Hearth) accents: ember, moss, amber, slate blue, rose and plum.
/// They match the swatches in the habit form, stay legible on the warm
/// limestone paper and on the night sheet, and echo the four accent palettes.
pub const HABIT_PALETTE: [&str; 6] = [
    "#C0491F", "#2F7A58", "#B7791F", "#3D5A80", "#B23A5A", "#7A3E8F",
];

/// Palettes used by older builds. Existing habits keep their stored colour in
/// SQLite; `palette_index` maps these hex values onto the matching new slot so
/// opening an old habit preselects the closest swatch instead of jumping to
/// the first one.
const LEGACY_PALETTES: [[&str; 6]; 2] = [
    [
        "#2447E0", "#14855A", "#D97706", "#7C3AED", "#D93B5C", "#4F5BD5",
    ],
    [
        "#0071E3", "#34C759", "#FF9500", "#AF52DE", "#FF2D55", "#5856D6",
    ],
];

/// A ready-made habit the user can add with one click.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HabitTemplate {
    pub label: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub unit: &'static str,
    pub target: f64,
    pub description: &'static str,
    pub color: &'static str,
    pub schedule: HabitSchedule,
}

/// Eight curated habits covering the most common intentions.
#[must_use]
pub fn templates() -> Vec<HabitTemplate> {
    vec![
        HabitTemplate {
            label: "Вода",
            name: "Вода",
            category: "Здоровье",
            unit: "стаканов",
            target: 8.0,
            description: "8 стаканов воды за день",
            color: "#3D5A80",
            schedule: HabitSchedule::Daily,
        },
        HabitTemplate {
            label: "Чтение",
            name: "Чтение",
            category: "Развитие",
            unit: "стр.",
            target: 20.0,
            description: "20 страниц книги",
            color: "#7A3E8F",
            schedule: HabitSchedule::Daily,
        },
        HabitTemplate {
            label: "Зарядка",
            name: "Зарядка",
            category: "Здоровье",
            unit: "раз",
            target: 1.0,
            description: "10 минут утренней зарядки",
            color: "#2F7A58",
            schedule: HabitSchedule::Daily,
        },
        HabitTemplate {
            label: "Прогулка",
            name: "Прогулка",
            category: "Здоровье",
            unit: "мин",
            target: 30.0,
            description: "30 минут на свежем воздухе",
            color: "#2F7A58",
            schedule: HabitSchedule::Daily,
        },
        HabitTemplate {
            label: "Медитация",
            name: "Медитация",
            category: "Внимание",
            unit: "мин",
            target: 10.0,
            description: "10 минут тишины",
            color: "#B7791F",
            schedule: HabitSchedule::Daily,
        },
        HabitTemplate {
            label: "Английский",
            name: "Английский",
            category: "Развитие",
            unit: "мин",
            target: 15.0,
            description: "15 минут практики языка",
            color: "#C0491F",
            schedule: HabitSchedule::Daily,
        },
        HabitTemplate {
            label: "Без сахара",
            name: "Без сахара",
            category: "Здоровье",
            unit: "день",
            target: 1.0,
            description: "День без добавленного сахара",
            color: "#B23A5A",
            schedule: HabitSchedule::Daily,
        },
        HabitTemplate {
            label: "Сон до 23:00",
            name: "Сон до 23:00",
            category: "Здоровье",
            unit: "раз",
            target: 1.0,
            description: "Лечь спать до 23:00",
            color: "#3D5A80",
            schedule: HabitSchedule::Daily,
        },
    ]
}

/// A ready-made bundle of habits (a morning or evening routine) that can be
/// added with one tap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HabitSet {
    pub title: &'static str,
    pub hint: &'static str,
    /// Indices into [`templates`].
    pub habit_indices: &'static [usize],
}

/// Three curated sets built from the templates above.
#[must_use]
pub fn habit_sets() -> Vec<HabitSet> {
    vec![
        HabitSet {
            title: "Утренний распорядок",
            hint: "Зарядка, вода и медитация одно за другим",
            habit_indices: &[2, 0, 4],
        },
        HabitSet {
            title: "Вечерний распорядок",
            hint: "Чтение и сон до 23:00",
            habit_indices: &[1, 7],
        },
        HabitSet {
            title: "Здоровье",
            hint: "Вода, прогулка и день без сахара",
            habit_indices: &[0, 3, 6],
        },
    ]
}

/// Index of `color` in the palette (current or legacy hex); unknown colours
/// fall back to the first slot.
#[must_use]
pub fn palette_index(color: &str) -> usize {
    if let Some(index) = HABIT_PALETTE
        .iter()
        .position(|candidate| candidate.eq_ignore_ascii_case(color))
    {
        return index;
    }
    for legacy in &LEGACY_PALETTES {
        if let Some(index) = legacy
            .iter()
            .position(|candidate| candidate.eq_ignore_ascii_case(color))
        {
            return index;
        }
    }
    // Even older green (pre-blue) builds.
    if color.eq_ignore_ascii_case("#5B8C6E") {
        return 0;
    }
    0
}

#[cfg(test)]
mod tests {
    use habits_domain::values::{HabitName, TargetAmount, is_hex_color};

    use super::*;

    #[test]
    fn eight_templates_have_valid_content() {
        let list = templates();
        assert_eq!(list.len(), 8);
        for item in &list {
            assert_ne!(item.label, "");
            assert!(HabitName::new(item.name).is_ok());
            assert!(TargetAmount::new(item.target).is_ok());
            assert!(is_hex_color(item.color));
            assert!(item.schedule.validate().is_ok());
            assert!(palette_index(item.color) < HABIT_PALETTE.len());
        }
        let labels: Vec<&str> = list.iter().map(|item| item.label).collect();
        assert!(labels.contains(&"Вода"));
        assert!(labels.contains(&"Чтение"));
    }

    #[test]
    fn habit_sets_reference_valid_templates() {
        let list = templates();
        let sets = habit_sets();
        assert_eq!(sets.len(), 3);
        for set in &sets {
            assert_ne!(set.title, "");
            assert_ne!(set.habit_indices.len(), 0);
            for index in set.habit_indices {
                assert!(*index < list.len(), "set references an unknown template");
            }
        }
    }

    #[test]
    fn palette_entries_are_valid_hex_colors_and_unique() {
        let mut seen = std::collections::BTreeSet::new();
        for color in HABIT_PALETTE {
            assert!(is_hex_color(color));
            assert!(seen.insert(color.to_ascii_lowercase()));
        }
        // Current palette colours map onto their own slot ...
        for (index, color) in HABIT_PALETTE.iter().enumerate() {
            assert_eq!(palette_index(color), index);
        }
        // ... and colours saved by older builds preselect the same slot.
        assert_eq!(palette_index("#2447E0"), 0);
        assert_eq!(palette_index("#14855A"), 1);
        assert_eq!(palette_index("#34c759"), 1);
        assert_eq!(palette_index("#AF52DE"), 3);
        assert_eq!(palette_index("#5B8C6E"), 0);
        assert_eq!(palette_index("#C0491F"), 0);
        // Every template uses a colour from the current palette.
        for item in templates() {
            assert!(HABIT_PALETTE.contains(&item.color));
        }
    }
}
