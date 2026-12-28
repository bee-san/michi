//! An Anki collection for tests, held open the way the sync server holds theirs.

use std::path::Path;

use chrono::{DateTime, Utc};
use rusqlite::{Connection, params};
use tempfile::TempDir;

/// The tables of schema 18, taken from the real collection.
const TABLES: &str = include_str!("collection.sql");

pub const MINING: i64 = 100;
pub const HISTORY: i64 = 200;

/// `type` and `queue` of a card.
pub const NEW: (i64, i64) = (0, 0);
pub const LEARNING: (i64, i64) = (1, 1);
pub const REVIEW: (i64, i64) = (2, 2);
pub const SUSPENDED: (i64, i64) = (2, -1);

pub struct Collection {
    folder: TempDir,
    pub conn: Connection,
}

/// Three days of reviews with every kind of card.
pub fn three_days() -> Collection {
    let anki = Collection::new();
    anki.card(1, MINING, REVIEW);
    anki.card(2, MINING, REVIEW);
    anki.card(3, MINING, SUSPENDED);
    anki.card(4, MINING, NEW);
    anki.card(5, HISTORY, LEARNING);
    // Four new cards. Card 2 was missed first, and card 99 is deleted by now.
    anki.review("2026-12-16T09:00:10Z", 1, 3, 10, 0);
    anki.review("2026-12-16T09:00:20Z", 2, 1, 10, 0);
    anki.review("2026-12-16T09:00:30Z", 2, 3, 10, 0);
    anki.review("2026-12-16T09:00:40Z", 3, 4, 10, 0);
    anki.review("2026-12-16T09:00:50Z", 99, 3, 10, 0);
    // Not reviews: a new due date, and a move by the scheduler.
    anki.review("2026-12-16T09:01:00Z", 1, 0, 0, 4);
    anki.review("2026-12-16T09:01:10Z", 1, 0, 0, 5);
    // Hard at noon, and Again in the night, which still is the 17th.
    anki.review("2026-12-17T12:00:10Z", 2, 2, 10, 1);
    anki.review("2026-12-18T03:30:00Z", 1, 1, 5, 1);
    anki.review("2026-12-18T10:00:10Z", 2, 3, 10, 1);
    anki.review("2026-12-18T10:00:20Z", 1, 3, 10, 2);
    anki
}

impl Collection {
    /// Two decks and nothing in them. Like Anki, it keeps an exclusive lock.
    /// Nothing is moved out of the WAL, so what is added is only in there.
    pub fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let conn = Connection::open(folder.path().join("collection.anki2")).unwrap();
        conn.create_collation("unicase", |a, b| a.to_lowercase().cmp(&b.to_lowercase())).unwrap();
        conn.pragma_update_and_check(None, "locking_mode", "EXCLUSIVE", |_| Ok(())).unwrap();
        conn.pragma_update_and_check(None, "journal_mode", "WAL", |_| Ok(())).unwrap();
        conn.execute_batch(TABLES).unwrap();
        conn.pragma_update_and_check(None, "wal_checkpoint", "TRUNCATE", |_| Ok(())).unwrap();
        conn.pragma_update_and_check(None, "wal_autocheckpoint", 0, |_| Ok(())).unwrap();
        for (id, name) in [(MINING, "Japanese\u{1f}Mining"), (HISTORY, "歴史")] {
            conn.execute("INSERT INTO decks VALUES (?1, ?2, 0, 0, x'', x'')", params![id, name]).unwrap();
        }
        Self { folder, conn }
    }

    pub fn folder(&self) -> &Path {
        self.folder.path()
    }

    /// Adds a card with a note of its own.
    pub fn card(&self, id: i64, deck: i64, (kind, queue): (i64, i64)) {
        self.conn
            .execute(
                "INSERT INTO cards VALUES (?1, ?1 + 1000, ?2, 0, 0, 0, ?3, ?4, 0, 0, 0, 0, 0, 0, 0, 0, 0, '')",
                params![id, deck, kind, queue],
            )
            .unwrap();
    }

    #[allow(dead_code)]
    pub fn note_type(&self, id: i64, name: &str, fields: &[&str]) {
        self.conn.execute("INSERT INTO notetypes VALUES (?1, ?2, 0, 0, x'')", params![id, name]).unwrap();
        for (ord, field) in fields.iter().enumerate() {
            let add = "INSERT INTO fields VALUES (?1, ?2, ?3, x'')";
            self.conn.execute(add, params![id, ord as i64, field]).unwrap();
        }
    }

    /// Adds a note. The one of a card has its ID and 1000 more.
    #[allow(dead_code)]
    pub fn note(&self, id: i64, note_type: i64, fields: &[&str]) {
        let add = "INSERT INTO notes VALUES (?1, '', ?2, 0, 0, '', ?3, '', 0, 0, '')";
        self.conn.execute(add, params![id, note_type, fields.join("\u{1f}")]).unwrap();
    }

    /// Adds a row to the review history: when, which card, the rating, how
    /// many seconds it was open, and Anki's type.
    pub fn review(&self, at: &str, card: i64, rating: i64, seconds: i64, kind: i64) {
        let id = at.parse::<DateTime<Utc>>().unwrap().timestamp_millis();
        self.conn
            .execute(
                "INSERT INTO revlog VALUES (?1, ?2, 0, ?3, 1, 1, 2500, ?4, ?5)",
                params![id, card, rating, seconds * 1000, kind],
            )
            .unwrap();
    }
}
