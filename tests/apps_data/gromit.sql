-- reading-log.sqlite, as Gromit Reader makes it. The tables are the ones in the
-- tests of Tidepool b8e17f0 (gromit.rs).
CREATE TABLE pages_read (
  id INTEGER PRIMARY KEY, book_id TEXT NOT NULL, book_title TEXT NOT NULL, book_author TEXT NOT NULL,
  book_path TEXT NOT NULL, language TEXT NOT NULL, chapter INTEGER NOT NULL, page INTEGER NOT NULL,
  pages_in_chapter INTEGER NOT NULL, chars INTEGER NOT NULL, text TEXT NOT NULL,
  started_at INTEGER NOT NULL, ended_at INTEGER NOT NULL, duration_ms INTEGER NOT NULL
);
CREATE INDEX pages_read_by_book ON pages_read (book_id, ended_at);
CREATE INDEX pages_read_by_time ON pages_read (ended_at);
ALTER TABLE pages_read ADD COLUMN words INTEGER NOT NULL DEFAULT 0;
ALTER TABLE pages_read ADD COLUMN mode TEXT NOT NULL DEFAULT 'reader';
PRAGMA user_version = 2;

INSERT INTO pages_read (id, book_id, book_title, book_author, book_path, language, chapter, page, pages_in_chapter, chars,
    text, started_at, ended_at, duration_ms, mode)
VALUES
  -- No title, so the name of the file.
  (1, 'n', '', '', 'C:\Books\無題.epub', 'ja', 1, 1, 9, 200, '', unixepoch('2026-12-17 22:00:00') * 1000, unixepoch('2026-12-17 22:01:30') * 1000, 90000, 'reader'),
  (2, 'k', 'こころ', '夏目漱石', 'C:\Books\kokoro.epub', 'ja', 1, 1, 9, 400, '', unixepoch('2026-12-18 09:00:00') * 1000, unixepoch('2026-12-18 09:01:00') * 1000, 60000, 'reader'),
  -- Flicked past.
  (3, 'k', 'こころ', '夏目漱石', 'C:\Books\kokoro.epub', 'ja', 1, 2, 9, 420, '', unixepoch('2026-12-18 09:01:00') * 1000, unixepoch('2026-12-18 09:01:01') * 1000, 1000, 'reader'),
  -- Open for 10 minutes, 5 of which count.
  (4, 'k', 'こころ', '夏目漱石', 'C:\Books\kokoro.epub', 'ja', 1, 3, 9, 450, '', unixepoch('2026-12-18 09:01:01') * 1000, unixepoch('2026-12-18 09:11:01') * 1000, 600000, 'reader'),
  (5, 'k', 'こころ', '夏目漱石', 'C:\Books\kokoro.epub', 'ja', 1, 4, 9, 380, '', unixepoch('2026-12-18 09:11:01') * 1000, unixepoch('2026-12-18 09:13:01') * 1000, 120000, 'reader'),
  (6, 'k', 'こころ', '夏目漱石', 'C:\Books\kokoro.epub', 'ja', 1, 5, 9, 100, '', unixepoch('2026-12-18 09:13:01') * 1000, unixepoch('2026-12-18 09:14:01') * 1000, 60000, 'vn');
