//! Report generation and export.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use habits_analytics::stats::format_minutes;
use habits_domain::days::DayOfWeek;
use habits_domain::range::DateRange;
use serde::{Deserialize, Serialize};

use crate::copy::{recommendation_message, recommendation_title};
use crate::error::{AppError, AppResult};
use crate::insights::{InsightsOverview, InsightsService};
use crate::ports::{ReportFormat, ReportWriter};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub overview: InsightsOverview,
    pub markdown: String,
    pub json: String,
    pub csv: String,
    pub html: String,
}

#[derive(Clone)]
pub struct ReportService {
    insights: InsightsService,
    writer: Arc<dyn ReportWriter>,
}

impl ReportService {
    #[must_use]
    pub fn new(insights: InsightsService, writer: Arc<dyn ReportWriter>) -> Self {
        Self { insights, writer }
    }

    pub fn build(&self, range: DateRange, week_start: DayOfWeek) -> AppResult<Report> {
        let overview = self.insights.overview(range, week_start)?;
        let markdown = render_markdown(&overview);
        let json = serde_json::to_string_pretty(&overview)
            .map_err(|error| AppError::Report(error.to_string()))?;
        let csv = render_csv(&overview);
        let html = render_html(&overview);
        Ok(Report {
            overview,
            markdown,
            json,
            csv,
            html,
        })
    }

    pub fn export(
        &self,
        range: DateRange,
        week_start: DayOfWeek,
        format: ReportFormat,
        directory: &Path,
    ) -> AppResult<PathBuf> {
        let stem = format!("habits-report-{}-{}", range.start(), range.end());
        self.export_named(range, week_start, format, directory, &stem)
    }

    /// Exports a report under an explicit file stem (the writer still
    /// sanitises it, so it cannot escape `directory`).
    pub fn export_named(
        &self,
        range: DateRange,
        week_start: DayOfWeek,
        format: ReportFormat,
        directory: &Path,
        stem: &str,
    ) -> AppResult<PathBuf> {
        let report = self.build(range, week_start)?;
        let content = match format {
            ReportFormat::Markdown => &report.markdown,
            ReportFormat::Json => &report.json,
            ReportFormat::Csv => &report.csv,
            ReportFormat::Html => &report.html,
        };
        self.writer
            .write(directory, stem, format, content)
            .map_err(|error| AppError::Report(error.to_string()))
    }
}

#[must_use]
#[allow(clippy::format_push_string)] // building a report with format! is the clearest form
pub fn render_markdown(overview: &InsightsOverview) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "# Отчёт о привычках\n\nПериод: **{} — {}**\n\n",
        overview.range.start(),
        overview.range.end()
    ));

    out.push_str("## Сводка\n\n");
    out.push_str(&format!(
        "- Продуктивность: **{}**\n",
        overview.productivity_average.map_or_else(
            || "нет данных".to_owned(),
            |value| format!("{value:.0}/100")
        )
    ));
    out.push_str(&format!(
        "- Привычки: **{} из {}** ожидаемых выполнений\n",
        overview.completed_entries,
        format_expected(overview.expected_entries)
    ));
    if let Some(average) = overview.sleep.average_duration_minutes {
        out.push_str(&format!(
            "- Сон: **{}** в среднем",
            format_minutes(average.round() as u32)
        ));
        if let Some(quality) = overview.sleep.average_quality {
            out.push_str(&format!(", качество {quality:.1}/5"));
        }
        out.push('\n');
    }
    out.push_str(&format!(
        "- Время: полезно **{}**, бесполезно **{}** из {} учтённых\n",
        format_minutes(overview.time.useful_minutes),
        format_minutes(overview.time.wasted_minutes),
        format_minutes(overview.time.total_minutes)
    ));
    out.push_str(&format!("- Дневник: **{}** дн.\n\n", overview.journal_days));

    out.push_str("## Привычки\n\n");
    if overview.habit_stats.is_empty() {
        out.push_str("_Нет активных привычек._\n\n");
    } else {
        out.push_str("| Привычка | Выполнено | Ожидалось | Серия |\n|---|---:|---:|---:|\n");
        for stat in &overview.habit_stats {
            out.push_str(&format!(
                "| {} | {} | {} | {}{} |\n",
                escape_table(&stat.habit_name),
                stat.completed,
                format_expected(stat.expected_completions),
                stat.current_streak,
                match stat.streak_unit {
                    habits_domain::streak::StreakUnit::Days => " дн.",
                    habits_domain::streak::StreakUnit::Weeks => " нед.",
                    habits_domain::streak::StreakUnit::Months => " мес.",
                }
            ));
        }
        out.push('\n');
    }

    out.push_str("## Рекомендации\n\n");
    if overview.recommendations.is_empty() {
        out.push_str("_Пока нет рекомендаций._\n");
    } else {
        for recommendation in &overview.recommendations {
            out.push_str(&format!(
                "- **{}** — {}\n",
                recommendation_title(recommendation.code),
                recommendation_message(recommendation)
            ));
        }
    }

    if let Some(correlation) = overview.sleep_productivity_correlation
        && overview.sleep_productivity_pairs
            >= u32::try_from(habits_analytics::correlation::MIN_CORRELATION_PAIRS).unwrap_or(14)
    {
        out.push_str(&format!(
            "\n_Корреляция сна и продуктивности (без компонента сна в оценке): r = {correlation:.2}, дней: {}._\n",
            overview.sleep_productivity_pairs
        ));
    }
    if let Some(correlation) = overview.mood_productivity_correlation
        && overview.mood_productivity_pairs
            >= u32::try_from(habits_analytics::correlation::MIN_CORRELATION_PAIRS).unwrap_or(14)
    {
        out.push_str(&format!(
            "\n_Корреляция настроения и продуктивности: r = {correlation:.2}, дней: {}._\n",
            overview.mood_productivity_pairs
        ));
    }
    out.push_str("\n---\n_Сгенерировано локально приложением Habits._\n");
    out
}

