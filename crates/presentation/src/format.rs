//! Pure formatting helpers shared by the controller. All user-facing Russian
//! pluralisation and date formatting lives here, tested without a UI.

use chrono::{DateTime, Datelike, Local, NaiveDate, Utc};
use habits_analytics::trend::{Trend, TrendDirection};
use habits_domain::habit::HabitSchedule;
use habits_domain::streak::StreakUnit;

const MONTHS_NOMINATIVE: [&str; 12] = [
    "Январь",
    "Февраль",
    "Март",
    "Апрель",
    "Май",
    "Июнь",
    "Июль",
    "Август",
    "Сентябрь",
    "Октябрь",
    "Ноябрь",
    "Декабрь",
];

const MONTHS_GENITIVE: [&str; 12] = [
    "января",
    "февраля",
    "марта",
    "апреля",
    "мая",
    "июня",
    "июля",
    "августа",
    "сентября",
    "октября",
    "ноября",
    "декабря",
];

const WEEKDAYS: [&str; 7] = [
    "понедельник",
    "вторник",
    "среда",
    "четверг",
    "пятница",
    "суббота",
    "воскресенье",
];

const WEEKDAYS_SHORT: [&str; 7] = ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"];

// ---- Armenian and English calendar names (0 = ru, 1 = hy, 2 = en) ----------

const MONTHS_NOMINATIVE_HY: [&str; 12] = [
    "հունվար",
    "փետրվար",
    "մարտ",
    "ապրիլ",
    "մայիս",
    "հունիս",
    "հուլիս",
    "օգոստոս",
    "սեպտեմբեր",
    "հոկտեմբեր",
    "նոյեմբեր",
    "դեկտեմբեր",
];

const MONTHS_GENITIVE_HY: [&str; 12] = MONTHS_NOMINATIVE_HY;

const MONTHS_SHORT_HY: [&str; 12] = [
    "հնվ", "փտվ", "մրտ", "ապր", "մյս", "հնս", "հլս", "օգս", "սեպ", "հոկ", "նոյ", "դեկ",
];

const WEEKDAYS_HY: [&str; 7] = [
    "երկուշաբթի",
    "երեքշաբթի",
    "չորեքշաբթի",
    "հինգշաբթի",
    "ուրբաթ",
    "շաբաթ",
    "կիրակի",
];

const WEEKDAYS_SHORT_HY: [&str; 7] = ["Երկ", "Երք", "Չրք", "Հնգ", "Ուր", "Շբթ", "Կիր"];

const MONTHS_NOMINATIVE_EN: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

const MONTHS_GENITIVE_EN: [&str; 12] = MONTHS_NOMINATIVE_EN;

const MONTHS_SHORT_EN: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

const WEEKDAYS_EN: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

const WEEKDAYS_SHORT_EN: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

fn months_nominative() -> &'static [&'static str; 12] {
    match crate::i18n::lang_index() {
        1 => &MONTHS_NOMINATIVE_HY,
        2 => &MONTHS_NOMINATIVE_EN,
        _ => &MONTHS_NOMINATIVE,
    }
}

fn months_genitive() -> &'static [&'static str; 12] {
    match crate::i18n::lang_index() {
        1 => &MONTHS_GENITIVE_HY,
        2 => &MONTHS_GENITIVE_EN,
        _ => &MONTHS_GENITIVE,
    }
}

fn months_short() -> &'static [&'static str; 12] {
    match crate::i18n::lang_index() {
        1 => &MONTHS_SHORT_HY,
        2 => &MONTHS_SHORT_EN,
        _ => &MONTHS_SHORT,
    }
}

fn weekdays() -> &'static [&'static str; 7] {
    match crate::i18n::lang_index() {
        1 => &WEEKDAYS_HY,
        2 => &WEEKDAYS_EN,
        _ => &WEEKDAYS,
    }
}

fn weekdays_short() -> &'static [&'static str; 7] {
    match crate::i18n::lang_index() {
        1 => &WEEKDAYS_SHORT_HY,
        2 => &WEEKDAYS_SHORT_EN,
        _ => &WEEKDAYS_SHORT,
    }
}

