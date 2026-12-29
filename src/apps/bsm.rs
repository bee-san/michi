//! LearnFromGames Desktop: one row for each line of a visual novel or game, and
//! one for each card. Its lines are read the way LearnFromGames' are
//! (`src/apps/lfg.rs`), since it has no statistics of its own.

use std::collections::HashMap;

use chrono::NaiveDate;
use rusqlite::{Connection, OptionalExtension};

use super::gsm::characters_of;
use super::lfg;
use super::records::{self, Found, MILLISECOND, Record, SECOND, Work, Works, moment};
use super::runs::{self, Shown};
use super::tables::{App, Row, Table, Tables};
use crate::days::DayFinder;
use crate::db;
use crate::error::Result;
use crate::ingest::{Batch, Report};
use crate::model::{IngestSource, Source};
use crate::words::Reading;

const APP: App = App {
    name: "LearnFromGames Desktop",
    file: "bsm.db",
    tables: &[
        Table {
            name: "game_lines",
            needs: &["id", "timestamp", "game_id"],
            takes: &["line_text", "chars", "kanji", "game_name", "note_ids"],
            optional: false,
        },
        Table { name: "games", needs: &["id", "title_original"], takes: &[], optional: false },
        Table {
            name: "cards",
            needs: &["id", "line_id", "state", "created_at"],
            takes: &["game_id"],
            optional: false,
        },
    ],
};

fn name_of(line: &Row) -> Work {
    Work { title: line.text("game_name").to_owned(), kind: String::new() }
}

fn games(tables: &Tables, problems: &mut Vec<String>) -> Result<Works> {
    let read = |row: &Row| {
        Ok((row.id("id")?, Work { title: row.text("title_original").to_owned(), kind: String::new() }))
    };
    Ok(tables.read("games", problems, read)?.into_iter().collect())
}

/// Counts the words of a file and nothing else. Gives the games, and what the
/// lines call them.
pub fn words(batch: &Batch, reading: &mut Reading, problems: &mut Vec<String>) -> Result<(Works, Works)> {
    let tables = Tables::open(batch, &APP)?;
    let mut names = Works::new();
    tables.read("game_lines", problems, |row| {
        let game = row.id("game_id")?;
        reading.line(
            &row.id("id")?,
            &game,
            moment(row.at("timestamp", SECOND)?),
            row.text("line_text"),
            row.text("kanji"),
        )?;
        names.insert(game, name_of(row));
        Ok(())
    })?;
    Ok((games(&tables, problems)?, names))
}

pub fn read(conn: &Connection, batch: &Batch) -> Result<Report> {
    let tables = Tables::open(batch, &APP)?;
    let mut found = Found::default();
    let mut reading = Reading::new(conn, IngestSource::Bsm, batch)?;
    let (names, gone) = (&mut found.names, &mut found.gone);
    // The game of each line in this batch, for the cards that come with it.
    let mut games: HashMap<String, String> = HashMap::new();
    let lines = tables.read("game_lines", &mut found.problems, |row| {
        let (id, game) = (row.id("id")?, row.id("game_id")?);
        let at = row.at("timestamp", SECOND)?;
        let line = Record {
            id: format!("line:{id}"),
            kind: "line".into(),
            work: game.clone(),
            at,
            chars: characters_of(row)?,
            lines: 1,
            ..Record::default()
        };
        games.insert(id.clone(), game.clone());
        reading.line(&id, &game, moment(at), row.text("line_text"), row.text("kanji"))?;
        names.insert(game, name_of(row));
        Ok(Some(line))
    })?;
    let mut known = conn.prepare_cached("SELECT work FROM app_records WHERE source = 'bsm' AND id = ?1")?;
    let cards = tables.read("cards", &mut found.problems, |row| {
        let at = row.at("created_at", MILLISECOND)?;
        let id = format!("card:{}@{}", row.id("id")?, at / MILLISECOND);
        let line = row.id("line_id")?;
        let game = match games.get(&line) {
            Some(game) => game.clone(),
            // The line came earlier, or it was deleted in the app.
            None => known
                .query_row([format!("line:{line}")], |row| row.get(0))
                .optional()
                .map_err(|error| format!("Its line can’t be looked up: {error}."))?
                .or_else(|| row.id("game_id").ok())
                .unwrap_or_default(),
        };
        // A card that failed or was refused never got to Anki. One that was
        // updated was there before.
        let made = !matches!(row.text("state"), "failed" | "refused" | "updated");
        if made {
            Ok(Some(Record { id, kind: "card".into(), work: game, at, cards: 1, ..Record::default() }))
        } else {
            gone.push(id);
            Ok(None)
        }
    })?;
    found.records = lines.into_iter().chain(cards).flatten().collect();
    found.works = self::games(&tables, &mut found.problems)?;
    records::store(conn, IngestSource::Bsm, batch, &found)?;
    reading.store(conn, &found.works, &found.names)?;

    let mut report = rebuild(conn, batch)?;
    report.problems = found.problems;
    Ok(report)
}

fn rebuild(conn: &Connection, batch: &Batch) -> anyhow::Result<Report> {
    let (mut lines, cards): (Vec<_>, Vec<_>) =
        records::records(conn, IngestSource::Bsm)?.into_iter().partition(|record| record.kind == "line");
    let credits = lfg::credits(&mut lines);
    let calendar = db::calendar(conn)?;
    let mut finder = DayFinder::new(&calendar);
    let days: Vec<NaiveDate> = lines.iter().map(|line| finder.day(moment(line.at))).collect();
    let lines: Vec<&Record> = lines.iter().collect();
    let (mut found, mut from) = (Vec::new(), 0);
    for day in days.chunk_by(|a, b| a == b) {
        let to = from + day.len();
        found.extend(runs::join_lone_lines(runs::runs(&lines[from..to], &credits[from..to])));
        from = to;
    }
    runs::add_cards(&mut found, cards.iter(), Source::Bsm);
    let works = records::works(conn, IngestSource::Bsm)?;
    runs::write(conn, batch, Source::Bsm, &works, found, |work| Shown {
        activity: "visual_novels",
        title: if work.title.is_empty() { APP.name.into() } else { work.title.clone() },
        detail: None,
    })
}
