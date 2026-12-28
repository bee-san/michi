-- Migration 10: a deeper look at Anki, all of it worked out from the
-- collection when it is read. docs/INGEST.md says what each number counts.
-- The tables from before stay as they are, and so do their numbers.

-- More about the days in anki_days.
--   due         answers to cards that came back after a day or more, which is
--               what Anki's own retention is made of.
--   remembered  those of them that were not Again.
--   seconds     like anki_days.seconds, but at most 5 minutes for one answer.
CREATE TABLE anki_reviews (
    day        TEXT PRIMARY KEY CHECK (day GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    due        INTEGER NOT NULL CHECK (due >= 0),
    remembered INTEGER NOT NULL CHECK (remembered BETWEEN 0 AND due),
    seconds    REAL NOT NULL CHECK (seconds >= 0)
) STRICT;

-- Where the cards that are in use now stood at the end of a day. A day without
-- a row is like the one before it. Suspended cards are only in anki_counts.
CREATE TABLE anki_stages (
    day      TEXT PRIMARY KEY CHECK (day GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    new      INTEGER NOT NULL,
    learning INTEGER NOT NULL,
    young    INTEGER NOT NULL,
    mature   INTEGER NOT NULL
) STRICT;

-- How many cards come back on which day, as it was at the last reading. Days
-- before that reading have cards that are still waiting.
CREATE TABLE anki_due (
    day   TEXT PRIMARY KEY CHECK (day GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    cards INTEGER NOT NULL CHECK (cards > 0)
) STRICT;

-- Cards made one at a time, by the day they were made, and what has become of
-- them by the last reading.
CREATE TABLE anki_mined (
    day       TEXT PRIMARY KEY CHECK (day GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    cards     INTEGER NOT NULL CHECK (cards > 0),
    known     INTEGER NOT NULL,
    new       INTEGER NOT NULL,
    suspended INTEGER NOT NULL
) STRICT;

-- Where cards are from: their deck, and the game or show in their tag.
CREATE TABLE anki_origins (
    kind  TEXT NOT NULL CHECK (kind IN ('deck', 'game', 'show')),
    name  TEXT NOT NULL CHECK (name <> ''),
    cards INTEGER NOT NULL CHECK (cards > 0),
    known INTEGER NOT NULL,
    PRIMARY KEY (kind, name)
) STRICT;
