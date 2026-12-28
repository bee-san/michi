-- Migration 3: what other apps recorded, one row for each line, page, episode
-- or card. docs/INGEST.md says how entries are made from it.
--
-- An app can send a few new lines at a time. Which session they belong to, and
-- how long each was read, depends on the lines around them, so Michi has to
-- remember those. It keeps times and counts, never the text.
--   id             the app's own, with its kind in front: 'line:…'.
--   device_id      the device that sent it last. A file only replaces rows
--                  from the device that sends it.
--   work           which game, book, episode or site it is from: app_works.id.
--   at_us          when, in Unix microseconds, as exact as the apps are.
--   length_us      from its start to its end. counted_us is the part of that
--                  the app counts, which leaves out pauses.
--   sitting        lines with different ones are never in one session.
--   utc_offset_min where they were, if the app says so.
CREATE TABLE app_records (
    source         TEXT NOT NULL REFERENCES ingest_sources(name),
    id             TEXT NOT NULL CHECK (id <> ''),
    kind           TEXT NOT NULL CHECK (kind IN ('line', 'page', 'episode', 'card', 'break', 'subtitles')),
    device_id      TEXT REFERENCES devices(id),
    work           TEXT NOT NULL,
    at_us          INTEGER NOT NULL,
    length_us      INTEGER NOT NULL CHECK (length_us >= 0),
    counted_us     INTEGER NOT NULL CHECK (counted_us >= 0),
    chars          INTEGER NOT NULL CHECK (chars >= 0),
    lines          INTEGER NOT NULL CHECK (lines >= 0),
    cards          INTEGER NOT NULL CHECK (cards >= 0),
    sitting        TEXT,
    utc_offset_min INTEGER,
    UNIQUE (source, id)
) STRICT;
CREATE INDEX app_records_by_time ON app_records (source, at_us);

-- The titles of games, books and shows. `kind` is what the app knows besides:
-- GSM's type, Gromit's mode, the number of the episode in Telly.
CREATE TABLE app_works (
    source TEXT NOT NULL REFERENCES ingest_sources(name),
    id     TEXT NOT NULL,
    title  TEXT NOT NULL,
    kind   TEXT NOT NULL,
    PRIMARY KEY (source, id)
) STRICT;

-- Days on which Anki's collection has reviews, also if they are all in decks
-- that don't count. Tidepool's copy of Anki's time is hidden on them.
CREATE TABLE anki_read_days (
    day TEXT PRIMARY KEY CHECK (day GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]')
) STRICT;
