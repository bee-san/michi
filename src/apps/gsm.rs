//! GameSentenceMiner: one row for each line of a visual novel or game. The
//! reading time is worked out the way GSM's own stats do it (`rollup.rs` and
//! `sessions.rs` in its `native/gsm-history`), so that a day has the same time
//! here as there.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::sync::LazyLock;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use chrono::NaiveDate;
use flate2::read::ZlibDecoder;
use regex::Regex;
use rusqlite::Connection;
use serde_json::{Value, json};

use super::records::{self, Found, Record, SECOND, Work, Works, moment};
use super::runs::{self, Credit, Shown};
use super::tables::{App, Row, Table, Tables, broken};
use crate::days::DayFinder;
use crate::devices::token_hash;
use crate::error::Result;
use crate::facts::{Facts, Link};
use crate::ingest::{Batch, Report};
use crate::model::{IngestSource, Origin, Source};
use crate::pictures::{self, Picture};
use crate::words::Reading;
use crate::{db, facts, lookup, titles};

const APP: App = App {
    name: "GameSentenceMiner",
    file: "gsm.db",
    tables: &[
        Table {
            name: "game_lines",
            needs: &[
                "id",
                "timestamp",
                "line_text",
                "game_id",
                "game_name",
                "note_ids",
                "screenshot_in_anki",
                "audio_in_anki",
            ],
            takes: &["chars", "kanji"],
            optional: false,
        },
        Table {
            name: "games",
            needs: &["id", "title_original", "type"],
            takes: &[
                "title_romaji",
                "title_english",
                "description",
                "image",
                "genres",
                "links",
                "release_date",
                "character_count",
                "vndb_id",
            ],
            optional: false,
        },
        Table { name: "stats_reading_breaks", needs: &["id", "timestamp"], takes: &[], optional: true },
        Table { name: "mobile_receipts", needs: &["timestamp", "session"], takes: &[], optional: true },
        // Only looked at in a file: see `archived`.
        Table {
            name: "archived_game_days",
            needs: &["game_id", "game_name", "events"],
            takes: &[],
            optional: true,
        },
    ],
};

/// A longer gap between two lines ends a session. This and the numbers below
/// are GSM's.
const SESSION_GAP: i64 = 1800 * SECOND;

/// The most JSON the archive of one day can unpack to.
const LARGEST_ARCHIVE: u64 = 64 << 20;

/// The characters of a line as GSM counts them: no punctuation, symbols or
/// spaces. Telly and Gromit count the same way.
pub fn characters(text: &str) -> i64 {
    static LEFT_OUT: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"[\p{P}\p{S}\p{Z}]+").expect("the pattern is valid"));
    LEFT_OUT.replace_all(text, "").trim().chars().count() as i64
}

/// The characters of a row with a line: counted here, or already by the app if
/// it would rather not send the text.
pub fn characters_of(row: &Row) -> std::result::Result<i64, String> {
    match (row.value("chars"), row.value("line_text")) {
        (Value::Null, Value::Null) => Err("It has neither “line_text” nor “chars”.".into()),
        (Value::Null, _) => Ok(characters(row.text("line_text"))),
        _ => row.count("chars"),
    }
}

/// Cards mined from a line, as GSM counts them.
fn cards(row: &Row) -> i64 {
    let ids = match row.value("note_ids") {
        Value::String(text) => serde_json::from_str(text).unwrap_or(Value::Null),
        other => other.clone(),
    };
    let ids = match ids {
        Value::Array(ids) => ids.len(),
        Value::Object(ids) => ids.len(),
        _ => 0,
    };
    let in_anki = !row.text("screenshot_in_anki").is_empty() || !row.text("audio_in_anki").is_empty();
    if ids > 0 { ids as i64 } else { i64::from(in_anki) }
}

fn game_of(line: &Row) -> String {
    line.id("game_id").unwrap_or_else(|_| format!("name:{}", line.text("game_name")))
}

fn name_of(line: &Row) -> Work {
    Work { title: line.text("game_name").to_owned(), kind: String::new() }
}