/// Daily metrics as CSV: one row per calendar day of the period.
///
/// The percent sign is not used, so spreadsheet apps open the file cleanly;
/// empty cells mean there was no data for that metric on that day.
#[must_use]
#[allow(clippy::format_push_string)] // building a CSV with format! is the clearest form
pub fn render_csv(overview: &InsightsOverview) -> String {
    let mut out = String::from(
        "date,productivity,completed_habits,due_habits,sleep_minutes,useful_minutes,\
         neutral_minutes,wasted_minutes,tracked_minutes,mood,has_journal\n",
    );
    for day in &overview.productivity_by_day {
        let neutral = day
            .tracked_minutes
            .saturating_sub(day.useful_minutes + day.wasted_minutes);
        let score = if day.has_data {
            format!("{:.0}", day.score)
        } else {
            String::new()
        };
        let sleep = day
            .sleep_minutes
            .map_or_else(String::new, |value| value.to_string());
        let mood = day.mood.map_or_else(String::new, |value| value.to_string());
        let optional_time = |value: u32| {
            if day.tracked_minutes > 0 {
                value.to_string()
            } else {
                String::new()
            }
        };
        out.push_str(&format!(
            "{},{score},{},{},{sleep},{},{},{},{},{mood},{}\n",
            day.date,
            day.completed_habits,
            day.due_habits,
            optional_time(day.useful_minutes),
            optional_time(neutral),
            optional_time(day.wasted_minutes),
            optional_time(day.tracked_minutes),
            u8::from(day.has_journal),
        ));
    }
    out
}

