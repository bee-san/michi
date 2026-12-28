//! Telly, the anime player: one row for each sitting with an episode, and one
//! for each card (`src-tauri/src/log.rs` in bee-san/telly).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use rusqlite::Connection;
use serde_json::json;

use super::gsm;
use super::records::{self, Found, MILLISECOND, Record, SECOND, Work};
use super::runs::{self, Run, Shown};
use super::tables::{App, Table, Tables};
use crate::error::Result;
use crate::ingest::{Batch, Report};
use crate::model::{Entry, IngestSource, Source};

const APP: App = App {
    name: "Telly",
    file: "telly-log.sqlite",
    tables: &[
        Table {
            name: "episodes_played",
            needs: &["id", "show_title", "episode", "started_at", "ended_at", "seconds", "lines", "chars"],
            takes: &[],
            optional: false,
        },
        Table {
            name: "cards_mined",
            needs: &["note_id", "show_title", "episode", "mined_at"],
            takes: &[],
            optional: false,
        },
    ],
};

/// Less playing than this is the wrong episode opened, as in Tidepool.
const SHORTEST: i64 = 30 * SECOND;

pub fn read(conn: &Connection, batch: &Batch) -> Result<Report> {
    let tables = Tables::open(batch, &APP)?;
    let mut found = Found::default();
    let mut works = Vec::new();
    // Cards know the show by its title only.
    let mut work = |title: &str, episode: i64| {
        let id = format!("{title}#{episode}");
        works.push((id.clone(), Work { title: title.to_owned(), kind: episode.to_string() }));
        id
    };
    let episodes = tables.read("episodes_played", &mut found.problems, |row| {
        let (start, end) = (row.at("started_at", MILLISECOND)?, row.at("ended_at", MILLISECOND)?);
        if end < start {
            return Err("It ends before it starts.".into());
        }
        Ok(Record {
            // Telly numbers from 1 again on another device or after a fresh
            // start, so the number alone isn't enough.
            id: format!("episode:{}@{}", row.id("id")?, start / MILLISECOND),
            kind: "episode".into(),
            work: work(row.text("show_title"), row.whole("episode")?),
            at: start,
            length: end - start,
            counted: row.length("seconds", SECOND)?,
            chars: row.count("chars")?,
            lines: row.count("lines")?,
            ..Record::default()
        })
    })?;
    let mut cards = tables.read("cards_mined", &mut found.problems, |row| {
        Ok(Record {
            id: format!("card:{}", row.id("note_id")?),
            kind: "card".into(),
            work: work(row.text("show_title"), row.whole("episode")?),
            at: row.at("mined_at", MILLISECOND)?,
            cards: 1,
            ..Record::default()
        })
    })?;
    // A note that was finished twice is one card, made the first time.
    cards.sort_by(|a, b| (&a.id, a.at).cmp(&(&b.id, b.at)));
    cards.dedup_by(|again, first| again.id == first.id);
    found.records = episodes;
    found.records.extend(cards);
    found.works = works.into_iter().collect();
    records::store(conn, IngestSource::Telly, batch, &found)?;

    let mut report = rebuild(conn, batch)?;
    report.problems = found.problems;
    gsm::rebuild(conn, batch)?;
    Ok(report)
}

fn rebuild(conn: &Connection, batch: &Batch) -> anyhow::Result<Report> {
    let records = records::records(conn, IngestSource::Telly)?;
    let mut runs: Vec<Run> = records
        .iter()
        .filter(|record| record.kind == "episode")
        .map(|record| Run {
            key: Some(format!("telly:{}", record.id)),
            work: record.work.clone(),
            start: record.at,
            end: record.at + record.length,
            // Never more than it lasted.
            counted: record.counted.min(record.length),
            chars: record.chars,
            lines: record.lines,
            cards: 0,
        })
        .filter(|run| run.counted >= SHORTEST)
        .collect();
    runs::add_cards(&mut runs, records.iter().filter(|record| record.kind == "card"), Source::Telly);
    let works = records::works(conn, IngestSource::Telly)?;
    runs::write(conn, batch, Source::Telly, &works, runs, |work| {
        let show = if work.title.is_empty() { APP.name } else { &work.title };
        Shown {
            activity: "watching",
            title: format!("{show}, episode {}", work.kind),
            detail: Some(json!({ "show": show, "episode": work.kind })),
        }
    })
}

/// The cards that Telly finished on notes that are more than a day older: it
/// put a picture and sound on cards that were there already. A note's ID is
/// the millisecond it was made, so Anki isn't asked. A note whose ID says
/// nothing counts as mined. With the ID of the record, its title as in the log,
/// and when, in microseconds.
fn on_old_notes(conn: &Connection) -> rusqlite::Result<Vec<(String, String, i64)>> {
    conn.prepare_cached(
        "SELECT app_records.id, app_works.title || ', episode ' || app_works.kind, at_us
         FROM app_records JOIN app_works ON app_works.source = app_records.source AND app_works.id = work
         WHERE app_records.source = 'telly' AND app_records.kind = 'card'
           AND CAST(substr(app_records.id, 6) AS INTEGER) > 1000000000000
           AND at_us / 1000 - CAST(substr(app_records.id, 6) AS INTEGER) > 86400000",
    )?
    .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
    .collect()
}

/// Takes the cards on old notes out of the entries, and gives the IDs of the
/// entries that were nothing else. The database keeps them all.
pub fn leave_out_old_notes(
    conn: &Connection,
    entries: &mut [Arc<Entry>],
) -> rusqlite::Result<HashSet<String>> {
    let old = on_old_notes(conn)?;
    let mut nothing_else = HashSet::new();
    if old.is_empty() {
        return Ok(nothing_else);
    }
    let mut by_key = HashMap::new();
    let mut sittings: HashMap<String, Vec<usize>> = HashMap::new();
    for (index, entry) in entries.iter().enumerate() {
        let sent = entry.source == Source::Telly && entry.via.is_none() && !entry.edited;
        let Some(key) = entry.source_key.as_deref().filter(|_| sent) else { continue };
        if key.starts_with("telly:card:") {
            by_key.insert(key.to_owned(), index);
        } else {
            sittings.entry(entry.title.clone()).or_default().push(index);
        }
    }
    for (id, title, at) in old {
        if let Some(&index) = by_key.get(&format!("telly:{id}")) {
            Arc::make_mut(&mut entries[index]).cards_mined = 0;
            nothing_else.insert(entries[index].id.clone());
            continue;
        }
        // One finished during a sitting is in that sitting's number, as in
        // `runs::add_cards`.
        let last = sittings
            .get(&title)
            .into_iter()
            .flatten()
            .copied()
            .filter(|&index| entries[index].start_at.timestamp_micros() <= at)
            .max_by_key(|&index| entries[index].start_at);
        if let Some(index) = last {
            let entry = &mut entries[index];
            let end = entry.end_at.map_or(at, |end| end.timestamp_micros());
            if at < end + runs::CARD_WAITS {
                Arc::make_mut(entry).cards_mined = (entry.cards_mined - 1).max(0);
            }
        }
    }
    Ok(nothing_else)
}
