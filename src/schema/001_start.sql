-- Migration 1: every table Michi starts with. docs/SCHEMA.md explains them.
--
-- Instants are UTC text with milliseconds and a Z ('2026-12-18T13:05:00.000Z'),
-- so comparing text compares times. Days are local days ('2026-12-18') that
-- start at the rollover hour. IDs are UUIDv7. The GLOB checks keep a source
-- that writes times some other way from breaking every range query.

-- Single values. `rollover_hour` is the local hour a day starts at, `name` is
-- what the site calls itself. A key that is missing means its default.
CREATE TABLE settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
) STRICT;
INSERT INTO settings (key, value) VALUES ('rollover_hour', '4'), ('name', 'Michi');

-- Which time zone they were in, from when (UTC). The first row also covers all
-- time before it. Used for sources that don't carry an offset of their own.
CREATE TABLE zones (
    effective_from TEXT PRIMARY KEY
                   CHECK (effective_from GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9].[0-9][0-9][0-9]Z'),
    tz             TEXT NOT NULL
) STRICT;
INSERT INTO zones (effective_from, tz) VALUES ('1970-01-01T00:00:00.000Z', 'Europe/London');

-- What Japanese time is spent on. `colour` is a chart palette slot. `builtin`
-- marks the six that sources point at, so they can be renamed freely.
CREATE TABLE activities (
    id       TEXT PRIMARY KEY,
    name     TEXT NOT NULL COLLATE NOCASE UNIQUE CHECK (name <> ''),
    colour   INTEGER NOT NULL CHECK (colour BETWEEN 0 AND 7),
    builtin  TEXT UNIQUE,
    position INTEGER NOT NULL,
    archived INTEGER NOT NULL DEFAULT 0 CHECK (archived IN (0, 1))
) STRICT;

-- Devices that may call the API. Only the SHA-256 of a token is kept. A
-- revoked device stays, so its entries still say where they came from.
CREATE TABLE devices (
    id           TEXT PRIMARY KEY,
    name         TEXT NOT NULL COLLATE NOCASE CHECK (name <> ''),
    token_hash   TEXT NOT NULL UNIQUE CHECK (length(token_hash) = 64),
    created_at   TEXT NOT NULL,
    last_seen_at TEXT,
    revoked_at   TEXT
) STRICT;
CREATE UNIQUE INDEX devices_by_name ON devices (name) WHERE revoked_at IS NULL;

-- The one log of Japanese time, from every source.
--   end_at, seconds  NULL only while a timer runs. `seconds` is the time that
--                    counts, which is less than the length when a source
--                    leaves out time away.
--   source           what made the data. `via` is the app that passed it on
--                    ('tidepool'), or NULL when it came directly.
--   device_id        the device whose token sent it.
--   detail           anything else the source knows, as a JSON object.
--   edited           1 once they have changed it. Reading the source again must
--                    then leave it alone.
--   hidden           0 counts; 1 is a copy of time that is already counted;
--                    2 was deleted by them and must not come back.
--   source_key       the source's own name for the row, so reading it twice
--                    adds nothing.
CREATE TABLE entries (
    id             TEXT PRIMARY KEY,
    activity_id    TEXT NOT NULL REFERENCES activities(id),
    title          TEXT NOT NULL DEFAULT '',
    start_at       TEXT NOT NULL
                   CHECK (start_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9].[0-9][0-9][0-9]Z'),
    end_at         TEXT
                   CHECK (end_at GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9].[0-9][0-9][0-9]Z'),
    utc_offset_min INTEGER NOT NULL CHECK (utc_offset_min BETWEEN -720 AND 840),
    seconds        REAL CHECK (seconds >= 0),
    chars          INTEGER NOT NULL DEFAULT 0 CHECK (chars >= 0),
    lines          INTEGER NOT NULL DEFAULT 0 CHECK (lines >= 0),
    cards_mined    INTEGER NOT NULL DEFAULT 0 CHECK (cards_mined >= 0),
    source         TEXT NOT NULL
                   CHECK (source IN ('auto', 'anki', 'gsm', 'telly', 'lfg', 'gromit', 'toggl', 'added', 'timer')),
    via            TEXT,
    device_id      TEXT REFERENCES devices(id),
    detail         TEXT CHECK (detail IS NULL OR json_type(detail) = 'object'),
    edited         INTEGER NOT NULL DEFAULT 0 CHECK (edited IN (0, 1)),
    hidden         INTEGER NOT NULL DEFAULT 0 CHECK (hidden IN (0, 1, 2)),
    source_key     TEXT UNIQUE,
    updated_at     TEXT NOT NULL,
    CHECK (end_at >= start_at),
    CHECK ((end_at IS NULL) = (seconds IS NULL)),
    CHECK (end_at IS NOT NULL OR source = 'timer')
) STRICT;
CREATE INDEX entries_by_start ON entries (start_at);
CREATE INDEX entries_by_activity ON entries (activity_id, start_at);
-- One timer at a time.
CREATE UNIQUE INDEX entries_one_timer ON entries (source) WHERE end_at IS NULL AND hidden = 0;