/// Self-contained offline HTML report (no external CSS/JS/fonts).
#[must_use]
#[allow(clippy::format_push_string)]
pub fn render_html(overview: &InsightsOverview) -> String {
    let mut out = String::from(
        "<!doctype html><html lang=\"ru\"><head><meta charset=\"utf-8\">\
         <title>Отчёт о привычках</title><style>\
         body{font-family:'Segoe UI',system-ui,sans-serif;background:#f5f5f7;color:#1d1d1f;margin:0;padding:32px}\
         main{max-width:820px;margin:0 auto}h1{font-size:28px;margin:0 0 4px}h2{font-size:18px;margin:24px 0 8px}\
         .muted{color:#6e6e73}.card{background:#fff;border-radius:16px;padding:20px;margin:12px 0;box-shadow:0 6px 20px rgba(0,0,0,.06)}\
         .grid{display:grid;grid-template-columns:repeat(3,1fr);gap:12px}.value{font-size:24px;font-weight:700}\
         table{width:100%;border-collapse:collapse}td,th{padding:8px 6px;border-bottom:1px solid #e8e8ed;text-align:left}\
         th{font-size:12px;color:#6e6e73}li{margin:6px 0}</style></head><body><main>",
    );
    out.push_str(&format!(
        "<h1>Отчёт о привычках</h1><p class=\"muted\">Период: {} — {}</p>",
        overview.range.start(),
        overview.range.end()
    ));
    out.push_str("<div class=\"card\"><div class=\"grid\">");
    let metric = |label: &str, value: String, hint: String| {
        format!(
            "<div><div class=\"muted\">{label}</div><div class=\"value\">{value}</div><div class=\"muted\">{hint}</div></div>"
        )
    };
    out.push_str(&metric(
        "Продуктивность",
        overview
            .productivity_average
            .map_or_else(|| "—".to_owned(), |v| format!("{v:.0}/100")),
        overview.productivity_trend.as_ref().map_or_else(
            || "мало данных".to_owned(),
            |t| match t.change_percent {
                Some(percent) => format!("{:.0}%", percent * 100.0),
                None if t.change.abs() <= f64::EPSILON => "без изменений".to_owned(),
                None => "нет базы для %".to_owned(),
            },
        ),
    ));
    out.push_str(&metric(
        "Привычки",
        format!(
            "{} из {}",
            overview.completed_entries,
            format_expected(overview.expected_entries)
        ),
        "выполнено".to_owned(),
    ));
    out.push_str(&metric(
        "Сон",
        overview.sleep.average_duration_minutes.map_or_else(
            || "—".to_owned(),
            |minutes| format_minutes(minutes.round() as u32),
        ),
        overview
            .sleep
            .average_quality
            .map_or_else(|| "качество —".to_owned(), |q| format!("качество {q:.1}/5")),
    ));
    out.push_str(&metric(
        "Полезное время",
        format_minutes(overview.time.useful_minutes),
        format!("{:.0}% учтённого", overview.time.useful_ratio() * 100.0),
    ));
    out.push_str(&metric(
        "Дневник",
        format!("{} дн.", overview.journal_days),
        "записей".to_owned(),
    ));
    out.push_str(&metric(
        "Сон и фокус",
        overview
            .sleep_productivity_correlation
            .map_or_else(|| "—".to_owned(), |r| format!("r = {r:.2}")),
        "корреляция".to_owned(),
    ));
    out.push_str("</div></div>");

    out.push_str("<h2>Привычки</h2><div class=\"card\">");
    if overview.habit_stats.is_empty() {
        out.push_str("<p class=\"muted\">Нет активных привычек.</p>");
    } else {
        out.push_str(
            "<table><tr><th>Привычка</th><th>Выполнено</th><th>Ожидалось</th><th>Серия</th></tr>",
        );
        for stat in &overview.habit_stats {
            out.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                html_escape(&stat.habit_name),
                stat.completed,
                format_expected(stat.expected_completions),
                stat.current_streak
            ));
        }
        out.push_str("</table>");
    }
    out.push_str("</div><h2>Рекомендации</h2><div class=\"card\">");
    if overview.recommendations.is_empty() {
        out.push_str("<p class=\"muted\">Пока нет рекомендаций.</p>");
    } else {
        out.push_str("<ul>");
        for recommendation in &overview.recommendations {
            out.push_str(&format!(
                "<li><b>{}</b> — {}</li>",
                html_escape(recommendation_title(recommendation.code)),
                html_escape(&recommendation_message(recommendation))
            ));
        }
        out.push_str("</ul>");
    }
    out.push_str("</div><p class=\"muted\">Сгенерировано локально приложением Habits.</p></main></body></html>");
    out
}

fn format_expected(value: f64) -> String {
    if !value.is_finite() {
        return "—".to_owned();
    }
    if (value - value.round()).abs() < 1e-9 {
        format!("{}", value.round() as i64)
    } else {
        format!("{value:.1}")
    }
}

fn html_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn escape_table(value: &str) -> String {
    value.replace('|', "\\|").replace('\n', " ")
}

#[cfg(test)]
mod tests {
    use habits_analytics::recommendations::{Recommendation, RecommendationCode};
    use habits_analytics::sleep_stats::SleepStats;
    use habits_analytics::time_distribution::TimeDistribution;
    use habits_domain::days::DayOfWeek;
    use habits_domain::range::DateRange;