#[must_use]
pub fn long_date_ru(date: NaiveDate) -> String {
    format!(
        "{} {} {}",
        date.day(),
        months_genitive()[(date.month0()) as usize],
        date.year()
    )
}

/// Day number of the month for the Today masthead: `26`.
#[must_use]
pub fn day_number(date: NaiveDate) -> String {
    date.day().to_string()
}

/// Genitive month name in the active language ("декабря").
#[must_use]
pub fn month_genitive(date: NaiveDate) -> &'static str {
    months_genitive()[date.month0() as usize]
}

/// Weekday name in the active language ("суббота").
#[must_use]
pub fn weekday_name(date: NaiveDate) -> &'static str {
    weekdays()[date.weekday().num_days_from_monday() as usize]
}

#[must_use]
pub fn weekday_date_ru(date: NaiveDate) -> String {
    format!(
        "{}, {}",
        weekdays()[date.weekday().num_days_from_monday() as usize],
        long_date_ru(date)
    )
}

#[must_use]
pub fn short_date_ru(date: NaiveDate) -> String {
    date.format("%d.%m.%Y").to_string()
}

/// "Пн, 21.12.2026" — compact label for week rows.
#[must_use]
pub fn weekday_short_date_ru(date: NaiveDate) -> String {
    format!(
        "{}, {}",
        weekdays_short()[date.weekday().num_days_from_monday() as usize],
        short_date_ru(date)
    )
}

const MONTHS_SHORT: [&str; 12] = [
    "янв.", "фев.", "мар.", "апр.", "мая", "июн.", "июл.", "авг.", "сен.", "окт.", "ноя.", "дек.",
];

/// Compact week title: "14–20 дек. 2026" or "28 дек. – 3 янв. 2027".
#[must_use]
pub fn week_range_ru(start: NaiveDate, end: NaiveDate) -> String {
    let start_month = months_short()[start.month0() as usize];
    let end_month = months_short()[end.month0() as usize];
    if start.year() == end.year() && start.month() == end.month() {
        format!(
            "{}–{} {start_month} {}",
            start.day(),
            end.day(),
            start.year()
        )
    } else if start.year() == end.year() {
        format!(
            "{} {start_month} – {} {end_month} {}",
            start.day(),
            end.day(),
            start.year()
        )
    } else {
        format!(
            "{} {start_month} {} – {} {end_month} {}",
            start.day(),
            start.year(),
            end.day(),
            end.year()
        )
    }
}

#[must_use]
pub fn month_title_ru(year: i32, month: u32) -> String {
    let index = month.saturating_sub(1).min(11) as usize;
    format!("{} {year}", months_nominative()[index])
}

#[must_use]
pub fn schedule_ru(schedule: &HabitSchedule) -> String {
    match schedule {
        HabitSchedule::Daily => "Каждый день".to_owned(),
        HabitSchedule::Weekdays { days } => {
            let labels: Vec<&str> = habits_domain::days::DayOfWeek::ALL
                .iter()
                .filter(|day| days.contains(day))
                .map(|day| WEEKDAYS_SHORT[day.index()])
                .collect();
            if labels.is_empty() {
                "По дням недели".to_owned()
            } else {
                format!("По дням: {}", labels.join(", "))
            }
        }
        HabitSchedule::TimesPerWeek { times } => {
            let word = if (2_u8..=4).contains(times) {
                "раза"
            } else {
                "раз"
            };
            format!("{times} {word} в неделю")
        }
        HabitSchedule::EveryNDays { interval, .. } => {
            if *interval == 1 {
                "Каждый день".to_owned()
            } else {
                format!("Каждые {interval} дн.")
            }
        }
        HabitSchedule::MonthDays { days } => {
            let list: Vec<String> = days.iter().map(u8::to_string).collect();
            if list.is_empty() {
                "Числа месяца".to_owned()
            } else {
                format!("Числа месяца: {}", list.join(", "))
            }
        }
        HabitSchedule::TimesPerMonth { times } => {
            let word = if (2_u8..=4).contains(times) {
                "раза"
            } else {
                "раз"
            };
            format!("{times} {word} в месяц")
        }
        HabitSchedule::NthWeekdayOfMonth { ordinal, weekday } => {
            let ordinal = match *ordinal {
                -1 => "последний".to_owned(),
                1 => "первый".to_owned(),
                2 => "второй".to_owned(),
                3 => "третий".to_owned(),
                4 => "четвёртый".to_owned(),
                5 => "пятый".to_owned(),
                other => other.to_string(),
            };
            format!("{ordinal} {} месяца", WEEKDAYS_SHORT[weekday.index()])
        }
    }
}

