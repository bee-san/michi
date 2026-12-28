//! What apps recorded, as Michi remembers it (`app_records`): enough to work
//! out sessions again when a few more lines come, and none of the text
//! (`lines.rs` keeps that, if they want it).

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use rusqlite::{Connection, params};

use crate::ingest::Batch;
use crate::model::IngestSource;

/// Microseconds in a second and in a millisecond.
pub const SECOND: i64 = 1_000_000;
pub const MILLISECOND: i64 = 1_000;

/// One line, page, episode or card.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Record {
    pub id: String,
    /// `line`, `page`, `episode`, `card`, `break` or `subtitles`.
    pub kind: String,
    pub work: String,
    /// Unix microseconds, like `length` and `counted`.
    pub at: i64,
    pub length: i64,
    pub counted: i64,
    pub chars: i64,
    pub lines: i64,
    pub cards: i64,
    pub sitting: Option<String>,
    pub offset: Option<i32>,
}

pub fn moment(us: i64) -> DateTime<Utc> {
    DateTime::from_timestamp_micros(us).unwrap_or_default()
}

/// A game, book or show.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Work {
    pub title: String,
    pub kind: String,
}

pub type Works = HashMap<String, Work>;

/// Everything read from what an app sent.
#[derive(Debug, Default)]
pub struct Found {
    pub records: Vec<Record>,
    pub works: Works,
    /// Names from lines, for works whose own row hasn't come.
    pub names: Works,
    /// IDs of rows that are there but don't count, or no longer do.
    pub gone: Vec<String>,
    pub problems: Vec<String>,
}

/// Remembers what was found.
///
/// Rows add to what is there. A file that is everything the app has also takes
/// away what is no longer in it, from its first record on. What is older
/// stays: an app that starts again with an empty file takes nothing with it.
///
/// A record knows the last token it came with. Without one it is still the
/// same record, and it stays with the device it had.
pub fn store(conn: &Connection, source: IngestSource, batch: &Batch, found: &Found) -> rusqlite::Result<()> {
    let mut put = conn.prepare_cached(
        "INSERT INTO app_records (source, id, kind, device_id, work, at_us, length_us, counted_us, chars, lines,
             cards, sitting, utc_offset_min)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
         ON CONFLICT (source, id) DO UPDATE SET (kind, device_id, work, at_us, length_us, counted_us, chars,
             lines, cards, sitting, utc_offset_min) = (excluded.kind, coalesce(excluded.device_id, device_id),
             excluded.work, excluded.at_us, excluded.length_us, excluded.counted_us, excluded.chars,
             excluded.lines, excluded.cards, excluded.sitting, excluded.utc_offset_min)",
    )?;
    for record in &found.records {
        put.execute(params![
            source,
            record.id,
            record.kind,
            batch.device_id,
            record.work,
            record.at,
            record.length,
            record.counted,
            record.chars,
            record.lines,
            record.cards,
            record.sitting,
            record.offset,
        ])?;
    }
    let mut drop = conn.prepare_cached("DELETE FROM app_records WHERE source = ?1 AND id = ?2")?;
    for id in &found.gone {
        drop.execute(params![source, id])?;
    }
    if batch.is_everything(source)
        && let Some(first) = found.records.iter().map(|record| record.at).min()
    {
        let sent: HashSet<&str> = found.records.iter().map(|record| record.id.as_str()).collect();
        let there: Vec<String> = conn
            .prepare_cached(
                "SELECT id FROM app_records
                 WHERE source = ?1 AND (?2 IS NULL OR device_id = ?2) AND at_us >= ?3",
            )?
            .query_map(params![source, batch.device_id, first], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        for id in there.iter().filter(|id| !sent.contains(id.as_str())) {
            drop.execute(params![source, id])?;
        }
    }
    let put_work = |works: &Works, conflict: &str| -> rusqlite::Result<()> {
        let mut put = conn.prepare_cached(&format!(
            "INSERT INTO app_works (source, id, title, kind) VALUES (?1, ?2, ?3, ?4) ON CONFLICT DO {conflict}"
        ))?;
        for (id, work) in works {
            put.execute(params![source, id, work.title, work.kind])?;
        }
        Ok(())
    };
    put_work(&found.works, "UPDATE SET (title, kind) = (excluded.title, excluded.kind)")?;
    // A name also helps a work that has a row but no title in it.
    put_work(&found.names, "UPDATE SET title = excluded.title WHERE title = ''")
}

/// Everything remembered from an app, oldest first.
pub fn records(conn: &Connection, source: IngestSource) -> rusqlite::Result<Vec<Record>> {
    conn.prepare_cached(
        "SELECT id, kind, work, at_us, length_us, counted_us, chars, lines, cards, sitting, utc_offset_min
         FROM app_records WHERE source = ?1 ORDER BY at_us, rowid",
    )?
    .query_map([source], |row| {
        Ok(Record {
            id: row.get(0)?,
            kind: row.get(1)?,
            work: row.get(2)?,
            at: row.get(3)?,
            length: row.get(4)?,
            counted: row.get(5)?,
            chars: row.get(6)?,
            lines: row.get(7)?,
            cards: row.get(8)?,
            sitting: row.get(9)?,
            offset: row.get(10)?,
        })
    })?
    .collect()
}

pub fn works(conn: &Connection, source: IngestSource) -> rusqlite::Result<Works> {
    conn.prepare_cached("SELECT id, title, kind FROM app_works WHERE source = ?1")?
        .query_map([source], |row| Ok((row.get(0)?, Work { title: row.get(1)?, kind: row.get(2)? })))?
        .collect()
}