    use super::*;

    fn overview() -> InsightsOverview {
        InsightsOverview {
            range: DateRange::single(chrono::NaiveDate::from_ymd_opt(2026, 2, 1).unwrap()),
            today: chrono::NaiveDate::from_ymd_opt(2026, 2, 1).unwrap(),
            active_habits: 1,
            habit_stats: Vec::new(),
            sleep: SleepStats {
                nights: 0,
                naps: 0,
                average_duration_minutes: Some(420.0),
                median_duration_minutes: None,
                average_time_in_bed_minutes: None,
                average_quality: Some(4.0),
                bedtime_mean_minutes: None,
                bedtime_stddev_minutes: None,
                wake_mean_minutes: None,
                wake_stddev_minutes: None,
                consistency_score: None,
                average_actual_duration_minutes: None,
                average_efficiency_percent: None,
                average_latency_minutes: None,
                total_awakenings: 0,
            },
            time: TimeDistribution::default(),
            productivity_average: Some(72.0),
            productivity_by_day: Vec::new(),
            productivity_trend: None,
            sleep_productivity_correlation: Some(0.42),
            mood_productivity_correlation: Some(0.31),
            best_weekday: Some(DayOfWeek::Wednesday),
            best_weekday_average: Some(78.0),
            journal_days: 3,
            recommendations: vec![Recommendation {
                code: RecommendationCode::KeepItUp,
                priority: 1,
                subject: None,
                value: Some(72.0),
            }],
            achievements: Vec::new(),
            completed_entries: 4,
            expected_entries: 6.0,
            previous_productivity_average: Some(60.0),
            previous_completed_entries: 2,
            previous_expected_entries: 5.0,
            habit_component_average: Some(70.0),
            time_component_average: Some(60.0),
            sleep_component_average: Some(80.0),
            year_activity: Vec::new(),
            best_time_of_day: None,
            missed_habits: Vec::new(),
            sleep_productivity_pairs: 14,
            mood_productivity_pairs: 14,
            sleep_correlation_confidence: String::new(),
            key_findings: Vec::new(),
        }
    }

    #[test]
    fn markdown_contains_sections_and_data() {
        let markdown = render_markdown(&overview());
        assert!(markdown.contains("# Отчёт о привычках"));
        assert!(markdown.contains("7:00"));
        assert!(markdown.contains("Хороший темп"));
        assert!(markdown.contains("r = 0.42"));
        assert!(markdown.contains("настроения и продуктивности: r = 0.31"));
        let html = render_html(&overview());
        assert!(html.starts_with("<!doctype html>"));
        assert!(html.contains("Отчёт о привычках"));
        assert!(html.contains("51") || html.contains("72"));
        assert!(html.contains("&lt;") || !html.contains("<script"));
    }

