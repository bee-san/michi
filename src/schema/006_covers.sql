-- Migration 6: covers, and what other sites and GSM know about a title.
-- docs/SCHEMA.md explains it. Nothing in here changes an entry or a number.
--
--   title_id   as in `titles`, which needs no row for this.
--   source     where the facts are from, and source_id what it is called there.
--   facts      JSON: titles, type, description, genres, links (facts.rs).
--   chosen     1: they chose the source, or said that none fits. Neither GSM
--              nor looking up may change the facts then.
--   cover      'source': from a source. 'own': their picture. 'none': they want
--              no cover. The last two are theirs and never change by themselves.
--              NULL: there is none yet.
--   looked_at  when other sites were asked, so that it happens once.
CREATE TABLE title_facts (
    title_id   TEXT PRIMARY KEY CHECK (length(title_id) = 16),
    source     TEXT CHECK (source IN ('gsm', 'vndb', 'tvmaze', 'openlibrary')),
    source_id  TEXT,
    facts      TEXT CHECK (json_valid(facts)),
    chosen     INTEGER NOT NULL DEFAULT 0 CHECK (chosen IN (0, 1)),
    cover      TEXT CHECK (cover IN ('source', 'own', 'none')),
    looked_at  TEXT,
    updated_at TEXT NOT NULL,
    CHECK ((source IS NULL) = (source_id IS NULL)),
    CHECK ((source IS NULL) = (facts IS NULL))
) STRICT;

-- The pictures, as JPEG in two sizes. The size is that of the large one.
--   tag        changes with the picture, so a browser can keep it for good.
--   made_from  what it was made from: the picture's address, or a hash of what
--              GSM sent. The same again needs no work.
CREATE TABLE covers (
    title_id  TEXT PRIMARY KEY REFERENCES title_facts(title_id) ON DELETE CASCADE,
    tag       TEXT NOT NULL,
    width     INTEGER NOT NULL CHECK (width > 0),
    height    INTEGER NOT NULL CHECK (height > 0),
    source    TEXT CHECK (source IN ('gsm', 'vndb', 'tvmaze', 'openlibrary')),
    page      TEXT,
    made_from TEXT NOT NULL,
    small     BLOB NOT NULL,
    large     BLOB NOT NULL
) STRICT;

-- What could be a title, when it isn't sure. Gone once they have chosen.
--   marked  why the source's picture isn't shown before they choose it.
CREATE TABLE title_suggestions (
    title_id  TEXT NOT NULL REFERENCES title_facts(title_id) ON DELETE CASCADE,
    place     INTEGER NOT NULL,
    source    TEXT NOT NULL CHECK (source IN ('vndb', 'tvmaze', 'openlibrary')),
    source_id TEXT NOT NULL,
    facts     TEXT NOT NULL CHECK (json_valid(facts)),
    marked    TEXT,
    small     BLOB,
    PRIMARY KEY (title_id, place)
) STRICT;
