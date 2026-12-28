-- lfg.db, as LearnFromGames 31790ef makes it (Room schema 13). Only the tables
-- Michi reads.
CREATE TABLE `game_lines` (`id` TEXT NOT NULL, `game_id` TEXT NOT NULL, `game_name` TEXT NOT NULL, `line_text` TEXT NOT NULL, `timestamp` REAL NOT NULL, `language` TEXT NOT NULL, `screenshot_path` TEXT, `audio_path` TEXT, `note_ids` TEXT NOT NULL, `created_at` INTEGER NOT NULL, `last_modified` INTEGER NOT NULL, `source` TEXT NOT NULL, `engine` TEXT NOT NULL, `char_count` INTEGER NOT NULL, `display_id` INTEGER NOT NULL, `box` TEXT NOT NULL, `crop_path` TEXT, `translation` TEXT, `translated_into` TEXT, `interface_text` INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(`id`));
CREATE TABLE `games` (`id` TEXT NOT NULL, `package` TEXT NOT NULL, `title` TEXT NOT NULL, `detected` TEXT NOT NULL DEFAULT '', `named_by` TEXT NOT NULL DEFAULT '', `tap_strips` INTEGER NOT NULL, `reading` INTEGER NOT NULL, `app` INTEGER NOT NULL DEFAULT 0, `vndb` TEXT NOT NULL DEFAULT '', `vndb_how` TEXT NOT NULL DEFAULT '', `vndb_suggested` TEXT NOT NULL DEFAULT '', `vndb_asked` INTEGER NOT NULL DEFAULT 0, `welcomed` INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(`id`));
CREATE TABLE `cards` (`id` INTEGER PRIMARY KEY AUTOINCREMENT NOT NULL, `line_id` TEXT NOT NULL, `note_id` INTEGER, `term` TEXT NOT NULL, `reading` TEXT NOT NULL, `state` TEXT NOT NULL, `picture_name` TEXT, `audio_name` TEXT, `created_at` INTEGER NOT NULL, `payload` TEXT NOT NULL);

INSERT INTO games (id, package, title, tap_strips, reading) VALUES ('q', 'com.example.quest', 'ドラゴンクエスト', 0, 1);

INSERT INTO game_lines (id, game_id, game_name, line_text, timestamp, language, note_ids, created_at, last_modified, source,
    engine, char_count, display_id, box, interface_text)
VALUES
  ('l1', 'q', 'Quest', '夏の海は、とても青いね。', unixepoch('2026-12-18 16:00:00'), 'ja', '', 0, 0, 'ocr', '', 11, 0, '', 0),
  ('l2', 'q', 'Quest', '夏の海は、とても青いね。', unixepoch('2026-12-18 16:00:05'), 'ja', '', 0, 0, 'ocr', '', 11, 0, '', 0),
  -- A menu.
  ('l3', 'q', 'Quest', 'つづきから', unixepoch('2026-12-18 16:00:07'), 'ja', '', 0, 0, 'ocr', '', 5, 0, '', 1),
  ('l4', 'q', 'Quest', '夏の海は、とても青いね。', unixepoch('2026-12-18 16:00:10'), 'ja', '', 0, 0, 'ocr', '', 11, 0, '', 0),
  ('l5', 'p', 'Practice', '夏の海は、とても青いね。', unixepoch('2026-12-18 17:00:00'), 'ja', '', 0, 0, 'practice', '', 11, 0, '', 0),
  ('l6', 't', 'Thai', 'สวัสดีครับ', unixepoch('2026-12-18 17:30:00'), 'th', '', 0, 0, 'ocr', '', 10, 0, '', 0);

INSERT INTO cards (id, line_id, note_id, term, reading, state, created_at, payload)
VALUES
  (1, 'l2', 501, '海', 'うみ', 'added', unixepoch('2026-12-18 16:00:08') * 1000, ''),
  (2, 'l2', NULL, '夏', 'なつ', 'failed', unixepoch('2026-12-18 16:00:09') * 1000, ''),
  -- Hours later, from an old line.
  (3, 'l1', 502, '青い', 'あおい', 'added', unixepoch('2026-12-18 19:00') * 1000, ''),
  (4, 'l5', 503, '夏', 'なつ', 'added', unixepoch('2026-12-18 17:00:05') * 1000, '');