#[must_use]
pub fn number_ru(value: f64) -> String {
    if (value - value.round()).abs() < 1e-6 {
        format!("{}", value.round() as i64)
    } else {
        format!("{value:.1}")
    }
}

#[must_use]
pub fn target_ru(target: f64, unit: &str) -> String {
    let number = number_ru(target);
    if unit.is_empty() {
        number
    } else {
        format!("{number} {unit}")
    }
}

#[must_use]
pub fn minutes_hhmm(minutes: u32) -> String {
    format!("{}:{:02}", minutes / 60, minutes % 60)
}

#[must_use]
pub fn duration_ru(minutes: u32) -> String {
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

#[must_use]
pub fn streak_ru(value: u32, unit: StreakUnit) -> String {
    match unit {
        StreakUnit::Days => format!("{value} дн."),
        StreakUnit::Weeks => format!("{value} нед."),
        StreakUnit::Months => format!("{value} мес."),
    }
}

#[must_use]
pub fn mood_label_ru(mood: i32) -> String {
    match mood {
        0 => "Без оценки".to_owned(),
        1 => "Тяжело".to_owned(),
        2 => "Так себе".to_owned(),
        3 => "Нормально".to_owned(),
        4 => "Хорошо".to_owned(),
        _ => "Отлично".to_owned(),
    }
}

#[must_use]
pub fn energy_label_ru(energy: i32) -> String {
    match energy {
        0 => "Без оценки".to_owned(),
        1 => "Нет сил".to_owned(),
        2 => "Мало сил".to_owned(),
        3 => "Нормально".to_owned(),
        4 => "Бодро".to_owned(),
        _ => "Полон сил".to_owned(),
    }
}

#[must_use]
pub fn backup_time(value: DateTime<Utc>) -> String {
    value
        .with_timezone(&Local)
        .format("%d.%m.%Y %H:%M")
        .to_string()
}

#[must_use]
pub fn bytes_ru(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} МБ", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.0} КБ", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} Б")
    }
}

/// Formats an expectation without hiding fractional quota partials.
#[must_use]
pub fn expected_value(value: f64) -> String {
    if !value.is_finite() {
        return "—".to_owned();
    }
    if (value - value.round()).abs() < 1e-9 {
        format!("{}", value.round() as i64)
    } else {
        format!("{value:.1}")
    }
}

#[must_use]
pub fn trend_ru(trend: Option<&Trend>) -> String {
    match trend {
        None => "мало данных для сравнения".to_owned(),
        Some(trend) => match trend.direction {
            TrendDirection::Up => match trend.change_percent {
                Some(percent) => format!("рост на {:.0}%", percent.abs() * 100.0),
                None => "рост без базы сравнения".to_owned(),
            },
            TrendDirection::Down => match trend.change_percent {
                Some(percent) => format!("снижение на {:.0}%", percent.abs() * 100.0),
                None => "снижение без базы сравнения".to_owned(),
            },
            TrendDirection::Flat => "без заметных изменений".to_owned(),
        },
    }
}

#[must_use]
pub fn truncate_chars(value: &str, max: usize) -> String {
    let mut result: String = value.chars().take(max).collect();
    if value.chars().count() > max {
        result.push('…');
    }
    result
}

#[must_use]
pub fn journal_excerpt(content: &str) -> String {
    truncate_chars(content.trim(), 120)
}

/// `HH:MM:SS` for the running activity timer.
#[must_use]
pub fn duration_hms(seconds: u64) -> String {
    format!(
        "{:02}:{:02}:{:02}",
        seconds / 3600,
        (seconds % 3600) / 60,
        seconds % 60
    )
}

