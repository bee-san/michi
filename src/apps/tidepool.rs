//! Tidepool, the activity tracker on their PC. It has a log like Michi's, so its
//! entries are copied as they are, with `via` set. Some of them are copies of
//! what GSM, Telly, Gromit Reader or Anki recorded: `copies.rs` hides those
//! where Michi has the original. The tables are in Tidepool's `db.rs`.

use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::{Connection, params};
use serde_json::{Map, Value};

use super::records::{self, Found, Record, SECOND, Work, moment};
use super::tables::{App, Row, Table, Tables};
use crate::copies::TIDEPOOL;
use crate::days::{Calendar, day_at_offset};
use crate::db;
use crate::entries::Outcome;
use crate::error::Result;
use crate::ingest::{Batch, Report, amount};
use crate::model::{Activity, Entry, Hidden, IngestSource, Source, new_id, utc_text};

const APP: App = App {
    name: "Tidepool",
    file: "tidepool.db",
    tables: &[
        Table {
            name: "log_entries",
            needs: &[
                "id",
                "activity_id",
                "title",
                "start_at",
                "end_at",
                "utc_offset_min",
                "seconds",
                "source",
                "detail",
                "hidden",
                "source_key",
            ],
            // Rows as JSON can name the activity.
            takes: &["activity"],
            optional: false,
        },
        Table { name: "activities", needs: &["id", "name", "builtin"], takes: &[], optional: false },
        Table {
            name: "subtitle_counts",
            needs: &["id", "site", "video_id", "title", "minute_at", "utc_offset_min", "chars", "lines"],
            takes: &[],
            optional: true,
        },
    ],
};

/// An activity as Tidepool has it.
#[derive(Clone)]
struct Named {
    name: String,
    builtin: String,
}

