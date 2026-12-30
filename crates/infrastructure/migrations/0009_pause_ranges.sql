-- Additive migration (v9): explicit pause start dates so setting a pause
-- never rewrites earlier habit history. Legacy paused habits get a best-effort
-- start from their last update day (bounded by paused_until).
ALTER TABLE habits ADD COLUMN paused_from TEXT;
UPDATE habits
SET paused_from = CASE
    WHEN paused_until IS NOT NULL THEN
        min(
            COALESCE(substr(updated_at, 1, 10), substr(created_at, 1, 10), paused_until),
            paused_until
        )
    ELSE NULL
END;
