-- Migration 11: the words they meet in what they read. Lines are split when
-- they arrive, and only this is kept: no line, no reading, no order of words.
-- docs/INGEST.md says what counts as a word.

-- A word in its dictionary form. `key` is the same for every spelling of it.
CREATE TABLE words (
    id   INTEGER PRIMARY KEY,
    key  TEXT NOT NULL UNIQUE CHECK (key <> ''),
    word TEXT NOT NULL CHECK (word <> '')
) STRICT;

-- The game or book of an app that words are from. `activity` is the built-in
-- one its time belongs to, so that it can be found among the titles.
CREATE TABLE word_works (
    id       INTEGER PRIMARY KEY,
    source   TEXT NOT NULL,
    work     TEXT NOT NULL,
    title    TEXT NOT NULL,
    activity TEXT NOT NULL,
    UNIQUE (source, work)
) STRICT;

-- How often a word was in a work, and the first day it was.
CREATE TABLE word_counts (
    word      INTEGER NOT NULL REFERENCES words (id),
    work      INTEGER NOT NULL REFERENCES word_works (id),
    first_day TEXT NOT NULL CHECK (first_day GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    count     INTEGER NOT NULL CHECK (count > 0),
    PRIMARY KEY (word, work)
) STRICT, WITHOUT ROWID;

-- The characters whose words were counted.
CREATE TABLE word_days (
    work  INTEGER NOT NULL REFERENCES word_works (id),
    day   TEXT NOT NULL CHECK (day GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    chars INTEGER NOT NULL CHECK (chars >= 0),
    PRIMARY KEY (work, day)
) STRICT, WITHOUT ROWID;

-- Lines that were counted, so that none is counted twice: 63 bits of a hash of
-- the app's own ID of the line. It has nothing to do with what the line says.
CREATE TABLE word_lines (
    id INTEGER PRIMARY KEY
) STRICT;

-- The words on their cards, from the last reading of Anki. `known` is 1 if a card
-- of it is known, by the same rule as the known cards.
CREATE TABLE anki_words (
    key   TEXT PRIMARY KEY CHECK (key <> ''),
    known INTEGER NOT NULL CHECK (known IN (0, 1))
) STRICT, WITHOUT ROWID;