    #[test]
    fn csv_has_a_header_and_one_row_per_day() {
        use crate::insights::DailyProductivity;

        let mut data = overview();
        let first_day = chrono::NaiveDate::from_ymd_opt(2026, 2, 1).unwrap();
        data.productivity_by_day = vec![
            DailyProductivity {
                date: first_day,
                score: 72.4,
                has_data: true,
                sleep_minutes: Some(450),
                completed_habits: 2,
                due_habits: 3,
                tracked_minutes: 90,
                useful_minutes: 60,
                wasted_minutes: 20,
                mood: Some(4),
                energy: None,
                has_journal: true,
                habit_component: None,
                time_component: None,
                sleep_component: None,
            },
            DailyProductivity {
                date: chrono::NaiveDate::from_ymd_opt(2026, 2, 2).unwrap(),
                score: 0.0,
                has_data: false,
                sleep_minutes: None,
                completed_habits: 0,
                due_habits: 0,
                tracked_minutes: 0,
                useful_minutes: 0,
                wasted_minutes: 0,
                mood: None,
                energy: None,
                has_journal: false,
                habit_component: None,
                time_component: None,
                sleep_component: None,
            },
        ];
        let csv = render_csv(&data);
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines.len(), 3);
        assert!(lines[0].starts_with("date,productivity,completed_habits"));
        assert_eq!(lines[1], "2026-02-01,72,2,3,450,60,10,20,90,4,1");
        assert_eq!(lines[2], "2026-02-02,,0,0,,,,,,,0");
    }

    #[test]
    fn table_cells_escape_pipes() {
        assert_eq!(escape_table("a|b\nc"), "a\\|b c");
    }

    #[test]
    fn export_writes_both_formats_through_the_port() {
        use std::sync::{Arc, Mutex};

        use habits_domain::days::DayOfWeek;
        use habits_domain::ports::Clock;
        use habits_domain::range::DateRange;

        use crate::insights::InsightsService;
        use crate::repositories::ReadRepositories;
        use crate::test_support::{
            FakeHabitEntryRepository, FakeHabitRepository, FakeJournalRepository,
            FakeSleepRepository, FakeTimeEntryRepository, fake_clock,
        };

        #[derive(Clone, Default)]
        struct FakeWriter {
            files: Arc<Mutex<Vec<(PathBuf, String)>>>,
        }

        impl ReportWriter for FakeWriter {
            fn write(
                &self,
                directory: &Path,
                file_stem: &str,
                format: ReportFormat,
                content: &str,
            ) -> Result<PathBuf, std::io::Error> {
                let path = directory.join(format!("{file_stem}.{}", format.extension()));
                self.files
                    .lock()
                    .unwrap()
                    .push((path.clone(), content.to_owned()));
                Ok(path)
            }
        }

        let reads = ReadRepositories::new(
            Arc::new(FakeHabitRepository::default()),
            Arc::new(FakeHabitEntryRepository::default()),
            Arc::new(FakeSleepRepository::default()),
            Arc::new(FakeTimeEntryRepository::default()),
            Arc::new(FakeJournalRepository::default()),
        );
        let clock: Arc<dyn Clock> = fake_clock(
            chrono::Utc::now(),
            chrono::NaiveDate::from_ymd_opt(2026, 2, 1).unwrap(),
        );
        let writer = FakeWriter::default();
        let service =
            ReportService::new(InsightsService::new(reads, clock), Arc::new(writer.clone()));
        let range = DateRange::single(chrono::NaiveDate::from_ymd_opt(2026, 2, 1).unwrap());

        let markdown_path = service
            .export(
                range,
                DayOfWeek::Monday,
                ReportFormat::Markdown,
                Path::new("out"),
            )
            .unwrap();
        let json_path = service
            .export(
                range,
                DayOfWeek::Monday,
                ReportFormat::Json,
                Path::new("out"),
            )
            .unwrap();
        assert!(markdown_path.ends_with("habits-report-2026-02-01-2026-02-01.md"));
        assert!(json_path.ends_with("habits-report-2026-02-01-2026-02-01.json"));

        let files = writer.files.lock().unwrap();
        assert_eq!(files.len(), 2);
        assert!(files[0].1.contains("# Отчёт о привычках"));
        assert!(files[1].1.contains("\"range\""));
    }

    #[test]
    fn csv_keeps_time_columns_empty_when_only_habits_have_data() {
        use crate::insights::DailyProductivity;

        let mut data = overview();
        data.productivity_by_day = vec![DailyProductivity {
            date: chrono::NaiveDate::from_ymd_opt(2026, 2, 1).unwrap(),
            score: 100.0,
            has_data: true,
            sleep_minutes: None,
            completed_habits: 1,
            due_habits: 1,
            tracked_minutes: 0,
            useful_minutes: 0,
            wasted_minutes: 0,
            mood: None,
            energy: None,
            has_journal: false,
            habit_component: Some(100.0),
            time_component: None,
            sleep_component: None,
        }];
        let csv = render_csv(&data);
        let row = csv.lines().nth(1).unwrap();
        assert_eq!(row, "2026-02-01,100,1,1,,,,,,,0");
    }

    #[test]
    fn html_does_not_show_zero_percent_without_a_baseline() {
        let mut data = overview();
        data.productivity_trend = habits_analytics::trend::compare_periods(&[60.0], &[0.0]);
        let html = render_html(&data);
        assert!(html.contains("нет базы для %"));
        assert!(!html.contains(">0%<"));
    }

    #[test]
    fn markdown_skips_correlations_below_minimum_pairs() {
        let mut data = overview();
        data.sleep_productivity_pairs = 3;
        data.mood_productivity_pairs = 3;
        let markdown = render_markdown(&data);
        assert!(!markdown.contains("Корреляция сна"));
        assert!(!markdown.contains("Корреляция настроения"));
    }
}
