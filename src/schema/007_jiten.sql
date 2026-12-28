-- Migration 7: Jiten is a source too. docs/SCHEMA.md explains the tables.
--
-- SQLite can't change a CHECK, so the three tables of migration 6 are made
-- again with one more word in it, and every row is copied as it is. The two
-- that point at `title_facts` go before it: dropping it first would delete
-- their rows (ON DELETE CASCADE).
CREATE TABLE title_facts_7 (
    title_id   TEXT PRIMARY KEY CHECK (length(title_id) = 16),
    source     TEXT CHECK (source IN ('gsm', 'jiten', 'vndb', 'tvmaze', 'openlibrary')),
    source_id  TEXT,
    facts      TEXT CHECK (json_valid(facts)),
    chosen     INTEGER NOT NULL DEFAULT 0 CHECK (chosen IN (0, 1)),
    cover      TEXT CHECK (cover IN ('source', 'own', 'none')),
    looked_at  TEXT,
    updated_at TEXT NOT NULL,
    CHECK ((source IS NULL) = (source_id IS NULL)),
    CHECK ((source IS NULL) = (facts IS NULL))
) STRICT;

CREATE TABLE covers_7 (
    title_id  TEXT PRIMARY KEY REFERENCES title_facts_7(title_id) ON DELETE CASCADE,
    tag       TEXT NOT NULL,
    width     INTEGER NOT NULL CHECK (width > 0),
    height    INTEGER NOT NULL CHECK (height > 0),
    source    TEXT CHECK (source IN ('gsm', 'jiten', 'vndb', 'tvmaze', 'openlibrary')),
    page      TEXT,
    made_from TEXT NOT NULL,
    small     BLOB NOT NULL,
    large     BLOB NOT NULL
) STRICT;

CREATE TABLE title_suggestions_7 (
    title_id  TEXT NOT NULL REFERENCES title_facts_7(title_id) ON DELETE CASCADE,
    place     INTEGER NOT NULL,
    source    TEXT NOT NULL CHECK (source IN ('jiten', 'vndb', 'tvmaze', 'openlibrary')),
    source_id TEXT NOT NULL,
    facts     TEXT NOT NULL CHECK (json_valid(facts)),
    marked    TEXT,
    small     BLOB,
    PRIMARY KEY (title_id, place)
) STRICT;

INSERT INTO title_facts_7 (title_id, source, source_id, facts, chosen, cover, looked_at, updated_at)
SELECT title_id, source, source_id, facts, chosen, cover, looked_at, updated_at FROM title_facts;
INSERT INTO covers_7 (title_id, tag, width, height, source, page, made_from, small, large)
SELECT title_id, tag, width, height, source, page, made_from, small, large FROM covers;
INSERT INTO title_suggestions_7 (title_id, place, source, source_id, facts, marked, small)
SELECT title_id, place, source, source_id, facts, marked, small FROM title_suggestions;

DROP TABLE title_suggestions;
DROP TABLE covers;
DROP TABLE title_facts;

-- This changes what the other two point at as well.
ALTER TABLE title_facts_7 RENAME TO title_facts;
ALTER TABLE covers_7 RENAME TO covers;
ALTER TABLE title_suggestions_7 RENAME TO title_suggestions;
