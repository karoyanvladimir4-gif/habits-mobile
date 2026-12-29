-- Additive migration (v8): planning fields, richer logs, sleep context,
-- time-entry metadata, diary context and versioned habit schedules.
--
-- Every new column has a safe default or allows NULL, so databases created by
-- any earlier version upgrade without losing a single row.

-- ---- habits ---------------------------------------------------------------
ALTER TABLE habits ADD COLUMN start_date TEXT;
ALTER TABLE habits ADD COLUMN end_date TEXT;
ALTER TABLE habits ADD COLUMN direction TEXT NOT NULL DEFAULT 'at_least'
    CHECK (direction IN ('at_least', 'at_most'));
ALTER TABLE habits ADD COLUMN motivation TEXT NOT NULL DEFAULT '';
ALTER TABLE habits ADD COLUMN cue TEXT NOT NULL DEFAULT '';
ALTER TABLE habits ADD COLUMN if_then TEXT NOT NULL DEFAULT '';
ALTER TABLE habits ADD COLUMN reminders_json TEXT NOT NULL DEFAULT '[]';
ALTER TABLE habits ADD COLUMN updated_at TEXT;
UPDATE habits SET updated_at = created_at WHERE updated_at IS NULL;

-- ---- habit entries --------------------------------------------------------
ALTER TABLE habit_entries ADD COLUMN updated_at TEXT;
ALTER TABLE habit_entries ADD COLUMN difficulty INTEGER
    CHECK (difficulty IS NULL OR difficulty BETWEEN 1 AND 3);
ALTER TABLE habit_entries ADD COLUMN skip_reason TEXT NOT NULL DEFAULT '';
ALTER TABLE habit_entries ADD COLUMN timezone_offset_minutes INTEGER;
ALTER TABLE habit_entries ADD COLUMN events_json TEXT NOT NULL DEFAULT '[]';
UPDATE habit_entries SET updated_at = logged_at WHERE updated_at IS NULL;

-- ---- sleep records --------------------------------------------------------
ALTER TABLE sleep_records ADD COLUMN latency_minutes INTEGER NOT NULL DEFAULT 0
    CHECK (latency_minutes BETWEEN 0 AND 600);
ALTER TABLE sleep_records ADD COLUMN awakenings INTEGER NOT NULL DEFAULT 0
    CHECK (awakenings BETWEEN 0 AND 50);
ALTER TABLE sleep_records ADD COLUMN awakening_minutes INTEGER NOT NULL DEFAULT 0
    CHECK (awakening_minutes BETWEEN 0 AND 1440);
ALTER TABLE sleep_records ADD COLUMN factors_json TEXT NOT NULL DEFAULT '[]';
ALTER TABLE sleep_records ADD COLUMN updated_at TEXT;
UPDATE sleep_records SET updated_at = wake_time WHERE updated_at IS NULL;

-- ---- time entries ---------------------------------------------------------
ALTER TABLE time_entries ADD COLUMN updated_at TEXT;
ALTER TABLE time_entries ADD COLUMN started_at TEXT;
ALTER TABLE time_entries ADD COLUMN ended_at TEXT;
ALTER TABLE time_entries ADD COLUMN habit_id TEXT REFERENCES habits (id) ON DELETE SET NULL;
ALTER TABLE time_entries ADD COLUMN interruption_reason TEXT NOT NULL DEFAULT '';
ALTER TABLE time_entries ADD COLUMN project TEXT NOT NULL DEFAULT '';
UPDATE time_entries SET updated_at = created_at WHERE updated_at IS NULL;

CREATE INDEX idx_time_entries_habit ON time_entries (habit_id);
CREATE INDEX idx_time_entries_started ON time_entries (started_at);

-- ---- journal entries ------------------------------------------------------
ALTER TABLE journal_entries ADD COLUMN entry_time TEXT;
ALTER TABLE journal_entries ADD COLUMN mood_tags_json TEXT NOT NULL DEFAULT '[]';

-- ---- versioned schedules --------------------------------------------------
CREATE TABLE habit_schedules (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    habit_id      TEXT NOT NULL REFERENCES habits (id) ON DELETE CASCADE,
    schedule_json TEXT NOT NULL,
    valid_from    TEXT NOT NULL,
    valid_to      TEXT
) STRICT;

INSERT INTO habit_schedules (habit_id, schedule_json, valid_from, valid_to)
    SELECT id, schedule_json, substr(created_at, 1, 10), NULL FROM habits;

CREATE INDEX idx_habit_schedules_habit ON habit_schedules (habit_id, valid_from);
