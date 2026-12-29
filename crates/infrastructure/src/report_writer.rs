use std::fs;
use std::path::{Path, PathBuf};

use habits_application::ports::{ReportFormat, ReportWriter};

/// Writes reports into a directory chosen by the user.
#[derive(Debug, Clone, Copy, Default)]
pub struct FileReportWriter;

impl ReportWriter for FileReportWriter {
    fn write(
        &self,
        directory: &Path,
        file_stem: &str,
        format: ReportFormat,
        content: &str,
    ) -> Result<PathBuf, std::io::Error> {
        fs::create_dir_all(directory)?;
        let stem = sanitize_stem(file_stem);
        let path = directory.join(format!("{stem}.{}", format.extension()));
        fs::write(&path, content)?;
        Ok(path)
    }
}

/// Keeps a file name local: no separators, no parent-directory tricks.
fn sanitize_stem(value: &str) -> String {
    let sanitized: String = value
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '-' | '_') {
                c
            } else {
                '-'
            }
        })
        .take(80)
        .collect();
    let sanitized = sanitized.trim_matches('-');
    if sanitized.is_empty() {
        "report".to_owned()
    } else {
        sanitized.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::*;

    #[test]
    fn writes_markdown_into_a_new_directory() {
        let dir = tempdir().unwrap();
        let target = dir.path().join("nested/reports");
        let writer = FileReportWriter;
        let path = writer
            .write(
                &target,
                "weekly 2026-02",
                ReportFormat::Markdown,
                "# Report",
            )
            .unwrap();
        assert_eq!(path.file_name().unwrap(), "weekly-2026-02.md");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "# Report");
    }

    #[test]
    fn sanitises_path_traversal_attempts() {
        assert_eq!(sanitize_stem("../../evil"), "evil");
        assert_eq!(sanitize_stem("..."), "report");
        assert_eq!(sanitize_stem(""), "report");
        assert!(!sanitize_stem("a/b\\c").contains(['/', '\\']));
    }
}
