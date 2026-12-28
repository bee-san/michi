-- Goals with an end, and rest days. docs/GOALS.md has the rules. Nothing from
-- before changes: without a row in here, every number is what it was.

-- A goal with an end. How far it is comes from the log each time.
--   target      minutes, characters, cards or words, as kind says. NULL for a
--               title: how long that is, its own page knows.
--   title       the ID of the title to finish. Not a reference, because most
--               titles have no row of their own.
--   from_day    the first day that counts.
--   to_day      the last day that counts.
--   reached_on  only for known words, whose number can go down again.
CREATE TABLE plans (
    id          TEXT PRIMARY KEY,
    kind        TEXT NOT NULL CHECK (kind IN ('minutes', 'characters', 'cards', 'known_words', 'title')),
    target      INTEGER CHECK (target > 0),
    activity_id TEXT REFERENCES activities (id),
    title       TEXT,
    from_day    TEXT NOT NULL CHECK (from_day GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    to_day      TEXT NOT NULL CHECK (to_day GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    created_at  TEXT NOT NULL,
    reached_on  TEXT,
    CHECK (from_day <= to_day),
    CHECK ((kind = 'title') = (title IS NOT NULL)),
    CHECK ((kind = 'title') = (target IS NULL)),
    CHECK (activity_id IS NULL OR kind = 'minutes')
) STRICT;

-- Days they chose to rest, such as those of a long flight. They don't end a
-- streak. The note is theirs, or empty.
CREATE TABLE rest_days (
    day  TEXT PRIMARY KEY CHECK (day GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    note TEXT NOT NULL
) STRICT, WITHOUT ROWID;