fn games(tables: &Tables, problems: &mut Vec<String>) -> Result<Works> {
    let read = |row: &Row| {
        let titles = ["title_original", "title_romaji", "title_english"].map(|name| row.text(name));
        let title = titles.into_iter().find(|title| !title.is_empty()).unwrap_or_default();
        Ok((row.id("id")?, Work { title: title.to_owned(), kind: row.text("type").to_owned() }))
    };
    Ok(tables.read("games", problems, read)?.into_iter().collect())
}

/// Counts the words of a file and nothing else. Gives the games, and what the
/// lines call them. Days that GSM has archived have no text any more.
pub fn words(batch: &Batch, reading: &mut Reading, problems: &mut Vec<String>) -> Result<(Works, Works)> {
    let tables = Tables::open(batch, &APP)?;
    let mut names = Works::new();
    tables.read("game_lines", problems, |row| {
        let game = game_of(row);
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
    let phones: HashMap<i64, String> = tables
        .read("mobile_receipts", &mut found.problems, |row| {
            Ok((row.at("timestamp", SECOND)?, row.id("session")?))
        })?
        .into_iter()
        .collect();
    let mut reading = Reading::new(conn, IngestSource::Gsm, batch)?;
    let names = &mut found.names;
    found.records = tables.read("game_lines", &mut found.problems, |row| {
        let (id, game) = (row.id("id")?, game_of(row));
        let at = row.at("timestamp", SECOND)?;
        let line = Record {
            id: format!("line:{id}"),
            kind: "line".into(),
            work: game.clone(),
            at,
            chars: characters_of(row)?,
            lines: 1,
            cards: cards(row),
            sitting: phones.get(&at).cloned(),
            ..Record::default()
        };
        reading.line(&id, &game, moment(at), row.text("line_text"), row.text("kanji"))?;
        names.insert(game, name_of(row));
        Ok(line)
    })?;
    let breaks = tables.read("stats_reading_breaks", &mut found.problems, |row| {
        Ok(Record {
            id: format!("break:{}", row.id("id")?),
            kind: "break".into(),
            at: row.at("timestamp", SECOND)?,
            ..Record::default()
        })
    })?;
    found.records.extend(breaks);
    if let Some(file) = tables.file() {
        archived(file, &mut found)?;
    }
    found.works = games(&tables, &mut found.problems)?;
    records::store(conn, IngestSource::Gsm, batch, &found)?;
    reading.store(conn, &found.works, &found.names)?;
    covers(conn, batch, &tables, &mut found.problems)?;

    let mut report = rebuild(conn, batch)?;
    report.problems = found.problems;
    Ok(report)
}

pub fn activity_of(kind: &str) -> &'static str {
    match kind.to_lowercase().as_str() {
        "manga" | "book" | "light novel" | "novel" => "reading",
        "anime" | "video" | "drama" => "watching",
        _ => "visual_novels",
    }
}

/// The facts and covers GSM keeps with its games. They come from Jiten, VNDB,
/// AniList and IGDB there, or from them. Only games with lines get them.
fn covers(conn: &Connection, batch: &Batch, tables: &Tables, problems: &mut Vec<String>) -> Result<()> {
    let works = records::works(conn, IngestSource::Gsm)?;
    let activities = db::activities(conn)?;
    let read: HashSet<String> = conn
        .prepare("SELECT DISTINCT work FROM app_records WHERE source = ?1 AND kind = 'line'")?
        .query_map([IngestSource::Gsm], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    // A row can only say what is wrong with it, and an error of the database
    // is something else.
    let mut failed = None;
    // The IDs were checked when the games were read the first time.
    let keep = |row: &Row| -> std::result::Result<rusqlite::Result<()>, String> {
        let game = row.id("id").unwrap_or_default();
        let Some(work) = works.get(&game).filter(|work| read.contains(&game) && !work.title.is_empty())
        else {
            return Ok(Ok(()));
        };
        let builtin = activity_of(&work.kind);
        let Some(activity) = activities.iter().find(|activity| activity.builtin.as_deref() == Some(builtin))
        else {
            return Ok(Ok(()));
        };
        let title = titles::id_of(&activity.id, &work.title);
        let image = row.text("image");
        let made_from = format!("gsm:{}", token_hash(image));
        let wanted = match facts::wants_from_gsm(conn, &title, &made_from) {
            Ok(wanted) => wanted && !image.is_empty(),
            Err(error) => return Ok(Err(error)),
        };
        let picture = if wanted { Some(picture(image)) } else { None };
        let (picture, problem) = match picture {
            Some(Ok(picture)) => (Some(picture), None),
            Some(Err(why)) => (None, Some(format!("Its cover can’t be used. {why}"))),
            None => (None, None),
        };
        let picture = picture.as_ref().map(|picture| (picture, made_from.as_str()));
        match facts::from_gsm(conn, batch.now, &title, &game, &facts_of(row), picture) {
            Ok(()) => problem.map_or(Ok(Ok(())), Err),
            Err(error) => Ok(Err(error)),
        }
    };
    tables.read("games", problems, |row| {
        if let Err(error) = keep(row)? {
            failed.get_or_insert(error);
        }
        Ok(())
    })?;
    failed.map_or(Ok(()), |error| Err(error.into()))
}

/// GSM keeps covers as Base64, with or without “data:image/png;base64,”.
fn picture(image: &str) -> std::result::Result<Picture, String> {
    let packed = image.split_once(";base64,").map_or(image, |(_, packed)| packed);
    let packed: String = packed.split_ascii_whitespace().collect();
    let bytes = BASE64_STANDARD.decode(packed).map_err(|_| "It isn’t a picture.".to_owned())?;
    pictures::cover(&bytes)
}

/// A list that GSM keeps as JSON text.
fn list(row: &Row, name: &str) -> Vec<Value> {
    match row.value(name) {
        Value::Array(items) => items.clone(),
        Value::String(text) => serde_json::from_str(text).unwrap_or_default(),
        _ => vec![],
    }
}

fn facts_of(row: &Row) -> Facts {
    let text = |name: &str| Some(row.text(name).to_owned()).filter(|text| !text.is_empty());
    let vndb = row.text("vndb_id");
    let vndb = if vndb.starts_with('v') { vndb.to_owned() } else { format!("v{vndb}") };
    let vndb = lookup::is_id(Origin::Vndb, &vndb).then(|| format!("https://vndb.org/{vndb}"));
    let links = list(row, "links");
    let links = links.iter().filter_map(|link| link.as_str().or_else(|| link["url"].as_str()));
    let mut seen = HashSet::new();
    let links = vndb
        .into_iter()
        .chain(links.map(|url| url.trim().to_owned()))
        .filter(|url| facts::is_web(url) && seen.insert(url.trim_end_matches('/').to_owned()))
        .map(|url| Link { name: facts::site_of(&url).to_owned(), url })
        .collect();
    Facts {
        name: text("title_original").or_else(|| text("title_romaji")).or_else(|| text("title_english")),
        japanese: text("title_original"),
        romaji: text("title_romaji"),
        english: text("title_english"),
        kind: text("type"),
        description: text("description"),
        released: text("release_date").map(|day| day.chars().take(10).collect()),
        genres: list(row, "genres").iter().filter_map(Value::as_str).map(str::to_owned).collect(),
        characters: row.count("character_count").ok().filter(|count| *count > 0),
        links,
        ..Facts::default()
    }
    .tidy()
}

/// GSM can archive old days: the text goes, and the time, characters and cards
/// of each line stay, as compressed JSON for each day and game.
fn archived(file: &Connection, found: &mut Found) -> Result<()> {
    let there = "SELECT count(*) FROM sqlite_master WHERE name = 'archived_game_days'";
    if file.query_row(there, [], |row| row.get::<_, i64>(0)).map_err(broken)? == 0 {
        return Ok(());
    }
    let mut statement =
        file.prepare("SELECT game_id, game_name, events FROM archived_game_days").map_err(broken)?;
    let mut rows = statement.query([]).map_err(broken)?;
    while let Some(row) = rows.next().map_err(broken)? {
        let (game, name): (String, String) = (row.get(0).map_err(broken)?, row.get(1).map_err(broken)?);
        let packed = row.get_ref(2).map_err(broken)?.as_blob().map_err(broken)?;
        let events: Vec<Vec<Value>> =
            serde_json::from_reader(ZlibDecoder::new(packed).take(LARGEST_ARCHIVE)).map_err(broken)?;
        for (place, event) in events.iter().enumerate() {
            let number = |index: usize| event.get(index).and_then(Value::as_f64).unwrap_or(0.0).max(0.0);
            let at = (number(0) * SECOND as f64).round() as i64;
            found.records.push(Record {
                id: format!("archive:{game}:{at}:{place}"),
                kind: "line".into(),
                work: game.clone(),
                at,
                chars: number(1) as i64,
                lines: 1,
                cards: number(2) as i64,
                ..Record::default()
            });
        }
        found.names.insert(game, Work { title: name, kind: String::new() });
    }
    Ok(())
}

/// Works the entries out again. Telly and LearnFromGames do this too, because
/// GSM may have copies of their lines.
pub fn rebuild(conn: &Connection, batch: &Batch) -> anyhow::Result<Report> {
    let records = without_copies(conn, records::records(conn, IngestSource::Gsm)?)?;
    let breaks: Vec<i64> =
        records.iter().filter(|record| record.kind == "break").map(|record| record.at).collect();
    let lines: Vec<&Record> = records.iter().filter(|record| record.kind == "line").collect();
    // GSM adds up each calendar day by itself, from midnight.
    let midnights = db::calendar(conn)?.starting_at_midnight();
    let mut finder = DayFinder::new(&midnights);
    let days: Vec<NaiveDate> = lines.iter().map(|line| finder.day(moment(line.at))).collect();
    let mut found = Vec::new();
    let mut rest = lines.as_slice();
    for day in days.chunk_by(|a, b| a == b) {
        let (lines, after) = rest.split_at(day.len());
        rest = after;
        found.extend(runs::join_lone_lines(runs::runs(lines, &credits(lines, &breaks))));
    }
    let works = records::works(conn, IngestSource::Gsm)?;
    runs::write(conn, batch, Source::Gsm, &works, found, |work| Shown {
        activity: activity_of(&work.kind),
        title: if work.title.is_empty() { "Unknown game".into() } else { work.title.clone() },
        detail: (!work.kind.is_empty()).then(|| json!({ "type": work.kind })),
    })
}

/// Telly and LearnFromGames can write their lines to a file that GSM imports.
/// GSM then calls a line “work|line”, with their own ID after the bar. Such a
/// line is left out if Michi has it from the app itself. Telly's sittings are
/// not made of lines here, so for Telly that is every line on a day with one.
fn without_copies(conn: &Connection, records: Vec<Record>) -> anyhow::Result<Vec<Record>> {
    if !records.iter().any(|record| record.id.contains('|')) {
        return Ok(records);
    }
    let of = |source: IngestSource, kind: &'static str| {
        records::records(conn, source).map(|all| all.into_iter().filter(move |record| record.kind == kind))
    };
    let from_lfg: HashSet<String> = of(IngestSource::Lfg, "line")?.map(|line| line.id).collect();
    let calendar = db::calendar(conn)?;
    let mut finder = DayFinder::new(&calendar);
    let watched: HashSet<NaiveDate> =
        of(IngestSource::Telly, "episode")?.map(|episode| finder.day(moment(episode.at))).collect();
    let is_copy = |record: &Record, finder: &mut DayFinder| match record.id.rsplit_once('|') {
        None => false,
        Some((_, id)) if id.starts_with("telly-") => watched.contains(&finder.day(moment(record.at))),
        Some((_, id)) => from_lfg.contains(&format!("line:{id}")),
    };
    Ok(records.into_iter().filter(|record| !is_copy(record, &mut finder)).collect())
}

/// How long each line of a calendar day was read for. A line counts until the
/// next one, but at most 2.5 times what it takes at the pace of the session,
/// between 2 seconds and 5 minutes. The last line of a session has no next one
/// and counts nothing.
fn credits(lines: &[&Record], breaks: &[i64]) -> Vec<Credit> {
    let session_goes_on = |a: &&Record, b: &&Record| b.at - a.at <= SESSION_GAP && a.sitting == b.sitting;
    // Breaks that they marked in GSM.
    let is_break = |a: &Record, b: &Record| {
        breaks.get(breaks.partition_point(|at| *at < a.at)).is_some_and(|at| *at < b.at)
    };
    let gap = |a: &Record, b: &Record| (b.at - a.at) as f64 / SECOND as f64;
    let mut credits = Vec::with_capacity(lines.len());
    for session in lines.chunk_by(session_goes_on) {
        let mut paces: Vec<f64> = session
            .windows(2)
            .filter(|pair| pair[0].chars >= 5 && !is_break(pair[0], pair[1]))
            .map(|pair| (pair[0].chars, gap(pair[0], pair[1])))
            .filter(|(_, gap)| (1.0..=300.0).contains(gap))
            .map(|(chars, gap)| chars as f64 / gap)
            .collect();
        let pace = median(&mut paces);
        for pair in session.windows(2) {
            if is_break(pair[0], pair[1]) {
                credits.push(Credit { time: 0, ends: true });
                continue;
            }
            let chars = pair[0].chars as f64;
            let expected = if pace > 0.0 { chars / pace * 2.5 } else { chars * 3.0 };
            let most = if chars > 0.0 { expected.clamp(2.0, 300.0) } else { 0.0 };
            let seconds = gap(pair[0], pair[1]).min(most);
            credits.push(Credit { time: (seconds * SECOND as f64).round() as i64, ends: false });
        }
        credits.push(Credit { time: 0, ends: true });
    }
    credits
}

fn median(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    match (values.len(), values.len() / 2) {
        (0, _) => 0.0,
        (length, middle) if length % 2 == 1 => values[middle],
        (_, middle) => (values[middle - 1] + values[middle]) / 2.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(serde::Deserialize)]
    struct Vector {
        name: String,
        lines: Vec<(f64, i64)>,
        breaks: Vec<f64>,
        expected: f64,
    }

    fn us(seconds: f64) -> i64 {
        (seconds * SECOND as f64).round() as i64
    }

    /// Reading times worked out by GSM's own code, from Tidepool's tests.
    #[test]
    fn reading_time_is_what_gsm_says() {
        let vectors: Vec<Vector> = serde_json::from_str(include_str!("gsm_vectors.json")).unwrap();
        assert_eq!(vectors.len(), 6);
        for vector in vectors {
            let lines: Vec<_> = vector
                .lines
                .iter()
                .map(|(at, chars)| Record { at: us(*at), chars: *chars, lines: 1, ..Record::default() })
                .collect();
            let lines: Vec<_> = lines.iter().collect();
            let breaks: Vec<_> = vector.breaks.iter().map(|at| us(*at)).collect();
            let runs = runs::runs(&lines, &credits(&lines, &breaks));
            let seconds = runs.iter().map(|run| run.counted).sum::<i64>() as f64 / SECOND as f64;
            assert!(
                (seconds - vector.expected).abs() < 0.001,
                "{}: {seconds}, not {}",
                vector.name,
                vector.expected
            );
            assert_eq!(runs.iter().map(|run| run.lines).sum::<i64>(), lines.len() as i64);
        }
    }

    #[test]
    fn a_phone_that_starts_a_session_of_its_own_ends_the_one_before() {
        let line = |at: i64, sitting: Option<&str>| Record {
            at: at * SECOND,
            chars: 20,
            sitting: sitting.map(str::to_owned),
            ..Record::default()
        };
        let lines =
            [line(0, None), line(5, None), line(10, Some("a")), line(15, Some("a")), line(20, Some("b"))];
        let credits = credits(&lines.iter().collect::<Vec<_>>(), &[]);
        let seconds: Vec<_> = credits.iter().map(|credit| (credit.time / SECOND, credit.ends)).collect();
        assert_eq!(seconds, [(5, false), (0, true), (5, false), (0, true), (0, true)]);
    }

    #[test]
    fn characters_leave_out_punctuation_symbols_and_spaces() {
        assert_eq!(characters("「おはよう！」"), 4);
        assert_eq!(characters("  夏、海。　"), 2);
        assert_eq!(characters("♪～"), 0);
        assert_eq!(characters("ABC def"), 6);
    }
}
