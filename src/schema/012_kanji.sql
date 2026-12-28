-- Migration 12: the kanji on their cards, and those they read. docs/INGEST.md
-- says what counts. Nothing from before changes.

-- The note types with cards that count, from the last reading of Anki.
--   fields    a JSON list of their names, in Anki's order.
--   field     the one with the word, or NULL if there is none.
--   examples  a JSON list with the words of the newest notes, to see whether it
--             is the right one.
CREATE TABLE anki_note_types (
    id       INTEGER PRIMARY KEY,
    name     TEXT NOT NULL,
    notes    INTEGER NOT NULL CHECK (notes > 0),
    fields   TEXT NOT NULL CHECK (json_valid(fields)),
    field    TEXT,
    examples TEXT NOT NULL CHECK (json_valid(examples))
) STRICT;

-- The words on their cards as they are written there, and how well they know the
-- best card of each: 1 not studied yet, 2 studied, 3 known, 4 known and mature.
-- anki_words has the keys of a dictionary, which can't be shown.
CREATE TABLE anki_card_words (
    word  TEXT PRIMARY KEY CHECK (word <> ''),
    level INTEGER NOT NULL CHECK (level BETWEEN 1 AND 4)
) STRICT, WITHOUT ROWID;

-- The days on which a kanji became known (1), or no longer was (0). Worked out
-- again from the whole history at each reading.
CREATE TABLE anki_kanji_known (
    kanji TEXT NOT NULL CHECK (length(kanji) = 1),
    day   TEXT NOT NULL CHECK (day GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    known INTEGER NOT NULL CHECK (known IN (0, 1)),
    PRIMARY KEY (kanji, day)
) STRICT, WITHOUT ROWID;

-- How often a kanji was in what they read, by day and by the works of
-- word_works. A count and nothing else: not the line, and not the order.
CREATE TABLE kanji_read (
    kanji TEXT NOT NULL CHECK (length(kanji) = 1),
    work  INTEGER NOT NULL REFERENCES word_works (id),
    day   TEXT NOT NULL CHECK (day GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    count INTEGER NOT NULL CHECK (count > 0),
    PRIMARY KEY (kanji, work, day)
) STRICT, WITHOUT ROWID;

-- Lines whose kanji were counted, with the same IDs as word_lines. The two
-- differ where there was no dictionary, or where an app sent only the kanji.
CREATE TABLE kanji_lines (
    id INTEGER PRIMARY KEY
) STRICT;