-- Goals and the days they applied, so a new goal never changes the past.
-- `effective_from` is the first day, `effective_to` the first day it no
-- longer applies (NULL: still does). `target` is in minutes, days, cards or
-- characters, as `kind` says. No activity means all Japanese.
CREATE TABLE goals (
    id             TEXT PRIMARY KEY,
    kind           TEXT NOT NULL
                   CHECK (kind IN ('daily_minutes', 'weekly_minutes', 'weekly_days', 'daily_cards', 'daily_characters')),
    activity_id    TEXT REFERENCES activities(id),
    target         INTEGER NOT NULL CHECK (target > 0),
    effective_from TEXT NOT NULL CHECK (effective_from GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    effective_to   TEXT CHECK (effective_to GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    created_at     TEXT NOT NULL,
    CHECK (effective_to > effective_from),
    CHECK (kind <> 'weekly_days' OR target <= 7),
    CHECK (activity_id IS NULL OR kind IN ('daily_minutes', 'weekly_minutes'))
) STRICT;
CREATE UNIQUE INDEX goals_by_start ON goals (kind, coalesce(activity_id, ''), effective_from);
CREATE UNIQUE INDEX goals_one_current ON goals (kind, coalesce(activity_id, '')) WHERE effective_to IS NULL;

-- One row per day with Anki reviews, worked out from Anki's review history.
-- `retention` is the share answered right, 0 to 1. `known_cards` is how many
-- cards were known at the end of the day.
CREATE TABLE anki_days (
    day         TEXT PRIMARY KEY CHECK (day GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    reviews     INTEGER NOT NULL,
    cards       INTEGER NOT NULL,
    seconds     REAL NOT NULL,
    retention   REAL CHECK (retention BETWEEN 0 AND 1),
    new_cards   INTEGER NOT NULL,
    known_cards INTEGER NOT NULL,
    updated_at  TEXT NOT NULL
) STRICT;

-- How many more (or fewer) cards were known after a day than before it.
CREATE TABLE anki_known (
    day TEXT PRIMARY KEY CHECK (day GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    net INTEGER NOT NULL
) STRICT;

-- Characters read that have no time of their own, such as YouTube and Netflix
-- subtitles, per day and source. Added to the characters of `entries`.
CREATE TABLE day_chars (
    day    TEXT NOT NULL CHECK (day GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    source TEXT NOT NULL,
    chars  INTEGER NOT NULL CHECK (chars >= 0),
    lines  INTEGER NOT NULL CHECK (lines >= 0),
    PRIMARY KEY (day, source)
) STRICT;

-- The apps data comes from, and where each one got to. `cursor` is whatever
-- the source needs to go on from there. `detail` is a sentence for Settings.
CREATE TABLE ingest_sources (
    name        TEXT PRIMARY KEY,
    last_run_at TEXT,
    cursor      TEXT,
    status      TEXT NOT NULL DEFAULT 'never' CHECK (status IN ('never', 'ok', 'error')),
    detail      TEXT
) STRICT;
INSERT INTO ingest_sources (name) VALUES ('anki'), ('gsm'), ('telly'), ('lfg'), ('gromit'), ('tidepool');

-- One row each time a source was read. `ok` is NULL until it has finished.
CREATE TABLE ingest_runs (
    id          TEXT PRIMARY KEY,
    source      TEXT NOT NULL REFERENCES ingest_sources(name),
    started_at  TEXT NOT NULL,
    finished_at TEXT,
    added       INTEGER NOT NULL DEFAULT 0,
    updated     INTEGER NOT NULL DEFAULT 0,
    skipped     INTEGER NOT NULL DEFAULT 0,
    ok          INTEGER CHECK (ok IN (0, 1)),
    error       TEXT
) STRICT;
CREATE INDEX ingest_runs_by_source ON ingest_runs (source, started_at);

-- Milestones reached, once and for good. `reached_at` is when it really
-- happened, also for imported history. `seen_at` is when a page showed it.
CREATE TABLE milestones (
    id         TEXT PRIMARY KEY,
    key        TEXT NOT NULL UNIQUE,
    reached_at TEXT NOT NULL,
    seen_at    TEXT
) STRICT;
