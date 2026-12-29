//! Static UI translations (Russian, Armenian, English) and dynamic page titles.
//!
//! The string table lives in `crates/presentation/i18n.tsv`; `build.rs` turns it
//! into constants and the `apply_table` setter for the Slint `I18n` global, and
//! `cargo xtask i18n` regenerates `ui/i18n.slint` from the same data.

use std::sync::atomic::{AtomicU8, Ordering};

use slint::ComponentHandle as _;

use crate::AppWindow;

include!(concat!(env!("OUT_DIR"), "/i18n_generated.rs"));

/// Applies every static interface string for `lang` ("ru", "hy" or "en").
pub fn apply_language(ui: &AppWindow, lang: &str) {
    let table = match lang {
        "hy" => &HY,
        "en" => &EN,
        _ => &RU,
    };
    apply_table(ui, table);
}

/// Active interface language for dynamic strings ("ru", "hy" or "en").
static CURRENT: AtomicU8 = AtomicU8::new(0);

/// Active language index: 0 = Russian, 1 = Armenian, 2 = English.
#[must_use]
pub fn lang_index() -> u8 {
    CURRENT.load(Ordering::Relaxed)
}

/// Remembers the chosen language for dynamic strings (titles, summaries).
pub fn set_language(lang: &str) {
    let code = match lang {
        "hy" => 1,
        "en" => 2,
        _ => 0,
    };
    CURRENT.store(code, Ordering::Relaxed);
}

/// Translates a dynamic Russian string with `{0}`, `{1}` placeholders kept as-is.
/// Unknown strings fall back to Russian so nothing disappears.
#[must_use]
pub fn tr(ru: &str) -> String {
    match CURRENT.load(Ordering::Relaxed) {
        1 => hy(ru).unwrap_or(ru).to_owned(),
        2 => en(ru).unwrap_or(ru).to_owned(),
        _ => ru.to_owned(),
    }
}

