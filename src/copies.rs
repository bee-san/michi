//! The first rule for counting each minute once (docs/INGEST.md):
//! the app that made the data wins over Tidepool's copy of it. `totals.rs` has
//! the second one, for time that is left in two entries.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::{Connection, params};

use crate::days::DayFinder;
use crate::db;
use crate::model::{Hidden, Source, utc_text};

/// What `entries.via` holds for everything that came through Tidepool.
pub const TIDEPOOL: &str = "tidepool";

/// Notes days on which Anki's collection has reviews, also if they are all in
/// decks that don't count.
pub fn note_anki_days<'a>(
    conn: &Connection,
    days: impl IntoIterator<Item = &'a NaiveDate>,
) -> rusqlite::Result<()> {
    let mut put = conn.prepare_cached("INSERT OR IGNORE INTO anki_read_days (day) VALUES (?1)")?;
    days.into_iter().try_for_each(|day| put.execute([day]).map(|_| ()))
}

/// Hides Tidepool's entries from GSM, Telly, Gromit Reader and Anki on each day
/// for which the app itself has sent something, and shows them on all others.
/// Runs after every import. An entry they deleted stays deleted.
pub fn settle(conn: &Connection, now: DateTime<Utc>) -> anyhow::Result<()> {
    let copies: Vec<(String, Source, DateTime<Utc>, Hidden)> = conn
        .prepare_cached(
            "SELECT id, source, start_at, hidden FROM entries
             WHERE via = ?1 AND hidden <> ?2 AND source IN ('anki', 'gsm', 'telly', 'gromit')
             ORDER BY start_at",
        )?
        .query_map(params![TIDEPOOL, Hidden::Deleted], |row| row.try_into())?
        .collect::<rusqlite::Result<_>>()?;
    if copies.is_empty() {
        return Ok(());
    }
    let calendar = db::calendar(conn)?;
    let mut direct: HashMap<Source, HashSet<NaiveDate>> = HashMap::new();
    for source in [Source::Gsm, Source::Telly, Source::Gromit] {
        let mut finder = DayFinder::new(&calendar);
        let days = conn
            .prepare_cached(
                "SELECT at_us FROM app_records WHERE source = ?1 AND kind IN ('line', 'page', 'episode')
                 ORDER BY at_us",
            )?
            .query_map([source], |row| row.get(0))?
            .map(|at| Ok(finder.day(DateTime::from_timestamp_micros(at?).unwrap_or_default())))
            .collect::<rusqlite::Result<_>>()?;
        direct.insert(source, days);
    }
    let anki = conn
        .prepare_cached("SELECT day FROM anki_read_days")?
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    direct.insert(Source::Anki, anki);

    let mut finder = DayFinder::new(&calendar);
    let mut change = conn.prepare_cached("UPDATE entries SET hidden = ?2, updated_at = ?3 WHERE id = ?1")?;
    for (id, source, start, hidden) in copies {
        let is_copy = direct[&source].contains(&finder.day(start));
        let right = if is_copy { Hidden::Copy } else { Hidden::No };
        if hidden != right {
            change.execute(params![id, right, utc_text(now)])?;
        }
    }
    Ok(())
}
