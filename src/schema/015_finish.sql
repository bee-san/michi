-- A title can be finished by its characters, its episodes or its time, and
-- before they have started it (docs/GOALS.md). No goal from before changes: a
-- title was measured in characters.
--
--   unit    only for a title: what its length is in.
--   length  only for a title in minutes or episodes. Its characters are a fact
--           about the title and stay in the table `titles`.
ALTER TABLE plans ADD COLUMN unit TEXT CHECK (unit IN ('characters', 'minutes', 'episodes'));
ALTER TABLE plans ADD COLUMN length INTEGER CHECK (length > 0);
UPDATE plans SET unit = 'characters' WHERE kind = 'title';
