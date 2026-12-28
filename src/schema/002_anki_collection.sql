-- Migration 2: what is in Anki's collection, next to the review history that
-- anki_days has. docs/INGEST.md says what each number counts.

-- The cards in the decks that count, as they were when the collection was last
-- read on a day. A day on which it wasn't read has no row. `suspended` cards
-- are in none of the other three. `learning` has relearning in it.
CREATE TABLE anki_counts (
    day        TEXT PRIMARY KEY CHECK (day GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]'),
    notes      INTEGER NOT NULL,
    new        INTEGER NOT NULL,
    learning   INTEGER NOT NULL,
    review     INTEGER NOT NULL,
    suspended  INTEGER NOT NULL,
    updated_at TEXT NOT NULL
) STRICT;

-- Every deck as it was at the last read, so Settings can offer them. `id` is
-- Anki's own and stays the same when a deck is renamed. The setting
-- `anki_decks_left_out` lists the IDs of the decks that don't count.
CREATE TABLE anki_decks (
    id    INTEGER PRIMARY KEY,
    name  TEXT NOT NULL,
    cards INTEGER NOT NULL
) STRICT;
