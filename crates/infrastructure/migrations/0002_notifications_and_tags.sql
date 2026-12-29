-- Additive migration: existing rows keep all their data.
-- Journal tags are stored as a JSON array; the default keeps old rows valid.
ALTER TABLE journal_entries ADD COLUMN tags TEXT NOT NULL DEFAULT '[]';

CREATE TABLE notifications (
    id         TEXT PRIMARY KEY NOT NULL,
    due_at     TEXT NOT NULL,
    kind       TEXT NOT NULL,
    title      TEXT NOT NULL,
    body       TEXT NOT NULL DEFAULT '',
    dedupe_key TEXT NOT NULL UNIQUE,
    shown_at   TEXT
) STRICT;

-- Pending notifications are few; a partial index keeps the queue cheap.
CREATE INDEX idx_notifications_pending ON notifications (due_at) WHERE shown_at IS NULL;
