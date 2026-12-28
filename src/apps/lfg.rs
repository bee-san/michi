//! LearnFromGames, the Android app that reads games: one row for each line,
//! and one for each card. The reading time is worked out the way the app's own
//! stats do it (`ReadingStats.kt`).

use std::collections::HashMap;

use chrono::NaiveDate;
use rusqlite::{Connection, OptionalExtension};

use super::gsm::{self, characters_of};
use super::records::{self, Found, MILLISECOND, Record, SECOND, Work, Works, moment};
use super::runs::{self, Credit, Shown};
use super::tables::{App, Row, Table, Tables};
use crate::days::DayFinder;
use crate::db;
use crate::error::Result;
use crate::ingest::{Batch, Report};
use crate::model::{IngestSource, Source};
use crate::words::Reading;

const APP: App = App {
    name: "LearnFromGames",
    file: "lfg.db",
    tables: &[
        Table {
            name: "game_lines",
            needs: &["id", "game_id", "line_text", "timestamp"],
            takes: &["game_name", "language", "source", "interface_text", "chars", "kanji"],
            optional: false,
        },
        Table { name: "games", needs: &["id", "title"], takes: &[], optional: false },
        Table {
            name: "cards",
            needs: &["id", "line_id", "state", "created_at"],
            takes: &["game_id"],
            optional: false,
        },
    ],
};

/// Whether a line, and cards from it, count: not practice, and not another
/// language they learn with the app.
fn is_hers(line: &Row) -> bool {
    let language = line.text("language").to_lowercase();
    let japanese = language.is_empty() || language == "ja" || language.starts_with("ja-");
    japanese && line.text("source") != "practice"
}

/// Menus and name plates, which aren't reading.
fn is_interface(line: &Row) -> std::result::Result<bool, String> {
    Ok(line.count("interface_text")? != 0)
}

fn name_of(line: &Row) -> Work {
    Work { title: line.text("game_name").to_owned(), kind: String::new() }
}

fn games(tables: &Tables, problems: &mut Vec<String>) -> Result<Works> {
    let read =
        |row: &Row| Ok((row.id("id")?, Work { title: row.text("title").to_owned(), kind: String::new() }));
    Ok(tables.read("games", problems, read)?.into_iter().collect())
}

/// Counts the words of a file and nothing else. Gives the games, and what the
/// lines call them.
pub fn words(batch: &Batch, reading: &mut Reading, problems: &mut Vec<String>) -> Result<(Works, Works)> {
    let tables = Tables::open(batch, &APP)?;
    let mut names = Works::new();
    tables.read("game_lines", problems, |row| {
        if is_hers(row) && !is_interface(row)? {
            let game = row.id("game_id")?;
            reading.line(
                &row.id("id")?,
                &game,
                moment(row.at("timestamp", SECOND)?),
                row.text("line_text"),
                row.text("kanji"),
            )?;
            names.insert(game, name_of(row));
        } else {
            reading.take_back(&row.id("id")?);
        }
        Ok(())
    })?;
    Ok((games(&tables, problems)?, names))
}

pub fn read(conn: &Connection, batch: &Batch) -> Result<Report> {
    let tables = Tables::open(batch, &APP)?;
    let mut found = Found::default();
    let mut reading = Reading::new(conn, IngestSource::Lfg, batch)?;
    let (names, gone) = (&mut found.names, &mut found.gone);
    // The game of each line, or `None` if cards from it don't count either.
    let mut games: HashMap<String, Option<String>> = HashMap::new();
    let lines = tables.read("game_lines", &mut found.problems, |row| {
        let (id, game) = (row.id("id")?, row.id("game_id")?);
        let (counts, is_interface) = (is_hers(row), is_interface(row)?);
        let line = Record {
            id: format!("line:{id}"),
            kind: "line".into(),
            work: game.clone(),
            at: row.at("timestamp", SECOND)?,
            chars: characters_of(row)?,
            lines: 1,
            ..Record::default()
        };
        games.insert(id.clone(), counts.then(|| game.clone()));
        if !counts || is_interface {
            reading.take_back(&id);
            gone.push(line.id);
            return Ok(None);
        }
        reading.line(&id, &game, moment(line.at), row.text("line_text"), row.text("kanji"))?;
        names.insert(game, name_of(row));
        Ok(Some(line))
    })?;
    let mut known = conn.prepare_cached("SELECT work FROM app_records WHERE source = 'lfg' AND id = ?1")?;
    let cards = tables.read("cards", &mut found.problems, |row| {
        let at = row.at("created_at", MILLISECOND)?;
        let id = format!("card:{}@{}", row.id("id")?, at / MILLISECOND);
        let line = row.id("line_id")?;
        let game = match games.get(&line) {
            Some(game) => game.clone(),
            // The line came earlier, or it was deleted in the app.
            None => Some(
                known
                    .query_row([format!("line:{line}")], |row| row.get(0))
                    .optional()
                    .map_err(|error| format!("Its line can’t be looked up: {error}."))?
                    .or_else(|| row.id("game_id").ok())
                    .unwrap_or_default(),
            ),
        };
        // An “updated” card was in Anki before. The other two never got there.
        let made = !matches!(row.text("state"), "failed" | "refused" | "updated");
        match game.filter(|_| made) {
            Some(work) => {
                Ok(Some(Record { id, kind: "card".into(), work, at, cards: 1, ..Record::default() }))
            }
            None => {
                gone.push(id);
                Ok(None)
            }
        }
    })?;
    found.records = lines.into_iter().chain(cards).flatten().collect();
    found.works = self::games(&tables, &mut found.problems)?;
    records::store(conn, IngestSource::Lfg, batch, &found)?;
    reading.store(conn, &found.works, &found.names)?;

    let mut report = rebuild(conn, batch)?;
    report.problems = found.problems;
    gsm::rebuild(conn, batch)?;
    Ok(report)
}