const PAGE_STRINGS: &[(&str, &str, &str)] = &[
    ("Сегодня", "Այսօր", "Today"),
    (
        "Ритм дня: привычки, сон, время и короткая заметка.",
        "Օրվա ռիթմը՝ սովորություններ, քուն, ժամանակ և կարճ գրառում։",
        "Daily rhythm: habits, sleep, time and a short note.",
    ),
    ("Привычки", "Սովորություններ", "Habits"),
    (
        "Управляйте списком и архивом. История не удаляется.",
        "Կառավարեք ցանկը և արխիվը։ Պատմությունը չի ջնջվում։",
        "Manage your list and archive. History is never deleted.",
    ),
    ("Календарь", "Օրացույց", "Calendar"),
    (
        "Месяц или неделя как карта: привычки, сон, время и дневник.",
        "Ամիսը կամ շաբաթը որպես քարտեզ՝ սովորություններ, քուն, ժամանակ և օրագիր։",
        "Month or week as a map: habits, sleep, time and journal.",
    ),
    ("Дневник", "Օրագիր", "Journal"),
    (
        "Одна страница в день. Контекст для закономерностей.",
        "Օրը մեկ էջ։ Համատեքստ օրինաչափությունների համար։",
        "One page a day. Context for patterns.",
    ),
    ("Анализ", "Վերլուծություն", "Insights"),
    (
        "Статистика, связи и рекомендации по вашим данным.",
        "Վիճակագրություն, կապեր և խորհուրդներ ձեր տվյալների հիման վրա։",
        "Statistics, correlations and recommendations from your data.",
    ),
    ("Настройки", "Կարգավորումներ", "Settings"),
    (
        "Тема, шрифт, функции, цели, напоминания, копии и здоровье базы.",
        "Թեմա, տառաչափ, ֆունկցիաներ, նպատակներ, հիշեցումներ, պատճեններ և բազայի վիճակ։",
        "Theme, font, features, goals, reminders, backups and database health.",
    ),
    ("Поиск", "Որոնում", "Search"),
    (
        "Поиск по привычкам, дневнику, времени и заметкам о сне.",
        "Որոնում սովորություններում, օրագրում, ժամանակում և քնի գրառումներում։",
        "Search habits, journal, time and sleep notes.",
    ),
    ("Обзор", "Ակնարկ", "Review"),
    (
        "Итоги недели, ритм по дням и заметка для себя.",
        "Շաբաթվա ամփոփում, օրերի ռիթմ և գրառում ինքդ քեզ համար։",
        "Weekly results, daily rhythm and a note for yourself.",
    ),
    ("Напоминание", "Հիշեցում", "Reminder"),
    ("низко", "ցածր", "low"),
    ("ниже нормы", "նորմայից ցածր", "below normal"),
    ("норма", "նորմա", "normal"),
    ("хорошо", "լավ", "good"),
    ("идеально", "իդեալական", "ideal"),
    ("нет данных", "տվյալներ չկան", "no data"),
    (
        "Графики прогресса",
        "Առաջընթացի գրաֆիկներ",
        "Progress charts",
    ),
    ("выбрано", "ընտրված", "selected"),
    ("показано", "ցուցադրված", "shown"),
    ("Фокус", "Կենտրոնացում", "Focus"),
    ("Сон", "Քուն", "Sleep"),
    ("Время", "Ժամանակ", "Time"),
    ("Достижения", "Նվաճումներ", "Achievements"),
    ("Фокус по дням", "Կենտրոնացումն ըստ օրերի", "Focus by day"),
    (
        "Фокус: среднее за 7 дней",
        "Կենտրոնացում՝ 7 օրվա միջին",
        "Focus: 7-day average",
    ),
    (
        "Накопленный фокус",
        "Կուտակված կենտրոնացում",
        "Cumulative focus",
    ),
    (
        "Фокус по неделям",
        "Կենտրոնացումն ըստ շաբաթների",
        "Focus by week",
    ),
    (
        "Фокус по месяцам",
        "Կենտրոնացումն ըստ ամիսների",
        "Focus by month",
    ),
    (
        "Фокус по дням недели",
        "Կենտրոնացումն ըստ շաբաթվա օրերի",
        "Focus by weekday",
    ),
    (
        "Фокус: компонент привычек",
        "Կենտրոնացում՝ սովորությունների բաղադրիչ",
        "Focus: habits component",
    ),
    (
        "Фокус: компонент времени",
        "Կենտրոնացում՝ ժամանակի բաղադրիչ",
        "Focus: time component",
    ),
    (
        "Фокус: компонент сна",
        "Կենտրոնացում՝ քնի բաղադրիչ",
        "Focus: sleep component",
    ),
    (
        "Компоненты фокуса",
        "Կենտրոնացման բաղադրիչներ",
        "Focus components",
    ),
    (
        "Привычки по дням",
        "Սովորություններն ըստ օրերի",
        "Habits by day",
    ),
    (
        "Накопленные привычки",
        "Կուտակված սովորություններ",
        "Cumulative habits",
    ),
    (
        "Выполнено привычек по дням",
        "Կատարված սովորություններն ըստ օրերի",
        "Completed habits by day",
    ),
    (
        "Плановых привычек по дням",
        "Պլանավորված սովորություններն ըստ օրերի",
        "Planned habits by day",
    ),
    (
        "Привычки по неделям",
        "Սովորություններն ըստ շաբաթների",
        "Habits by week",
    ),
    (
        "Привычки по месяцам",
        "Սովորություններն ըստ ամիսների",
        "Habits by month",
    ),
    (
        "Привычки по дням недели",
        "Սովորություններն ըստ շաբաթվա օրերի",
        "Habits by weekday",
    ),
    (
        "Рейтинг привычек",
        "Սովորությունների վարկանիշ",
        "Habit ranking",
    ),
    (
        "Сырой процент выполнения",
        "Կատարման հում տոկոս",
        "Raw completion ratio",
    ),
    ("Серии привычек", "Սովորությունների շարքեր", "Habit streaks"),
    ("Лучшие серии привычек", "Լավագույն շարքեր", "Best streaks"),
    (
        "Выполнений по привычкам",
        "Կատարումներն ըստ սովորությունների",
        "Completions per habit",
    ),
    (
        "Суммарное количество по привычкам",
        "Ընդհանուր քանակն ըստ սովորությունների",
        "Total amount per habit",
    ),
    (
        "Ожидаемые выполнения по привычкам",
        "Սպասվող կատարումներն ըստ սովորությունների",
        "Expected completions per habit",
    ),
    ("Сон по дням", "Քունն ըստ օրերի", "Sleep by day"),
    ("Сон и цель", "Քունը և նպատակը", "Sleep vs goal"),
    (
        "Сон: среднее за 7 дней",
        "Քուն՝ 7 օրվա միջին",
        "Sleep: 7-day average",
    ),
    ("Сон по неделям", "Քունն ըստ շաբաթների", "Sleep by week"),
    (
        "Сон по дням недели",
        "Քունն ըստ շաբաթվա օրերի",
        "Sleep by weekday",
    ),
    (
        "Недосып к цели",
        "Քնի պակասը նպատակի նկատմամբ",
        "Sleep debt to goal",
    ),
    (
        "Запас сна над целью",
        "Քնի ավելցուկը նպատակի նկատմամբ",
        "Sleep above goal",
    ),
    ("Накопленный сон", "Կուտակված քուն", "Cumulative sleep"),
    (
        "Полезное время по дням",
        "Օգտակար ժամանակն ըստ օրերի",
        "Useful time by day",
    ),
    (
        "Бесполезное время по дням",
        "Անօգուտ ժամանակն ըստ օրերի",
        "Wasted time by day",
    ),
    (
        "Нейтральное время по дням",
        "Չեզոք ժամանակն ըստ օրերի",
        "Neutral time by day",
    ),
    (
        "Учтённое время по дням",
        "Հաշվառված ժամանակն ըստ օրերի",
        "Tracked time by day",
    ),
    (
        "Доля полезного времени",
        "Օգտակար ժամանակի մասնաբաժինը",
        "Useful time share",
    ),
    (
        "Доля бесполезного времени",
        "Անօգուտ ժամանակի մասնաբաժինը",
        "Wasted time share",
    ),
    (
        "Накопленное полезное время",
        "Կուտակված օգտակար ժամանակ",
        "Cumulative useful time",
    ),
    (
        "Полезное время по неделям",
        "Օգտակար ժամանակն ըստ շաբաթների",
        "Useful time by week",
    ),
    (
        "Полезное время по дням недели",
        "Օգտակար ժամանակն ըստ շաբաթվա օրերի",
        "Useful time by weekday",
    ),
    (
        "Учтённое время по дням недели",
        "Հաշվառված ժամանակն ըստ շաբաթվա օրերի",
        "Tracked time by weekday",
    ),
    ("Дневник по дням", "Օրագիրն ըստ օրերի", "Journal by day"),
    (
        "Дневник по неделям",
        "Օրագիրն ըստ շաբաթների",
        "Journal by week",
    ),
    (
        "Дневник по дням недели",
        "Օրագիրն ըստ շաբաթվա օրերի",
        "Journal by weekday",
    ),
    (
        "Настроение по дням",
        "Տրամադրությունն ըստ օրերի",
        "Mood by day",
    ),
    (
        "Настроение: среднее за 7 дней",
        "Տրամադրություն՝ 7 օրվա միջին",
        "Mood: 7-day average",
    ),
    (
        "Настроение по дням недели",
        "Տրամադրությունն ըստ շաբաթվա օրերի",
        "Mood by weekday",
    ),
    ("Энергия по дням", "Էներգիան ըստ օրերի", "Energy by day"),
    (
        "Энергия: среднее за 7 дней",
        "Էներգիա՝ 7 օրվա միջին",
        "Energy: 7-day average",
    ),
    (
        "Энергия по дням недели",
        "Էներգիան ըստ շաբաթվա օրերի",
        "Energy by weekday",
    ),
    (
        "Прогресс достижений",
        "Նվաճումների առաջընթաց",
        "Achievement progress",
    ),
    ("Новая привычка", "Նոր սովորություն", "New habit"),
    ("Изменить привычку", "Փոխել սովորությունը", "Edit habit"),
    ("Создать", "Ստեղծել", "Create"),
    (
        "Привычка добавлена",
        "Սովորությունը ավելացված է",
        "Habit added",
    ),
    ("Сохранить", "Պահել", "Save"),
    (
        "Привычка сохранена",
        "Սովորությունը պահպանված է",
        "Habit saved",
    ),
    (
        "Привычка создана",
        "Սովորությունը ստեղծված է",
        "Habit created",
    ),
    (
        "Такая привычка уже есть в списке",
        "Նման սովորություն արդեն կա ցանկում",
        "This habit is already in your list",
    ),
    (
        "Введите название привычки",
        "Մուտքագրեք սովորության անվանումը",
        "Enter a habit name",
    ),
    (
        "Название слишком длинное (до 120 символов)",
        "Անվանումը շատ երկար է (մինչև 120 նշան)",
        "The name is too long (up to 120 characters)",
    ),
    ("раз", "անգամ", "time"),
    (
        "Пока нет активных привычек",
        "Դեռ ակտիվ սովորություններ չկան",
        "No active habits yet",
    ),
    (
        "Начните с одной: маленькая ежедневная привычка надёжнее большой цели.",
        "Սկսեք մեկից՝ փոքր ամենօրյա սովորությունն ավելի հուսալի է, քան մեծ նպատակը։",
        "Start with one: a small daily habit beats a big goal.",
    ),
    ("Ничего не найдено", "Ոչինչ չի գտնվել", "Nothing found"),
    (
        "Измените запрос или выберите другую категорию — или добавьте привычку выше.",
        "Փոխեք հարցումը կամ ընտրեք այլ կատեգորիա՝ կամ ավելացրեք սովորություն վերևում։",
        "Change the query or pick another category — or add a habit above.",
    ),
    ("Акцент обновлён", "Ակցենտը թարմացված է", "Accent updated"),
    (
        "Настройки раздела сброшены",
        "Բաժնի կարգավորումները վերականգնված են",
        "Section reset to defaults",
    ),
    (
        "Раздел закреплён в избранном",
        "Բաժինը ամրացված է ընտրյալներում",
        "Section pinned to favourites",
    ),
    (
        "Раздел убран из избранного",
        "Բաժինը հեռացված է ընտրյալներից",
        "Section removed from favourites",
    ),
];

fn hy(ru: &str) -> Option<&'static str> {
    PAGE_STRINGS
        .iter()
        .find(|(r, _, _)| *r == ru)
        .map(|(_, h, _)| *h)
}

fn en(ru: &str) -> Option<&'static str> {
    PAGE_STRINGS
        .iter()
        .find(|(r, _, _)| *r == ru)
        .map(|(_, _, e)| *e)
}
