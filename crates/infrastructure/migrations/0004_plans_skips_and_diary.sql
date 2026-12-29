-- Additive migration: habit pause/goals/challenge, skipped days and diary extras.
ALTER TABLE habits ADD COLUMN paused_until TEXT;
ALTER TABLE habits ADD COLUMN goal_total REAL;
ALTER TABLE habits ADD COLUMN challenge_days INTEGER;

ALTER TABLE habit_entries ADD COLUMN skipped INTEGER NOT NULL DEFAULT 0 CHECK (skipped IN (0, 1));

ALTER TABLE journal_entries ADD COLUMN energy INTEGER CHECK (energy IS NULL OR energy BETWEEN 1 AND 5);
ALTER TABLE journal_entries ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0 CHECK (pinned IN (0, 1));
