-- tidepool.db, as Tidepool b8e17f0 makes it (apps/desktop/src-tauri/src/db.rs).
-- Only the tables Michi reads.
CREATE TABLE activities (
    id        TEXT PRIMARY KEY,
    device_id TEXT NOT NULL,
    name      TEXT NOT NULL,
    colour    INTEGER NOT NULL,
    builtin   TEXT UNIQUE,
    position  INTEGER NOT NULL,
    archived  INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE log_entries (
    id             TEXT PRIMARY KEY,
    device_id      TEXT NOT NULL,
    activity_id    TEXT NOT NULL REFERENCES activities(id),
    title          TEXT NOT NULL DEFAULT '',
    start_at       TEXT NOT NULL,
    end_at         TEXT,
    utc_offset_min INTEGER NOT NULL,
    seconds        REAL,
    source         TEXT NOT NULL CHECK (source IN ('auto', 'anki', 'gsm', 'gromit', 'telly', 'toggl', 'added', 'timer')),
    item_id        TEXT,
    rule_id        TEXT,
    detail         TEXT,
    edited         INTEGER NOT NULL DEFAULT 0,
    hidden         INTEGER NOT NULL DEFAULT 0,
    source_key     TEXT UNIQUE,
    updated_at     TEXT NOT NULL
);
CREATE TABLE subtitle_counts (
    id             TEXT PRIMARY KEY,
    device_id      TEXT NOT NULL,
    site           TEXT NOT NULL CHECK (site IN ('youtube', 'netflix')),
    video_id       TEXT NOT NULL,
    title          TEXT NOT NULL,
    minute_at      TEXT NOT NULL,
    utc_offset_min INTEGER NOT NULL,
    chars          INTEGER NOT NULL,
    lines          INTEGER NOT NULL,
    UNIQUE (device_id, site, video_id, minute_at)
);

INSERT INTO activities (id, device_id, name, colour, builtin, position)
VALUES ('a', 'pc', 'Anki', 0, 'anki', 0), ('v', 'pc', 'VNs', 1, 'visual_novels', 1), ('w', 'pc', 'Watching', 3, 'watching', 2),
       ('r', 'pc', 'Reading', 2, 'reading', 3), ('p', 'pc', 'Podcasts', 6, NULL, 4);

INSERT INTO log_entries (id, device_id, activity_id, title, start_at, end_at, utc_offset_min, seconds, source, detail, hidden, source_key, updated_at)
VALUES
  -- 04:30 in Tokyo, so it is the 18th there. In London it would be the 17th.
  ('e1', 'pc', 'r', '夜は短し', '2026-12-17T19:30:00.000Z', '2026-12-17T20:00:00.000Z', 540, NULL, 'toggl', '{"from":"Toggl","note":"book"}', 0, 'toggl:1', ''),
  ('e2', 'pc', 'a', '80 reviews', '2026-12-18T08:00:00.000Z', '2026-12-18T08:10:00.000Z', 0, NULL, 'anki', '{"from":"Anki history","reviews":80,"chars":0}', 0, 'anki:1797580800000', ''),
  ('e3', 'pc', 'w', 'Frieren', '2026-12-18T10:00:00.000Z', '2026-12-18T10:30:00.000Z', 0, NULL, 'auto', '{"from":"youtube.com"}', 0, NULL, ''),
  ('e4', 'pc', 'p', 'Nihongo con Teppei', '2026-12-18T11:00:00.000Z', '2026-12-18T11:45:00.000Z', 0, NULL, 'added', NULL, 0, NULL, ''),
  ('e5', 'pc', 'v', 'サマーポケッツ', '2026-12-18T13:05:00.000Z', '2026-12-18T13:05:30.000Z', 0, 30, 'gsm', '{"from":"GSM","chars":40,"lines":4,"mined":2}', 0, 'gsm:1797599100000', ''),
  -- What the window rules saw meanwhile.
  ('e6', 'pc', 'v', 'SiglusEngine', '2026-12-18T13:00:00.000Z', '2026-12-18T13:10:00.000Z', 0, NULL, 'auto', NULL, 1, NULL, ''),
  ('e7', 'pc', 'w', 'Yuru Camp', '2026-12-18T18:15:00.000Z', '2026-12-18T18:39:00.000Z', 0, 1380, 'telly', '{"from":"Telly","chars":3700,"lines":310,"note":"Episode 5"}', 0, 'telly:3', ''),
  -- Still running.
  ('e8', 'pc', 'r', '', '2026-12-18T19:50:00.000Z', NULL, 0, NULL, 'timer', NULL, 0, NULL, '');

INSERT INTO subtitle_counts (id, device_id, site, video_id, title, minute_at, utc_offset_min, chars, lines)
VALUES
  ('s1', 'pc', 'youtube', 'x1', 'Frieren', '2026-12-18T03:30:00.000Z', 0, 50, 4),
  ('s2', 'pc', 'youtube', 'x1', 'Frieren', '2026-12-18T10:05:00.000Z', 0, 120, 10),
  ('s3', 'pc', 'netflix', 'x2', 'Shirokuma Cafe', '2026-12-18T10:06:00.000Z', 0, 80, 7);
