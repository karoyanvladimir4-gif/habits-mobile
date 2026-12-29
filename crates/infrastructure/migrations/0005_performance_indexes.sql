-- Performance indexes for the hottest read paths (additive, v5).
-- Today/insights ask for completed entries per day and per habit; sleep
-- statistics group nights by date and kind; the diary list shows pinned
-- pages first.
CREATE INDEX IF NOT EXISTS idx_habit_entries_date_completed
    ON habit_entries (entry_date, completed);
CREATE INDEX IF NOT EXISTS idx_habit_entries_habit_completed
    ON habit_entries (habit_id, completed);
CREATE INDEX IF NOT EXISTS idx_sleep_records_date_kind
    ON sleep_records (sleep_date, kind);
CREATE INDEX IF NOT EXISTS idx_journal_entries_pinned_date
    ON journal_entries (pinned, entry_date);
