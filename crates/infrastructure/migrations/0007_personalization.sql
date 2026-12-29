-- Additive migration (v7): habit icons and multiple sleep periods per day.
-- Existing sleep records keep every column and become period 0 (slot 0); the
-- table is rebuilt only to widen the unique key from (date, kind) to
-- (date, kind, slot), so no data is dropped.

ALTER TABLE habits ADD COLUMN icon INTEGER NOT NULL DEFAULT 0 CHECK (icon >= 0);

CREATE TABLE sleep_records_v7 (
    id         TEXT PRIMARY KEY NOT NULL,
    sleep_date TEXT NOT NULL,
    kind       TEXT NOT NULL CHECK (kind IN ('night', 'nap')),
    bedtime    TEXT NOT NULL,
    wake_time  TEXT NOT NULL,
    quality    INTEGER NOT NULL CHECK (quality BETWEEN 1 AND 5),
    note       TEXT NOT NULL DEFAULT '',
    slot       INTEGER NOT NULL DEFAULT 0 CHECK (slot >= 0),
    UNIQUE (sleep_date, kind, slot)
) STRICT;

INSERT INTO sleep_records_v7 (id, sleep_date, kind, bedtime, wake_time, quality, note, slot)
    SELECT id, sleep_date, kind, bedtime, wake_time, quality, note, 0 FROM sleep_records;

DROP TABLE sleep_records;
ALTER TABLE sleep_records_v7 RENAME TO sleep_records;

CREATE INDEX idx_sleep_records_date ON sleep_records (sleep_date);
CREATE INDEX idx_sleep_records_date_kind ON sleep_records (sleep_date, kind);
