-- gsm.db, as GameSentenceMiner 1adf65f makes it (native/gsm-db/migrations and
-- native/gsm-history/src/mobile.rs). Only the tables that have to do with stats.
CREATE TABLE game_lines (
    id TEXT PRIMARY KEY,
    game_name TEXT,
    line_text TEXT,
    screenshot_in_anki TEXT,
    audio_in_anki TEXT,
    screenshot_path TEXT,
    audio_path TEXT,
    replay_path TEXT,
    translation TEXT,
    language TEXT,
    timestamp REAL,
    original_game_name TEXT,
    game_id TEXT,
    note_ids TEXT,
    last_modified TEXT,
    created_at TEXT,
    tokenized INTEGER DEFAULT 0,
    line_reading TEXT
);
CREATE TABLE games (
    id TEXT PRIMARY KEY,
    deck_id TEXT,
    title_original TEXT,
    title_romaji TEXT,
    title_english TEXT,
    type TEXT,
    description TEXT,
    image TEXT,
    character_count TEXT,
    difficulty TEXT,
    links TEXT,
    completed TEXT,
    release_date TEXT,
    manual_overrides TEXT,
    obs_scene_name TEXT,
    genres TEXT,
    tags TEXT,
    vndb_character_data TEXT,
    character_summary TEXT,
    vndb_id TEXT,
    anilist_id TEXT,
    status TEXT
);
CREATE TABLE third_party_stats (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    date TEXT,
    characters_read TEXT,
    time_read_seconds TEXT,
    source TEXT,
    label TEXT,
    created_at TEXT,
    game_id TEXT,
    lines_read TEXT,
    source_id TEXT,
    timestamp TEXT
);
CREATE TABLE stats_reading_breaks (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    timestamp TEXT
);
CREATE TABLE archived_game_days (
            game_id TEXT NOT NULL, date TEXT NOT NULL, game_name TEXT NOT NULL,
            events BLOB NOT NULL, kanji TEXT NOT NULL, raw_kanji TEXT NOT NULL,
            archived_at REAL NOT NULL, line_count INTEGER NOT NULL, character_count INTEGER NOT NULL,
            first_timestamp REAL NOT NULL, last_timestamp REAL NOT NULL,
            tokenized_lines INTEGER NOT NULL, token_kanji TEXT NOT NULL, PRIMARY KEY(game_id, date));

INSERT INTO games (id, title_original, type) VALUES ('g1', 'サマーポケッツ', 'Visual Novel'), ('g2', 'よつばと！', 'Manga');

-- 10 characters each, 10 seconds apart, so each counts up to 25 seconds.
INSERT INTO game_lines (id, game_name, line_text, screenshot_in_anki, audio_in_anki, timestamp, game_id, note_ids)
VALUES
  -- GSM starts a day at midnight, so its stats have two sessions here. Both are on the 17th in Michi.
  ('a1', 'SiglusEngine', '「夏の海は、とても青いね。」', '', '', unixepoch('2026-12-17 23:59:30'), 'g1', ''),
  ('a2', 'SiglusEngine', '夏の海は、とても青いね。', '', '', unixepoch('2026-12-17 23:59:40'), 'g1', ''),
  ('a3', 'SiglusEngine', '夏の海は、とても青いね。', '', '', unixepoch('2026-12-17 23:59:50'), 'g1', ''),
  ('a4', 'SiglusEngine', '夏の海は、とても青いね。', '', '', unixepoch('2026-12-18 00:00:00'), 'g1', ''),
  ('a5', 'SiglusEngine', '夏の海は、とても青いね。', '', '', unixepoch('2026-12-18 00:00:10'), 'g1', ''),
  ('b1', 'SiglusEngine', '夏の海は、とても青いね。', '', '', unixepoch('2026-12-18 13:05:00'), 'g1', '["1793"]'),
  ('b2', 'SiglusEngine', '夏の海は、とても青いね。', 'shot.webp', '', unixepoch('2026-12-18 13:05:10'), 'g1', ''),
  ('b3', 'SiglusEngine', '夏の海は、とても青いね。', '', '', unixepoch('2026-12-18 13:05:20'), 'g1', '[]'),
  ('b4', 'SiglusEngine', '夏の海は、とても青いね。', '', '', unixepoch('2026-12-18 13:05:30'), 'g1', NULL),
  ('c1', 'manga', '夏の海は、とても青いね。', '', '', unixepoch('2026-12-18 14:00:00'), 'g2', ''),
  ('c2', 'manga', '夏の海は、とても青いね。', '', '', unixepoch('2026-12-18 14:00:10'), 'g2', ''),
  -- Away for 400 seconds, 25 of which count.
  ('c3', 'manga', '夏の海は、とても青いね。', '', '', unixepoch('2026-12-18 14:00:20'), 'g2', ''),
  ('c4', 'manga', '夏の海は、とても青いね。', '', '', unixepoch('2026-12-18 14:07:00'), 'g2', ''),
  ('c5', 'manga', '夏の海は、とても青いね。', '', '', unixepoch('2026-12-18 14:07:10'), 'g2', ''),
  -- A line alone has no time.
  ('d1', 'SiglusEngine', '夏の海は、とても青いね。', '', '', unixepoch('2026-12-18 16:00:00'), 'g1', '');

-- The 13th was archived: three lines of 20 characters from 10:00, 10 seconds apart, and one card.
INSERT INTO archived_game_days VALUES ('g1', '2026-12-13', 'SiglusEngine',
  X'789c8b8e3634b734373435333030d033d03132d031d40152464042a9ca402956072e6f08953740c81b22cb1b61ca1b29c5c60200e06f144a',
  '', '', 0, 3, 60, 0, 0, 0, '');

-- What GSM took over from other trackers. Michi leaves it out.
INSERT INTO third_party_stats (date, characters_read, time_read_seconds, source) VALUES ('2026-12-18', '5000', '3600', 'mokuro');
