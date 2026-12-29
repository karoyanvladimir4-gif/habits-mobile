-- Initial schema. STRICT tables plus CHECK constraints keep invalid rows out
-- even if a bug bypasses the domain layer.

CREATE TABLE habits (
    id            TEXT PRIMARY KEY NOT NULL,
    name          TEXT NOT NULL,
    description   TEXT NOT NULL DEFAULT '',
    category      TEXT NOT NULL DEFAULT '',
    schedule_json TEXT NOT NULL,
    target        REAL NOT NULL CHECK (target > 0),
    unit          TEXT NOT NULL DEFAULT 'раз',
    color         TEXT NOT NULL DEFAULT '#5B8C6E',
    reminder_time TEXT,
    created_at    TEXT NOT NULL,
    archived_at   TEXT
) STRICT;

CREATE INDEX idx_habits_archived ON habits (archived_at);

-- Habit history is protected: deleting a habit is not possible while entries
-- exist. Habits are archived instead.
CREATE TABLE habit_entries (
    id              TEXT PRIMARY KEY NOT NULL,
    habit_id        TEXT NOT NULL REFERENCES habits (id) ON DELETE RESTRICT,
    entry_date      TEXT NOT NULL,
    amount          REAL NOT NULL CHECK (amount >= 0),
    target_snapshot REAL NOT NULL CHECK (target_snapshot > 0),
    completed       INTEGER NOT NULL CHECK (completed IN (0, 1)),
    note            TEXT NOT NULL DEFAULT '',
    logged_at       TEXT NOT NULL,
    UNIQUE (habit_id, entry_date)
) STRICT;

CREATE INDEX idx_habit_entries_date ON habit_entries (entry_date);

CREATE TABLE sleep_records (
    id         TEXT PRIMARY KEY NOT NULL,
    sleep_date TEXT NOT NULL,
    kind       TEXT NOT NULL CHECK (kind IN ('night', 'nap')),
    bedtime    TEXT NOT NULL,
    wake_time  TEXT NOT NULL,
    quality    INTEGER NOT NULL CHECK (quality BETWEEN 1 AND 5),
    note       TEXT NOT NULL DEFAULT '',
    UNIQUE (sleep_date, kind)
) STRICT;

CREATE INDEX idx_sleep_records_date ON sleep_records (sleep_date);

CREATE TABLE time_entries (
    id         TEXT PRIMARY KEY NOT NULL,
    entry_date TEXT NOT NULL,
    category   TEXT NOT NULL CHECK (category IN ('useful', 'neutral', 'wasted')),
    activity   TEXT NOT NULL CHECK (length(trim(activity)) > 0),
    minutes    INTEGER NOT NULL CHECK (minutes BETWEEN 1 AND 1440),
    note       TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL
) STRICT;

CREATE INDEX idx_time_entries_date ON time_entries (entry_date);
CREATE INDEX idx_time_entries_date_category ON time_entries (entry_date, category);

CREATE TABLE journal_entries (
    id         TEXT PRIMARY KEY NOT NULL,
    entry_date TEXT NOT NULL UNIQUE,
    title      TEXT NOT NULL DEFAULT '',
    content    TEXT NOT NULL,
    mood       INTEGER CHECK (mood BETWEEN 1 AND 5),
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
) STRICT;

CREATE INDEX idx_journal_entries_date ON journal_entries (entry_date);

CREATE TABLE settings (
    key   TEXT PRIMARY KEY NOT NULL,
    value TEXT NOT NULL
) STRICT;
