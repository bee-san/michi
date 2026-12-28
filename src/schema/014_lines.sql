-- Migration 14: the text of the lines they read, if the setting `keep_lines` is
-- on. It is off unless they switch it on, and then these tables stay empty.
-- docs/INGEST.md has the rules. Nothing from before changes.

-- A line with its text. One that came from two apps is here once.
--   line     the same number as in word_lines and kanji_lines.
--   app_id   the ID it has in the app, which is the source of the work.
--   at_us    Unix microseconds, as in app_records.
--   day      the day its words and characters were counted on.
--   counted  1 if exactly the words in line_words are among those of
--            word_counts, so that they can be taken out again. 0 if there was no
--            dictionary, or if it isn't known what was counted.
CREATE TABLE lines (
    id      INTEGER PRIMARY KEY,
    line    INTEGER NOT NULL UNIQUE,
    work    INTEGER NOT NULL REFERENCES word_works (id),
    app_id  TEXT NOT NULL,
    at_us   INTEGER NOT NULL,
    day     TEXT NOT NULL CHECK (day GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    counted INTEGER NOT NULL CHECK (counted IN (0, 1)),
    text    TEXT NOT NULL CHECK (text <> '')
) STRICT;
CREATE INDEX lines_at ON lines (at_us);

-- Which words are in a line, how often, and where the first one stands: its
-- first character times 256, plus its length.
CREATE TABLE line_words (
    word  INTEGER NOT NULL REFERENCES words (id),
    line  INTEGER NOT NULL REFERENCES lines (id),
    count INTEGER NOT NULL CHECK (count > 0),
    place INTEGER NOT NULL CHECK (place >= 0),
    PRIMARY KEY (word, line)
) STRICT, WITHOUT ROWID;
CREATE INDEX line_words_line ON line_words (line);

-- Lines that their app has taken back, because they were a menu or a name
-- plate. Only the number: a copy of one in another app must not bring it back.
CREATE TABLE lines_gone (
    line INTEGER PRIMARY KEY
) STRICT;

-- How many of `count` are from kept lines. Only those are ever counted again.
ALTER TABLE word_counts ADD COLUMN kept INTEGER NOT NULL DEFAULT 0 CHECK (kept BETWEEN 0 AND count);
