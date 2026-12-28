//! Reading data from other apps. `anki.rs` and `apps.rs` have the readers.
//! This has what they share: what a reader is given, the record of
//! each run, which `/ingest/status` and Settings show, and in [`entries::put`]
//! the rule that reading something twice adds nothing.

use std::path::PathBuf;

use chrono::{DateTime, Utc};
use rusqlite::{Connection, params};
use serde_json::Value;
use tempfile::TempPath;

use crate::apps::{bsm, gromit, gsm, lfg, telly, tidepool};
use crate::entries::{self, Outcome};
use crate::error;
use crate::model::{Entry, IngestSource, new_id, utc_text};
use crate::{anki, copies};

/// What was sent to `/ingest/{source}`.
pub struct Batch {
    pub payload: Payload,
    /// Empty if it came without a token.
    pub device_id: Option<String>,
    pub now: DateTime<Utc>,
    /// The dictionary for counting words. Without one, none are counted.
    pub words: Option<PathBuf>,
}

impl Batch {
    /// Whether this is all that an app has, so that what isn't in it can go.
    ///
    /// Rows are only news. A file is everything, but only from one device. If
    /// the app also runs on phones, a file without a token doesn't say which
    /// one it is from, and could take away what another one has sent.
    pub fn is_everything(&self, source: IngestSource) -> bool {
        matches!(self.payload, Payload::File(_)) && (self.device_id.is_some() || !source.is_on_phones())
    }
}

pub enum Payload {
    /// An empty body: read the source from where it is.
    Nothing,
    Rows(Vec<Value>),
    /// The app's SQLite file. It is deleted after the run.
    File(TempPath),
    /// Anki's collection, which Michi copied from the sync server itself.
    Copy(anki::Copy),
}

/// Reads what was sent into the database. It runs in a transaction, so an
/// error leaves nothing behind. One bad row is no error: it goes into
/// [`Report::problems`], and the others still go in.
pub type Reader = fn(&Connection, &Batch) -> error::Result<Report>;

/// The reader for a source. Tests have sources without one.
pub fn reader(source: IngestSource) -> Option<Reader> {
    match source {
        IngestSource::Anki => Some(anki::read),
        IngestSource::Gsm => Some(gsm::read),
        IngestSource::Telly => Some(telly::read),
        IngestSource::Lfg => Some(lfg::read),
        IngestSource::Gromit => Some(gromit::read),
        IngestSource::Tidepool => Some(tidepool::read),
        IngestSource::Bsm => Some(bsm::read),
    }
}

/// The most sentences about rows that couldn't be read.
const MOST_PROBLEMS: usize = 50;

/// What a run did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Counts {
    pub added: u32,
    pub updated: u32,
    pub skipped: u32,
}

impl Counts {
    pub fn add(&mut self, outcome: Outcome) {
        *match outcome {
            Outcome::Added => &mut self.added,
            Outcome::Updated => &mut self.updated,
            Outcome::Skipped => &mut self.skipped,
        } += 1;
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Report {
    pub counts: Counts,
    /// A sentence for each row that couldn't be read.
    pub problems: Vec<String>,
    /// What the source has now, in a sentence for Settings and the log.
    pub note: Option<String>,
}

impl Report {
    /// Puts an entry into the log and counts what that did.
    pub fn put(&mut self, conn: &Connection, entry: &Entry) -> anyhow::Result<()> {
        self.counts.add(entries::put(conn, entry)?);
        Ok(())
    }
}

/// “1 card”, “1,234 cards”.
pub fn amount(number: i64, one: &str, more: &str) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    format!("{text} {}", if number == 1 { one } else { more })
}

/// Runs a reader and records how it went.
pub fn run(
    conn: &mut Connection,
    source: IngestSource,
    reader: Reader,
    batch: &Batch,
) -> error::Result<Report> {
    let run = start_run(conn, source)?;
    let result = read(conn, reader, batch);
    finish_run(conn, &run, result.as_ref().map_err(|error| error.message.as_str()))?;
    result
}

fn read(conn: &mut Connection, reader: Reader, batch: &Batch) -> error::Result<Report> {
    let tx = conn.transaction()?;
    let mut report = reader(&tx, batch)?;
    copies::settle(&tx, batch.now)?;
    tx.commit()?;
    report.problems = few(report.problems);
    Ok(report)
}

/// As many problems as somebody reads, and how many more there are.
pub fn few(mut problems: Vec<String>) -> Vec<String> {
    let more = problems.len().saturating_sub(MOST_PROBLEMS);
    if more > 0 {
        problems.truncate(MOST_PROBLEMS);
        problems.push(format!("{} like these.", amount(more as i64, "more row", "more rows")));
    }
    problems
}

/// Notes that a source is being read, and returns the run's ID.
pub fn start_run(conn: &Connection, source: IngestSource) -> rusqlite::Result<String> {
    let id = new_id();
    conn.execute(
        "INSERT INTO ingest_runs (id, source, started_at) VALUES (?1, ?2, ?3)",
        params![id, source, utc_text(Utc::now())],
    )?;
    Ok(id)
}

/// Notes how a run ended, on the run and on its source. An error is a
/// sentence that says what happened and what to do.
pub fn finish_run(conn: &mut Connection, run: &str, result: Result<&Report, &str>) -> rusqlite::Result<()> {
    let now = utc_text(Utc::now());
    let counts = result.map(|report| report.counts).unwrap_or_default();
    let error = result.err();
    let detail = result.map_or_else(Some, |report| report.note.as_deref());
    let tx = conn.transaction()?;
    tx.execute(
        "UPDATE ingest_runs SET finished_at = ?2, added = ?3, updated = ?4, skipped = ?5, ok = ?6, error = ?7
         WHERE id = ?1",
        params![run, now, counts.added, counts.updated, counts.skipped, error.is_none(), error],
    )?;
    tx.execute(
        "UPDATE ingest_sources SET last_run_at = ?2, status = ?3, detail = ?4
         WHERE name = (SELECT source FROM ingest_runs WHERE id = ?1)",
        params![run, now, if error.is_none() { "ok" } else { "error" }, detail],
    )?;
    tx.commit()
}

#[cfg(test)]
mod tests {
    use super::amount;

    #[test]
    fn amounts_read_like_text() {
        assert_eq!(amount(0, "review", "reviews"), "0 reviews");
        assert_eq!(amount(1, "entry", "entries"), "1 entry");
        assert_eq!(amount(999, "card", "cards"), "999 cards");
        assert_eq!(amount(292_582, "review", "reviews"), "292,582 reviews");
        assert_eq!(amount(1_000_000, "review", "reviews"), "1,000,000 reviews");
    }
}
