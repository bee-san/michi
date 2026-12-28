-- telly-log.sqlite, as Telly 70204c5 makes it (src-tauri/src/log.rs).
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE episodes_played (
  id                INTEGER PRIMARY KEY,
  show_id           INTEGER NOT NULL,
  show_title        TEXT NOT NULL,
  show_title_native TEXT NOT NULL,
  anilist_id        INTEGER,
  episode           INTEGER NOT NULL,
  started_at        INTEGER NOT NULL,
  ended_at          INTEGER NOT NULL,
  seconds           REAL NOT NULL DEFAULT 0,
  lines             INTEGER NOT NULL DEFAULT 0,
  chars             INTEGER NOT NULL DEFAULT 0,
  subtitles         INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX episodes_played_by_time ON episodes_played (ended_at);
CREATE TABLE lines_played (
  id          INTEGER PRIMARY KEY,
  session_id  INTEGER NOT NULL REFERENCES episodes_played (id),
  played_at   INTEGER NOT NULL,
  chars       INTEGER NOT NULL
);
CREATE TABLE cards_mined (
  id          INTEGER PRIMARY KEY,
  note_id     INTEGER NOT NULL,
  show_title  TEXT NOT NULL,
  anilist_id  INTEGER,
  episode     INTEGER NOT NULL,
  mined_at    INTEGER NOT NULL
);
ALTER TABLE episodes_played ADD COLUMN episode_id INTEGER;
ALTER TABLE episodes_played ADD COLUMN subs_file TEXT NOT NULL DEFAULT '';
ALTER TABLE episodes_played ADD COLUMN subs_detail TEXT NOT NULL DEFAULT '';

INSERT INTO episodes_played (id, show_id, show_title, show_title_native, anilist_id, episode, started_at, ended_at,
    seconds, lines, chars)
VALUES
  (1, 7, 'Yuru Camp', 'ゆるキャン△', 98444, 4, unixepoch('2026-12-17 21:00') * 1000, unixepoch('2026-12-17 21:24') * 1000, 1380, 300, 3600),
  -- Half of it is before 04:00, so on the 17th.
  (2, 9, 'Frieren', '葬送のフリーレン', 154587, 2, unixepoch('2026-12-18 03:50') * 1000, unixepoch('2026-12-18 04:10') * 1000, 1200, 100, 2000),
  (3, 7, 'Yuru Camp', 'ゆるキャン△', 98444, 5, unixepoch('2026-12-18 18:15') * 1000, unixepoch('2026-12-18 18:39') * 1000, 1380, 310, 3700),
  -- The wrong episode, for 10 seconds.
  (4, 9, 'Frieren', '葬送のフリーレン', 154587, 1, unixepoch('2026-12-18 18:40:00') * 1000, unixepoch('2026-12-18 18:40:10') * 1000, 10, 2, 20);

INSERT INTO cards_mined (id, note_id, show_title, anilist_id, episode, mined_at)
VALUES
  (1, 11, 'Yuru Camp', 98444, 5, unixepoch('2026-12-18 18:20') * 1000),
  -- The same note, finished again.
  (2, 11, 'Yuru Camp', 98444, 5, unixepoch('2026-12-18 18:30') * 1000),
  -- 11 minutes after the episode.
  (3, 12, 'Yuru Camp', 98444, 5, unixepoch('2026-12-18 18:50') * 1000),
  -- The day after the episode.
  (4, 13, 'Yuru Camp', 98444, 4, unixepoch('2026-12-18 12:00') * 1000);
