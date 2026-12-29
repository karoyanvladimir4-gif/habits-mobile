//! Crash-safe draft of an unsaved new-habit form.
//!
//! While the "New habit" editor is open, the controller writes the current
//! field values to `<data dir>/habit-draft.json` at most once per second when
//! something changed. Cancelling or crashing keeps the draft; saving the habit
//! (or pressing "Сбросить") removes it. Corrupt or oversized draft files are
//! ignored and never block opening the form.

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub(super) const DRAFT_FILE: &str = "habit-draft.json";
/// A draft is a few kilobytes at most; anything bigger is not ours.
const MAX_DRAFT_BYTES: u64 = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct HabitDraft {
    pub name: String,
    pub target: String,
    pub unit: String,
    pub category: String,
    pub description: String,
    pub reminder: String,
    pub pause: String,
    pub goal: String,
    pub challenge: String,
    pub min: String,
    pub stretch: String,
    pub goal_deadline: String,
    pub subtasks: String,
    pub month_days: String,
    pub number: String,
    pub color: i32,
    /// Icon id (`0` = colour dot).
    pub icon: i32,
    /// Tracking type preset: 0 tick, 1 quantity, 2 minutes.
    pub kind: i32,
    pub schedule: i32,
    pub routine: i32,
    pub negative: bool,
    pub days: [bool; 7],
    pub weekday_targets: [String; 7],
    pub next_habit: String,
}

impl Default for HabitDraft {
    fn default() -> Self {
        Self {
            name: String::new(),
            target: "1".to_owned(),
            unit: "раз".to_owned(),
            category: String::new(),
            description: String::new(),
            reminder: String::new(),
            pause: String::new(),
            goal: String::new(),
            challenge: String::new(),
            min: String::new(),
            stretch: String::new(),
            goal_deadline: String::new(),
            subtasks: String::new(),
            month_days: String::new(),
            number: String::new(),
            color: 0,
            icon: 0,
            kind: 0,
            schedule: 0,
            routine: 0,
            negative: false,
            days: [false; 7],
            weekday_targets: std::array::from_fn(|_| String::new()),
            next_habit: String::new(),
        }
    }
}

impl HabitDraft {
    /// Whether the form contains anything worth restoring. A pristine form
    /// (only defaults) is not a draft.
    #[must_use]
    pub(super) fn is_meaningful(&self) -> bool {
        let defaults = Self::default();
        self != &defaults
    }

    pub(super) fn path_in(data_dir: &Path) -> PathBuf {
        data_dir.join(DRAFT_FILE)
    }

    /// Loads a draft, ignoring missing, corrupt or oversized files.
    pub(super) fn load(path: &Path) -> Option<Self> {
        let metadata = fs::metadata(path).ok()?;
        if metadata.len() > MAX_DRAFT_BYTES {
            return None;
        }
        let text = fs::read_to_string(path).ok()?;
        serde_json::from_str(&text).ok()
    }

    /// Saves the draft atomically (temporary sibling + rename) so a crash
    /// mid-write cannot leave a half-written JSON file.
    pub(super) fn save(&self, path: &Path) -> std::io::Result<()> {
        let json = serde_json::to_vec(self).map_err(std::io::Error::other)?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let temp = path.with_extension("json.tmp");
        {
            let mut file = fs::File::create(&temp)?;
            file.write_all(&json)?;
            file.flush()?;
        }
        if fs::rename(&temp, path).is_err() {
            let _ = fs::remove_file(path);
            fs::rename(&temp, path)?;
        }
        Ok(())
    }

    pub(super) fn clear(path: &Path) {
        let _ = fs::remove_file(path);
    }
}

/// A draft saved by an older build may miss newer fields; `#[serde(default)]`
/// fills them with the form defaults. A truncated/garbage file returns `None`.
pub(super) fn load_or_default(path: &Path) -> Option<HabitDraft> {
    HabitDraft::load(path).filter(HabitDraft::is_meaningful)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_not_meaningful_and_changes_are() {
        let mut draft = HabitDraft::default();
        assert!(!draft.is_meaningful());
        draft.name = "Чтение".to_owned();
        assert!(draft.is_meaningful());
        let mut other = HabitDraft::default();
        other.weekday_targets[5] = "5".to_owned();
        assert!(other.is_meaningful());
        let negative = HabitDraft {
            negative: true,
            ..HabitDraft::default()
        };
        assert!(negative.is_meaningful());
    }

    #[test]
    fn save_load_and_clear_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = HabitDraft::path_in(dir.path());
        let mut draft = HabitDraft {
            name: "Бег".to_owned(),
            color: 4,
            next_habit: "00000000-0000-0000-0000-000000000000".to_owned(),
            ..HabitDraft::default()
        };
        draft.days[0] = true;
        draft.weekday_targets[2] = "3.5".to_owned();
        draft.save(&path).unwrap();
        assert_eq!(HabitDraft::load(&path).unwrap(), draft);
        HabitDraft::clear(&path);
        assert!(HabitDraft::load(&path).is_none());
        // Clearing a missing file is fine.
        HabitDraft::clear(&path);
    }

    #[test]
    fn corrupt_and_oversized_drafts_are_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let path = HabitDraft::path_in(dir.path());
        fs::write(&path, b"{not json").unwrap();
        assert!(HabitDraft::load(&path).is_none());
        assert!(load_or_default(&path).is_none());
        fs::write(&path, vec![b'x'; (MAX_DRAFT_BYTES as usize) + 1]).unwrap();
        assert!(HabitDraft::load(&path).is_none());
    }

    #[test]
    fn partial_legacy_draft_uses_defaults_for_missing_fields() {
        let dir = tempfile::tempdir().unwrap();
        let path = HabitDraft::path_in(dir.path());
        fs::write(&path, r#"{"name":"Вода","target":"8"}"#).unwrap();
        let draft = load_or_default(&path).unwrap();
        assert_eq!(draft.name, "Вода");
        assert_eq!(draft.target, "8");
        assert_eq!(draft.unit, "раз");
        assert_eq!(draft.schedule, 0);
    }

    #[test]
    fn leftover_temp_file_does_not_affect_load() {
        let dir = tempfile::tempdir().unwrap();
        let path = HabitDraft::path_in(dir.path());
        fs::write(path.with_extension("json.tmp"), b"partial").unwrap();
        assert!(HabitDraft::load(&path).is_none());
    }
}
