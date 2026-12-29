-- bsm.db, as LearnFromGames Desktop makes it. Only the tables Michi reads.
CREATE TABLE `game_lines` (`id` TEXT NOT NULL, `timestamp` REAL NOT NULL, `line_text` TEXT, `chars` INTEGER,
    `game_id` TEXT NOT NULL, `game_name` TEXT NOT NULL, `note_ids` TEXT NOT NULL DEFAULT '', PRIMARY KEY(`id`));
CREATE TABLE `games` (`id` TEXT NOT NULL, `title_original` TEXT NOT NULL, PRIMARY KEY(`id`));
CREATE TABLE `cards` (`id` INTEGER PRIMARY KEY AUTOINCREMENT NOT NULL, `line_id` TEXT NOT NULL, `state` TEXT NOT NULL,
    `created_at` INTEGER NOT NULL);

INSERT INTO games (id, title_original) VALUES ('q', 'ドラゴンクエスト');

INSERT INTO game_lines (id, timestamp, line_text, chars, game_id, game_name, note_ids)
VALUES
  ('b1', unixepoch('2026-12-18 16:00:00'), '夏の海は、とても青いね。', NULL, 'q', 'Quest', ''),
  ('b2', unixepoch('2026-12-18 16:00:05'), '夏の海は、とても青いね。', NULL, 'q', 'Quest', '["501"]'),
  ('b3', unixepoch('2026-12-18 16:00:07'), 'つづきから', NULL, 'q', 'Quest', ''),
  -- The app counted this one itself.
  ('b4', unixepoch('2026-12-18 16:00:10'), NULL, 11, 'q', 'Quest', '');

INSERT INTO cards (id, line_id, state, created_at)
VALUES
  (1, 'b2', 'added', unixepoch('2026-12-18 16:00:08') * 1000),
  (2, 'b2', 'failed', unixepoch('2026-12-18 16:00:09') * 1000),
  -- Hours later, from an old line.
  (3, 'b1', 'added', unixepoch('2026-12-18 19:00') * 1000);