pub fn read(conn: &Connection, batch: &Batch) -> Result<Report> {
    let tables = Tables::open(batch, &APP)?;
    let calendar = db::calendar(conn)?;
    let mut report = Report::default();
    let sent: HashMap<String, Named> = tables
        .read("activities", &mut report.problems, |row| {
            Ok((row.id("id")?, Named { name: row.text("name").into(), builtin: row.text("builtin").into() }))
        })?
        .into_iter()
        .collect();
    let mut gone = Vec::new();
    let rows = tables.read("log_entries", &mut report.problems, |row| {
        // GSM's, Telly's and Gromit's entries get a new ID whenever Tidepool
        // works a day out again. Their own key stays.
        let key = match row.text("source_key") {
            "" => row.id("id")?,
            key => key.to_owned(),
        };
        let key = format!("{TIDEPOOL}:{key}");
        if row.count("hidden")? != 0 {
            gone.push(key);
            return Ok(None);
        }
        // A timer that is still running comes when it has stopped.
        if row.value("end_at").is_null() {
            return Ok(None);
        }
        let activity = match row.text("activity") {
            "" => sent.get(&row.id("activity_id")?).cloned(),
            name => Some(Named { name: name.into(), builtin: name.into() }),
        };
        let activity = activity
            .filter(|activity| !activity.name.is_empty())
            .ok_or("Its activity isn’t known. Send its name as “activity”.")?;
        Ok(Some((activity, entry(row, batch, &calendar, key)?)))
    })?;

    let mut all = db::activities(conn)?;
    let mut seen = HashSet::new();
    let mut first: Option<DateTime<Utc>> = None;
    let mut take_over = conn.prepare_cached(
        "UPDATE entries SET device_id = ?2 WHERE source_key = ?1 AND ?2 IS NOT NULL AND device_id IS NOT ?2",
    )?;
    for (activity, mut entry) in rows.into_iter().flatten() {
        entry.activity_id = activity_id(conn, &mut all, &activity)?;
        report.put(conn, &entry)?;
        first = Some(first.map_or(entry.start_at, |first| first.min(entry.start_at)));
        let key = entry.source_key.unwrap_or_default();
        take_over.execute(params![key, batch.device_id])?;
        seen.insert(key);
    }
    drop_entries(conn, batch, &mut report, &gone, first, &seen)?;

    let mut subtitles = Found::default();
    let mut works = Vec::new();
    subtitles.records = tables.read("subtitle_counts", &mut report.problems, |row| {
        let work = format!("{}:{}", row.text("site"), row.id("video_id")?);
        works.push((work.clone(), Work { title: row.text("title").into(), kind: row.text("site").into() }));
        Ok(Record {
            id: format!("subtitles:{}", row.id("id")?),
            kind: "subtitles".into(),
            work,
            at: row.instant("minute_at")?.timestamp_micros(),
            chars: row.count("chars")?,
            lines: row.count("lines")?,
            offset: offset(row)?,
            ..Record::default()
        })
    })?;
    subtitles.works = works.into_iter().collect();
    records::store(conn, IngestSource::Tidepool, batch, &subtitles)?;
    let characters = write_day_chars(conn, &calendar, &mut report)?;

    let (number, last): (i64, Option<DateTime<Utc>>) = conn.query_row(
        "SELECT count(*), max(start_at) FROM entries WHERE via = ?1 AND hidden <> ?2",
        params![TIDEPOOL, Hidden::Deleted],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    report.note = Some(format!(
        "{}{}. {} of subtitles.",
        amount(number, "entry", "entries"),
        last.map_or(String::new(), |last| format!(", the last one on {}", calendar.day_of(last))),
        amount(characters, "character", "characters"),
    ));
    Ok(report)
}

fn offset(row: &Row) -> std::result::Result<Option<i32>, String> {
    if row.value("utc_offset_min").is_null() {
        return Ok(None);
    }
    match row.whole("utc_offset_min")? {
        offset @ -720..=840 => Ok(Some(offset as i32)),
        offset => Err(format!("“utc_offset_min” is {offset}, which is no place on Earth.")),
    }
}

fn entry(row: &Row, batch: &Batch, calendar: &Calendar, key: String) -> std::result::Result<Entry, String> {
    let (start, end) = (row.instant("start_at")?, row.instant("end_at")?);
    if end < start {
        return Err("It ends before it starts.".into());
    }
    let length = (end - start).num_milliseconds() as f64 / 1000.0;
    let seconds = match row.value("seconds") {
        Value::Null => length,
        _ => (row.length("seconds", SECOND)? as f64 / SECOND as f64).min(length),
    };
    let source = Source::parse(row.text("source"))
        .ok_or_else(|| format!("Michi doesn’t know the source “{}”.", row.text("source")))?;
    let detail = match row.value("detail") {
        Value::String(text) => serde_json::from_str(text).unwrap_or(Value::Null),
        other => other.clone(),
    };
    let number = |name: &str| detail[name].as_i64().unwrap_or(0).max(0);
    // What has a column of its own is left out.
    let rest: Map<String, Value> = ["from", "reviews", "note"]
        .into_iter()
        .filter(|name| !detail[*name].is_null() && detail[*name] != 0)
        .map(|name| (name.to_owned(), detail[name].clone()))
        .collect();
    Ok(Entry {
        id: new_id(),
        activity_id: String::new(),
        title: row.text("title").to_owned(),
        start_at: start,
        end_at: Some(end),
        utc_offset_min: offset(row)?.unwrap_or_else(|| calendar.offset_at(start)),
        seconds: Some(seconds),
        chars: number("chars"),
        lines: number("lines"),
        cards_mined: number("mined"),
        source,
        via: Some(TIDEPOOL.to_owned()),
        device_id: batch.device_id.clone(),
        detail: (!rest.is_empty()).then_some(Value::Object(rest)),
        edited: false,
        hidden: Hidden::No,
        source_key: Some(key),
        updated_at: batch.now,
    })
}

/// The activity in Michi: the same built-in one, or one with the same name. If
/// there is none, it is added.
fn activity_id(conn: &Connection, all: &mut Vec<Activity>, sent: &Named) -> rusqlite::Result<String> {
    let found = all
        .iter()
        .find(|activity| activity.builtin.as_deref() == Some(&sent.builtin))
        .or_else(|| all.iter().find(|activity| activity.name.eq_ignore_ascii_case(&sent.name)));
    if let Some(activity) = found {
        return Ok(activity.id.clone());
    }
    let id = db::add_activity(conn, &sent.name, None)?;
    *all = db::activities(conn)?;
    Ok(id)
}

/// Takes away the entries Tidepool no longer counts: the hidden ones (`gone`),
/// and those that a file has no more, from its first entry on. A file with a
/// token says nothing about another device's. Theirs stay.
fn drop_entries(
    conn: &Connection,
    batch: &Batch,
    report: &mut Report,
    gone: &[String],
    first: Option<DateTime<Utc>>,
    seen: &HashSet<String>,
) -> rusqlite::Result<()> {
    let mut drop = conn.prepare_cached(
        "DELETE FROM entries WHERE source_key = ?1 AND via = ?2 AND edited = 0 AND hidden <> ?3",
    )?;
    let mut missing: Vec<String> = Vec::new();
    if batch.is_everything(IngestSource::Tidepool)
        && let Some(first) = first
    {
        missing = conn
            .prepare_cached(
                "SELECT source_key FROM entries
                 WHERE via = ?1 AND (?2 IS NULL OR device_id = ?2) AND start_at >= ?3",
            )?
            .query_map(params![TIDEPOOL, batch.device_id, utc_text(first)], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        missing.retain(|key| !seen.contains(key));
    }
    for key in gone.iter().chain(&missing) {
        report.counts.updated += drop.execute(params![key, TIDEPOOL, Hidden::Deleted])? as u32;
    }
    Ok(())
}

/// Puts the subtitles on the right days again, after another rollover hour.
pub fn settle_day_chars(conn: &Connection) -> anyhow::Result<()> {
    write_day_chars(conn, &db::calendar(conn)?, &mut Report::default())?;
    Ok(())
}

/// Adds the subtitles up for each day. They have no time of their own: that is
/// in the entries for YouTube and Netflix. Gives all characters.
fn write_day_chars(conn: &Connection, calendar: &Calendar, report: &mut Report) -> rusqlite::Result<i64> {
    let mut days: BTreeMap<NaiveDate, (i64, i64)> = BTreeMap::new();
    for minute in records::records(conn, IngestSource::Tidepool)? {
        let at = moment(minute.at);
        let day = match minute.offset {
            // They were somewhere the time zone history doesn't say.
            Some(offset) if offset != calendar.offset_at(at) => {
                day_at_offset(at, offset, calendar.rollover())
            }
            _ => calendar.day_of(at),
        };
        let day = days.entry(day).or_default();
        *day = (day.0 + minute.chars, day.1 + minute.lines);
    }
    let old: BTreeMap<NaiveDate, (i64, i64)> = conn
        .prepare_cached("SELECT day, chars, lines FROM day_chars WHERE source = ?1")?
        .query_map([TIDEPOOL], |row| Ok((row.get(0)?, (row.get(1)?, row.get(2)?))))?
        .collect::<rusqlite::Result<_>>()?;
    for (day, (chars, lines)) in &days {
        let outcome = match old.get(day) {
            None => Outcome::Added,
            Some(old) if old == &(*chars, *lines) => Outcome::Skipped,
            Some(_) => Outcome::Updated,
        };
        report.counts.add(outcome);
        conn.prepare_cached(
            "INSERT OR REPLACE INTO day_chars (day, source, chars, lines) VALUES (?1, ?2, ?3, ?4)",
        )?
        .execute(params![day, TIDEPOOL, chars, lines])?;
    }
    for day in old.keys().filter(|day| !days.contains_key(day)) {
        conn.execute("DELETE FROM day_chars WHERE day = ?1 AND source = ?2", params![day, TIDEPOOL])?;
        report.counts.updated += 1;
    }
    Ok(days.values().map(|day| day.0).sum())
}