/// Lower-case weekday name used inside sentences ("лучший день: среда").
#[must_use]
pub fn weekday_name_ru(day: habits_domain::days::DayOfWeek) -> &'static str {
    use habits_domain::days::DayOfWeek as D;
    match day {
        D::Monday => "понедельник",
        D::Tuesday => "вторник",
        D::Wednesday => "среда",
        D::Thursday => "четверг",
        D::Friday => "пятница",
        D::Saturday => "суббота",
        D::Sunday => "воскресенье",
    }
}

/// Hours from minutes without trailing zeroes: `480 -> "8"`, `450 -> "7.5"`.
#[must_use]
pub fn hours_ru(minutes: u32) -> String {
    let text = format!("{:.1}", f64::from(minutes) / 60.0);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn plural_ru(value: usize, one: &str, few: &str, many: &str) -> String {
    let last_two = value % 100;
    let word = if (11..=14).contains(&last_two) {
        many
    } else {
        match value % 10 {
            1 => one,
            2..=4 => few,
            _ => many,
        }
    };
    format!("{value} {word}")
}

/// Live diary counter: "12 слов · 86 знаков".
#[must_use]
pub fn words_chars_ru(text: &str) -> String {
    let words = text.split_whitespace().count();
    let chars = text.chars().count();
    format!(
        "{} · {}",
        plural_ru(words, "слово", "слова", "слов"),
        plural_ru(chars, "знак", "знака", "знаков")
    )
}

// ---- built-in habit templates (localised) --------------------------------

/// Text of a built-in habit template in one language.
#[derive(Clone, Copy)]
pub struct TemplateText {
    pub name: &'static str,
    pub category: &'static str,
    pub unit: &'static str,
    pub description: &'static str,
}

/// Template texts indexed by the order of `habits_application::templates()`;
/// each row is `[Russian, Armenian, English]`.
const TEMPLATE_TEXTS: [[TemplateText; 3]; 8] = [
    // Вода
    [
        TemplateText {
            name: "Вода",
            category: "Здоровье",
            unit: "стаканов",
            description: "8 стаканов воды за день",
        },
        TemplateText {
            name: "Ջուր",
            category: "Առողջություն",
            unit: "բաժակ",
            description: "8 բաժակ ջուր օրվա ընթացքում",
        },
        TemplateText {
            name: "Water",
            category: "Health",
            unit: "glasses",
            description: "8 glasses of water a day",
        },
    ],
    // Чтение
    [
        TemplateText {
            name: "Чтение",
            category: "Развитие",
            unit: "стр.",
            description: "20 страниц книги",
        },
        TemplateText {
            name: "Ընթերցանություն",
            category: "Զարգացում",
            unit: "էջ",
            description: "20 էջ գիրք",
        },
        TemplateText {
            name: "Reading",
            category: "Growth",
            unit: "pages",
            description: "20 pages of a book",
        },
    ],
    // Зарядка
    [
        TemplateText {
            name: "Зарядка",
            category: "Здоровье",
            unit: "раз",
            description: "10 минут утренней зарядки",
        },
        TemplateText {
            name: "Մարզանք",
            category: "Առողջություն",
            unit: "անգամ",
            description: "10 րոպե առավոտյան մարզանք",
        },
        TemplateText {
            name: "Workout",
            category: "Health",
            unit: "time",
            description: "10 minutes of morning exercise",
        },
    ],
    // Прогулка
    [
        TemplateText {
            name: "Прогулка",
            category: "Здоровье",
            unit: "мин",
            description: "30 минут на свежем воздухе",
        },
        TemplateText {
            name: "Զբոսանք",
            category: "Առողջություն",
            unit: "րոպե",
            description: "30 րոպե մաքուր օդում",
        },
        TemplateText {
            name: "Walk",
            category: "Health",
            unit: "min",
            description: "30 minutes outdoors",
        },
    ],
    // Медитация
    [
        TemplateText {
            name: "Медитация",
            category: "Внимание",
            unit: "мин",
            description: "10 минут тишины",
        },
        TemplateText {
            name: "Մեդիտացիա",
            category: "Ուշադրություն",
            unit: "րոպե",
            description: "10 րոպե լռություն",
        },
        TemplateText {
            name: "Meditation",
            category: "Mindfulness",
            unit: "min",
            description: "10 minutes of quiet",
        },
    ],
    // Английский
    [
        TemplateText {
            name: "Английский",
            category: "Развитие",
            unit: "мин",
            description: "15 минут практики языка",
        },
        TemplateText {
            name: "Անգլերեն",
            category: "Զարգացում",
            unit: "րոպե",
            description: "15 րոպե լեզվի պրակտիկա",
        },
        TemplateText {
            name: "English",
            category: "Growth",
            unit: "min",
            description: "15 minutes of language practice",
        },
    ],
    // Без сахара
    [
        TemplateText {
            name: "Без сахара",
            category: "Здоровье",
            unit: "день",
            description: "День без добавленного сахара",
        },
        TemplateText {
            name: "Առանց շաքարի",
            category: "Առողջություն",
            unit: "օր",
            description: "Օր առանց ավելացված շաքարի",
        },
        TemplateText {
            name: "No sugar",
            category: "Health",
            unit: "day",
            description: "A day without added sugar",
        },
    ],
    // Сон до 23:00
    [
        TemplateText {
            name: "Сон до 23:00",
            category: "Здоровье",
            unit: "раз",
            description: "Лечь спать до 23:00",
        },
        TemplateText {
            name: "Քուն մինչև 23:00",
            category: "Առողջություն",
            unit: "անգամ",
            description: "Քնել մինչև 23:00",
        },
        TemplateText {
            name: "Sleep by 23:00",
            category: "Health",
            unit: "time",
            description: "Go to bed before 23:00",
        },
    ],
];

/// Returns the text of template `index` in the active interface language.
#[must_use]
pub fn template_text(index: usize) -> TemplateText {
    let language = usize::from(crate::i18n::lang_index()).min(2);
    TEMPLATE_TEXTS
        .get(index)
        .map_or(TEMPLATE_TEXTS[0][language], |variants| variants[language])
}

/// Collapses every run of whitespace (spaces, tabs, line breaks) into one
/// space and trims the ends. Used for one-line habit names typed or pasted on
/// a phone, where keyboards may commit trailing newlines.
#[must_use]
pub fn collapse_whitespace(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// True when `raw` contains a line break committed by the keyboard or IME.
/// A multi-line-capable input receives Enter as "\n" (single-line inputs turn
/// it into a trailing space), which lets the controller treat it as "submit".
#[must_use]
pub fn has_line_break(raw: &str) -> bool {
    raw.contains('\n') || raw.contains('\r')
}

// ---- configurable time & date formats (personalization) --------------------

/// Formats minutes since midnight as a clock time in the chosen 12/24h format.
#[must_use]
pub fn minutes_clock(minutes: u32, format: habits_domain::settings::TimeFormat) -> String {
    use habits_domain::settings::TimeFormat;
    let hour24 = (minutes / 60) % 24;
    let minute = minutes % 60;
    match format {
        TimeFormat::H24 => format!("{hour24:02}:{minute:02}"),
        TimeFormat::H12 => {
            let suffix = if hour24 < 12 { "AM" } else { "PM" };
            let hour12 = match hour24 % 12 {
                0 => 12,
                other => other,
            };
            format!("{hour12}:{minute:02} {suffix}")
        }
    }
}

/// Formats a wall-clock time in the chosen 12/24h format.
#[must_use]
pub fn time_hm(time: chrono::NaiveTime, format: habits_domain::settings::TimeFormat) -> String {
    use chrono::Timelike as _;
    minutes_clock(time.hour() * 60 + time.minute(), format)
}

/// Formats the local wall-clock time of a timestamp.
#[must_use]
pub fn datetime_hm(
    value: &DateTime<chrono::FixedOffset>,
    format: habits_domain::settings::TimeFormat,
) -> String {
    use chrono::Timelike as _;
    minutes_clock(value.hour() * 60 + value.minute(), format)
}

/// Formats a calendar date in the chosen numeric notation.
#[must_use]
pub fn date_with_format(date: NaiveDate, format: habits_domain::settings::DateFormat) -> String {
    use chrono::Datelike as _;
    use habits_domain::settings::DateFormat;
    let (year, month, day) = (date.year(), date.month(), date.day());
    match format {
        DateFormat::Dmy => format!("{day:02}.{month:02}.{year}"),
        DateFormat::Iso => format!("{year:04}-{month:02}-{day:02}"),
        DateFormat::Mdy => format!("{month:02}/{day:02}/{year}"),
    }
}

/// Parses `ЧЧ:ММ` (24-hour clock, also accepts `H:MM`).
pub fn parse_hhmm(text: &str) -> Result<chrono::NaiveTime, String> {
    let trimmed = text.trim();
    chrono::NaiveTime::parse_from_str(trimmed, "%H:%M")
        .or_else(|_| chrono::NaiveTime::parse_from_str(trimmed, "%H:%M:%S"))
        .map_err(|error| format!("Некорректное время «{trimmed}»: {error}"))
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;
    use habits_domain::days::DayOfWeek;
    use habits_domain::habit::HabitSchedule;

    use super::*;

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn clock_and_date_formats_follow_settings() {
        use habits_domain::settings::{DateFormat, TimeFormat};
        let late = chrono::NaiveTime::from_hms_opt(23, 30, 0).unwrap();
        assert_eq!(time_hm(late, TimeFormat::H24), "23:30");
        assert_eq!(time_hm(late, TimeFormat::H12), "11:30 PM");
        let midnight = chrono::NaiveTime::from_hms_opt(0, 5, 0).unwrap();
        assert_eq!(time_hm(midnight, TimeFormat::H12), "12:05 AM");
        let noon = chrono::NaiveTime::from_hms_opt(12, 0, 0).unwrap();
        assert_eq!(time_hm(noon, TimeFormat::H12), "12:00 PM");
        assert_eq!(minutes_clock(7 * 60 + 5, TimeFormat::H12), "7:05 AM");
        assert_eq!(minutes_clock(0, TimeFormat::H24), "00:00");
        let day = date(2026, 12, 31);
        assert_eq!(date_with_format(day, DateFormat::Dmy), "31.12.2026");
        assert_eq!(date_with_format(day, DateFormat::Iso), "2026-12-31");
        assert_eq!(date_with_format(day, DateFormat::Mdy), "12/31/2026");
        assert!(parse_hhmm("23:30").is_ok());
        assert!(parse_hhmm("7:05").is_ok());
        assert!(parse_hhmm("25:00").is_err());
        assert!(parse_hhmm("").is_err());
    }

    #[test]
    fn dates_use_russian_genitive_months() {
        assert_eq!(long_date_ru(date(2026, 2, 2)), "2 февраля 2026");
        assert_eq!(long_date_ru(date(2024, 2, 29)), "29 февраля 2024");
        assert_eq!(month_title_ru(2026, 12), "Декабрь 2026");
        assert!(weekday_date_ru(date(2026, 2, 2)).starts_with("понедельник"));
    }

    #[test]
    fn schedules_have_human_labels() {
        assert_eq!(schedule_ru(&HabitSchedule::Daily), "Каждый день");
        assert_eq!(
            schedule_ru(&HabitSchedule::weekdays([DayOfWeek::Monday, DayOfWeek::Friday]).unwrap()),
            "По дням: Пн, Пт"
        );
        assert_eq!(
            schedule_ru(&HabitSchedule::times_per_week(3).unwrap()),
            "3 раза в неделю"
        );
        assert_eq!(
            schedule_ru(&HabitSchedule::times_per_week(1).unwrap()),
            "1 раз в неделю"
        );
        assert_eq!(
            schedule_ru(&HabitSchedule::times_per_week(5).unwrap()),
            "5 раз в неделю"
        );
        assert_eq!(
            schedule_ru(&HabitSchedule::every_n_days(2, date(2026, 1, 1)).unwrap()),
            "Каждые 2 дн."
        );
    }

    #[test]
    fn targets_drop_trailing_zeroes() {
        assert_eq!(target_ru(1.0, "раз"), "1 раз");
        assert_eq!(target_ru(2.5, "км"), "2.5 км");
        assert_eq!(target_ru(10.0, ""), "10");
        assert_eq!(number_ru(7.0), "7");
        assert_eq!(number_ru(7.25), "7.2");
    }

    #[test]
    fn durations_are_readable() {
        assert_eq!(duration_ru(45), "45 мин");
        assert_eq!(duration_ru(60), "1 ч");
        assert_eq!(duration_ru(7 * 60 + 20), "7 ч 20 мин");
        assert_eq!(minutes_hhmm(7 * 60 + 5), "7:05");
    }

    #[test]
    fn streaks_and_moods_are_labelled() {
        assert_eq!(streak_ru(3, StreakUnit::Days), "3 дн.");
        assert_eq!(streak_ru(2, StreakUnit::Weeks), "2 нед.");
        assert_eq!(mood_label_ru(0), "Без оценки");
        assert_eq!(mood_label_ru(5), "Отлично");
    }

    #[test]
    fn backups_format_in_local_time_and_units() {
        let instant = Utc.with_ymd_and_hms(2026, 2, 1, 10, 0, 0).unwrap();
        assert!(backup_time(instant).contains("2026"));
        assert_eq!(bytes_ru(512), "512 Б");
        assert_eq!(bytes_ru(2048), "2 КБ");
        assert!(bytes_ru(2 * 1024 * 1024).contains("МБ"));
    }

    #[test]
    fn truncation_is_unicode_safe() {
        assert_eq!(truncate_chars("привет", 3), "при…");
        assert_eq!(truncate_chars("ok", 5), "ok");
        assert_eq!(journal_excerpt("  строка  "), "строка");
    }

    #[test]
    fn timer_hours_and_counters_are_formatted() {
        assert_eq!(duration_hms(0), "00:00:00");
        assert_eq!(duration_hms(3725), "01:02:05");
        assert_eq!(hours_ru(480), "8");
        assert_eq!(hours_ru(450), "7.5");
        assert_eq!(hours_ru(30), "0.5");
        assert_eq!(weekday_name_ru(DayOfWeek::Wednesday), "среда");
        assert_eq!(words_chars_ru(""), "0 слов · 0 знаков");
        assert_eq!(words_chars_ru("один два"), "2 слова · 8 знаков");
        assert_eq!(
            words_chars_ru("раз два три четыре пять"),
            "5 слов · 23 знака"
        );
        assert_eq!(words_chars_ru("слово"), "1 слово · 5 знаков");
    }

    #[test]
    fn trends_are_explained() {
        let trend = Trend {
            direction: TrendDirection::Up,
            current_average: 10.0,
            previous_average: 8.0,
            change: 2.0,
            change_percent: Some(0.25),
        };
        assert_eq!(trend_ru(Some(&trend)), "рост на 25%");
        assert_eq!(trend_ru(None), "мало данных для сравнения");
        let no_base = Trend {
            direction: TrendDirection::Up,
            current_average: 60.0,
            previous_average: 0.0,
            change: 60.0,
            change_percent: None,
        };
        assert_eq!(trend_ru(Some(&no_base)), "рост без базы сравнения");
        assert_eq!(expected_value(4.2857), "4.3");
        assert_eq!(expected_value(4.0), "4");
    }

    #[test]
    fn masthead_date_parts_are_split() {
        let day = date(2026, 12, 26);
        assert_eq!(day_number(day), "26");
        assert_eq!(month_genitive(day), "декабря");
        assert_eq!(weekday_name(day), "суббота");
    }

    #[test]
    fn habit_drafts_are_collapsed_to_one_line() {
        assert_eq!(collapse_whitespace("  Пить   воду \n"), "Пить воду");
        assert_eq!(
            collapse_whitespace("читать\n20\nстраниц"),
            "читать 20 страниц"
        );
        assert_eq!(collapse_whitespace("\n"), "");
        assert!(has_line_break("Вода\n"));
        assert!(has_line_break("\r"));
        assert!(!has_line_break("Пить воду"));
    }

    #[test]
    fn template_texts_are_complete_in_every_language() {
        assert_eq!(
            TEMPLATE_TEXTS.len(),
            habits_application::templates::templates().len()
        );
        for variants in &TEMPLATE_TEXTS {
            for text in variants {
                let complete = [text.name, text.category, text.unit, text.description]
                    .iter()
                    .all(|value| !value.is_empty());
                assert!(complete);
            }
        }
        assert_eq!(TEMPLATE_TEXTS[0][2].name, "Water");
        assert_eq!(TEMPLATE_TEXTS[5][1].name, "Անգլերեն");
    }
}
