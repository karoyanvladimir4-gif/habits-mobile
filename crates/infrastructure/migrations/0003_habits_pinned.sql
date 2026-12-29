-- Additive migration: pinned habits are shown first in lists.
ALTER TABLE habits ADD COLUMN pinned INTEGER NOT NULL DEFAULT 0 CHECK (pinned IN (0, 1));
