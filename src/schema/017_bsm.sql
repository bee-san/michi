-- Migration 17: LearnFromGames Desktop is a source too. docs/SCHEMA.md explains
-- the tables.
--
-- SQLite can't change a CHECK, so the entries table is made again with one
-- more word in it, and every row is copied as it is.
CREATE TABLE entries_17 (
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
                   CHECK (source IN ('auto', 'anki', 'gsm', 'telly', 'lfg', 'bsm', 'gromit', 'toggl', 'added', 'timer')),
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

INSERT INTO entries_17 (id, activity_id, title, start_at, end_at, utc_offset_min, seconds, chars, lines,
    cards_mined, source, via, device_id, detail, edited, hidden, source_key, updated_at)
SELECT id, activity_id, title, start_at, end_at, utc_offset_min, seconds, chars, lines,
    cards_mined, source, via, device_id, detail, edited, hidden, source_key, updated_at
FROM entries;

DROP TABLE entries;
ALTER TABLE entries_17 RENAME TO entries;

CREATE INDEX entries_by_start ON entries (start_at);
CREATE INDEX entries_by_activity ON entries (activity_id, start_at);
CREATE UNIQUE INDEX entries_one_timer ON entries (source) WHERE end_at IS NULL AND hidden = 0;

INSERT OR IGNORE INTO ingest_sources (name) VALUES ('bsm');
