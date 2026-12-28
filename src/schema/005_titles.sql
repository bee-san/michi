-- Migration 5: what they say about a title: how it is going, how long it is,
-- and which other names it has. docs/SCHEMA.md explains it.
--
-- A title is the title of entries, so one they have said nothing about has no
-- row. Entries and what the apps sent are never changed for any of this.
--   id          worked out from the activity and the name (titles.rs), so it
--               is the same before there is a row.
--   name        as in the entries, without the number of an episode.
--   joined_to   the title this one is a part of. NULL: it stands alone.
--   status_day  the day it was finished, paused and so on. status_at is when
--               they said so.
--   length      in characters, as they typed it in.
CREATE TABLE titles (
    id          TEXT PRIMARY KEY CHECK (length(id) = 16),
    activity_id TEXT NOT NULL REFERENCES activities(id),
    name        TEXT NOT NULL CHECK (name <> ''),
    joined_to   TEXT REFERENCES titles(id),
    status      TEXT CHECK (status IN ('reading', 'finished', 'paused', 'dropped')),
    status_day  TEXT CHECK (status_day GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    status_at   TEXT,
    length      INTEGER CHECK (length > 0),
    updated_at  TEXT NOT NULL,
    UNIQUE (activity_id, name),
    CHECK (joined_to <> id),
    CHECK ((status IS NULL) = (status_day IS NULL)),
    CHECK ((status IS NULL) = (status_at IS NULL))
) STRICT;
