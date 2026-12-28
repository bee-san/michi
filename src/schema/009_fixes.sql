-- Migration 9: facts they fix themselves, one step back for what they chose, and
-- a middle size of each cover for the shelf. docs/SCHEMA.md explains it.
--
--   own     JSON: the facts they typed in, by field. They lie over those of the
--           source, which stay as they are. An empty text hides a field.
--   medium  within 400 × 600. NULL: not made yet. facts.rs makes it from the
--           large one when the database is opened, as with the colours.
ALTER TABLE title_facts ADD COLUMN own TEXT CHECK (json_valid(own));
ALTER TABLE covers ADD COLUMN medium BLOB;

-- What a title had before they chose or fixed something last. Undo swaps it with
-- what is there now, so a second Undo brings that back. The columns are those
-- of the tables above, in the same order: rows are copied as they are.
CREATE TABLE title_facts_before (
    title_id   TEXT PRIMARY KEY,
    source     TEXT,
    source_id  TEXT,
    facts      TEXT,
    chosen     INTEGER NOT NULL,
    cover      TEXT,
    looked_at  TEXT,
    updated_at TEXT NOT NULL,
    own        TEXT
) STRICT;

CREATE TABLE covers_before (
    title_id  TEXT PRIMARY KEY REFERENCES title_facts_before(title_id) ON DELETE CASCADE,
    tag       TEXT NOT NULL,
    width     INTEGER NOT NULL,
    height    INTEGER NOT NULL,
    source    TEXT,
    page      TEXT,
    made_from TEXT NOT NULL,
    small     BLOB NOT NULL,
    large     BLOB NOT NULL,
    colours   TEXT,
    medium    BLOB
) STRICT;

CREATE TABLE title_suggestions_before (
    title_id  TEXT NOT NULL REFERENCES title_facts_before(title_id) ON DELETE CASCADE,
    place     INTEGER NOT NULL,
    source    TEXT NOT NULL,
    source_id TEXT NOT NULL,
    facts     TEXT NOT NULL,
    marked    TEXT,
    small     BLOB,
    PRIMARY KEY (title_id, place)
) STRICT;
