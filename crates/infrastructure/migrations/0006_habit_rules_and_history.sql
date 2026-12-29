-- Additive migration (v6): advanced habit rules and a change log.
-- Existing habits keep their data and get safe defaults: no minimum/stretch
-- level, no deadline, manual order 0, positive habit, no routine/subtasks,
-- and the base target on every weekday.

ALTER TABLE habits ADD COLUMN min_amount REAL;
ALTER TABLE habits ADD COLUMN stretch_amount REAL;
ALTER TABLE habits ADD COLUMN goal_deadline TEXT;
ALTER TABLE habits ADD COLUMN sort_order INTEGER NOT NULL DEFAULT 0;
ALTER TABLE habits ADD COLUMN negative INTEGER NOT NULL DEFAULT 0 CHECK (negative IN (0, 1));
ALTER TABLE habits ADD COLUMN routine TEXT NOT NULL DEFAULT '';
ALTER TABLE habits ADD COLUMN subtasks_json TEXT NOT NULL DEFAULT '[]';
ALTER TABLE habits ADD COLUMN next_habit_id TEXT;
ALTER TABLE habits ADD COLUMN weekday_targets_json TEXT NOT NULL DEFAULT '{}';

CREATE TABLE habit_history (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    habit_id   TEXT NOT NULL REFERENCES habits (id) ON DELETE CASCADE,
    changed_at TEXT NOT NULL,
    field      TEXT NOT NULL,
    old_value  TEXT NOT NULL DEFAULT '',
    new_value  TEXT NOT NULL DEFAULT ''
) STRICT;

CREATE INDEX idx_habit_history_habit
    ON habit_history (habit_id, changed_at DESC);
CREATE INDEX idx_habits_sort_order
    ON habits (archived_at, pinned, sort_order);
