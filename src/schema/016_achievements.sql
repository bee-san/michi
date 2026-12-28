-- Achievements that were earned (docs/GOALS.md). Nothing from before changes.
-- Which ones there are is in src/achievements.rs, and not here.

--   key       names it, such as hours:1000.
--   day       the day it was reached, also for imported history. It can only
--             move to an earlier day.
--   title     the ID of the title that earned it, if one did. Not a reference,
--             because most titles have no row of their own.
--   noted_at  when Michi found it.
--   seen_at   when a page showed it, or the same as noted_at if it was no news.
CREATE TABLE achievements (
    key      TEXT PRIMARY KEY,
    day      TEXT NOT NULL CHECK (day GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    title    TEXT,
    noted_at TEXT NOT NULL,
    seen_at  TEXT
) STRICT, WITHOUT ROWID;