fn rebuild(conn: &Connection, batch: &Batch) -> anyhow::Result<Report> {
    let (mut lines, cards): (Vec<_>, Vec<_>) =
        records::records(conn, IngestSource::Lfg)?.into_iter().partition(|record| record.kind == "line");
    let credits = credits(&mut lines);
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
    runs::add_cards(&mut found, cards.iter(), Source::Lfg);
    let works = records::works(conn, IngestSource::Lfg)?;
    runs::write(conn, batch, Source::Lfg, &works, found, |work| Shown {
        activity: "visual_novels",
        title: if work.title.is_empty() { APP.name.into() } else { work.title.clone() },
        detail: None,
    })
}

/// A pace is in units of 64 µs for a character. They start at 1.2 s for one.
const START_PACE: i64 = 18_750;

/// How long each line was read for, in the app's own whole numbers. A line
/// counts until the next one of the same game, but at most 2.5 times what it
/// takes at the pace so far, between 2 seconds and 5 minutes. The pace is
/// learnt over the whole history of a game.
///
/// Lines that were skipped through, three or more long ones in a row under a
/// second each, lose their characters.
pub(super) fn credits(lines: &mut [Record]) -> Vec<Credit> {
    let mut paces: HashMap<&str, i64> = HashMap::new();
    let mut times = Vec::with_capacity(lines.len());
    for (index, line) in lines.iter().enumerate() {
        let next = lines.get(index + 1).filter(|next| next.work == line.work && next.at > line.at);
        let Some(gap) = next.map(|next| (next.at - line.at).min(i64::from(u32::MAX))) else {
            times.push(0);
            continue;
        };
        let pace = paces.entry(&line.work).or_insert(START_PACE);
        let expected = *pace * line.chars;
        times.push(gap.min((expected.saturating_mul(160)).clamp(2 * SECOND, 300 * SECOND)));
        if line.chars >= 5 && (SECOND..=300 * SECOND).contains(&gap) {
            let step = *pace >> 5;
            *pace = if gap >> 6 > expected { *pace + 3 * step } else { *pace - step };
            *pace = (*pace).clamp(32, 0xffff);
        }
    }

    let mut row: Vec<usize> = Vec::new();
    let mut skipping = false;
    for index in 0..lines.len() {
        if times[index] == 0 || times[index] >= SECOND {
            row.clear();
            skipping = false;
        } else if skipping {
            row.push(index);
        } else if lines[index].chars >= 12 {
            row.push(index);
            skipping = row.len() == 3;
        }
        if skipping {
            for index in row.drain(..) {
                (times[index], lines[index].chars) = (0, 0);
            }
        }
    }
    times.into_iter().map(|time| Credit { time, ends: false }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_for(lines: &[(f64, i64, &str)]) -> (Vec<f64>, Vec<i64>) {
        let mut records: Vec<_> = lines
            .iter()
            .map(|(at, chars, game)| Record {
                at: (at * SECOND as f64) as i64,
                chars: *chars,
                work: (*game).to_owned(),
                ..Record::default()
            })
            .collect();
        let credits = credits(&mut records);
        (
            credits.iter().map(|credit| credit.time as f64 / SECOND as f64).collect(),
            records.iter().map(|record| record.chars).collect(),
        )
    }

    #[test]
    fn a_line_counts_until_the_next_one_up_to_what_the_pace_allows() {
        let (seconds, _) = read_for(&[
            (0.0, 10, "a"),
            // At most 2.5 × 1.2 s × 10 characters. That was slow, so the pace
            // goes from 18,750 to 18,750 + 3 × 585 = 20,505 units.
            (100.0, 10, "a"),
            // 10 × 20,505 × 160 µs.
            (200.0, 1, "a"),
            // 22,425 × 160 µs, as the line before was slow too. Then another game.
            (300.0, 10, "a"),
            (310.0, 10, "b"),
            // The same moment: no time between them.
            (315.0, 10, "b"),
            (315.0, 10, "b"),
        ]);
        assert_eq!(seconds, [30.0, 32.808, 3.588, 0.0, 5.0, 0.0, 0.0]);
    }

    #[test]
    fn a_very_long_line_counts_for_five_minutes_at_most() {
        assert_eq!(read_for(&[(0.0, 1_000_000_000, "a"), (4000.0, 1, "a")]).0, [300.0, 0.0]);
    }

    #[test]
    fn lines_that_were_skipped_through_dont_count() {
        let (seconds, chars) = read_for(&[
            (0.0, 20, "a"),
            (10.0, 20, "a"),
            (10.5, 3, "a"),
            (11.0, 20, "a"),
            (11.5, 20, "a"),
            (12.0, 4, "a"),
            (12.5, 20, "a"),
            (20.0, 20, "a"),
        ]);
        // A short line between them doesn't count towards the three.
        assert_eq!(seconds, [10.0, 0.0, 0.5, 0.0, 0.0, 0.0, 7.5, 0.0]);
        assert_eq!(chars, [20, 0, 3, 0, 0, 0, 20, 20]);
    }
}
