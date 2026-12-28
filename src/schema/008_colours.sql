-- Migration 8: the colours of a cover. docs/SCHEMA.md explains it.
--
--   colours  JSON: what colours.rs makes of the picture, for the light and the
--            dark look. NULL: not worked out yet. db.rs does that for every
--            such row when it opens the database, so covers from before have
--            them too. When the rules in colours.rs change, a migration sets
--            them back to NULL.
ALTER TABLE covers ADD COLUMN colours TEXT CHECK (json_valid(colours));
