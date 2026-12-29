//! The words they meet: counted when lines arrive, and what comes of that.
//!
//! A line is split into words, and the database gets the dictionary form, the
//! first day, the title and a count. **The line itself is dropped,** unless they
//! have switched on that it is kept (`lines.rs`). docs/INGEST.md has the rules,
//! docs/API.md the numbers.

mod splitter;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};

use crate::apps::records::Works;
use crate::apps::{bsm, gsm, lfg};
use crate::days::Calendar;
use crate::db;
use crate::error::{Error, Result};
use crate::ingest::{Batch, Payload, amount};
use crate::kanji::kanji_in;
use crate::lines::{self, How, Line, Terms};
use crate::model::IngestSource;

pub use splitter::{Splitter, Word};

/// The setting with the day from which words are counted.
const SINCE: &str = "words_since";

/// Notes the first day with a dictionary. Before it, lines came and went.
pub fn switch_on(conn: &Connection, now: DateTime<Utc>) -> anyhow::Result<()> {
    if db::setting(conn, SINCE)?.is_none() {
        db::set_setting(conn, SINCE, &db::calendar(conn)?.day_of(now).to_string())?;
    }
    Ok(())
}

pub fn since(conn: &Connection) -> rusqlite::Result<Option<NaiveDate>> {
    Ok(db::setting(conn, SINCE)?.and_then(|day| day.parse().ok()))
}

/// GameSentenceMiner has copies of the lines of LearnFromGames, with the ID
/// they have there after a “|”.
fn copied(source: IngestSource, id: &str) -> Option<&str> {
    let (_, own) = id.rsplit_once('|')?;
    (source == IngestSource::Gsm && !own.starts_with("telly-")).then_some(own)
}

/// A line in the table `word_lines`. A copy is the same line.
fn line_id(source: IngestSource, id: &str) -> i64 {
    let (source, id) = copied(source, id).map_or((source, id), |own| (IngestSource::Lfg, own));
    let hash = Sha256::digest(format!("{}\n{id}", source.as_str()));
    let start: [u8; 8] = hash[..8].try_into().expect("a hash has 32 bytes");
    i64::from_be_bytes(start) & i64::MAX
}

/// The tables with lines that were counted: for their words, and for their kanji.
const COUNTED: [&str; 2] = ["word_lines", "kanji_lines"];

fn was_counted(conn: &Connection, table: &str, line: i64) -> rusqlite::Result<bool> {
    conn.prepare_cached(&format!("SELECT 1 FROM {table} WHERE id = ?1"))?.exists([line])
}

/// What counting needs from the database. An upload is split without it, so that
/// other calls don't wait.
pub struct Before {
    calendar: Calendar,
    /// Lines whose words were counted, and those whose kanji were.
    lines: HashSet<i64>,
    kanji_lines: HashSet<i64>,
    /// Whether lines are kept now, and then those that are: which text they
    /// have, and whether it is the app's own and not a copy.
    keep: bool,
    kept: HashMap<i64, (u64, bool)>,
    /// Lines their app took back.
    gone: HashSet<i64>,
}

impl Before {
    pub fn read(conn: &Connection) -> anyhow::Result<Self> {
        let [lines, kanji_lines] = COUNTED.map(|table| -> rusqlite::Result<HashSet<i64>> {
            conn.prepare(&format!("SELECT id FROM {table}"))?.query_map([], |row| row.get(0))?.collect()
        });
        let keep = lines::keeps(conn)?;
        Ok(Self {
            calendar: db::calendar(conn)?,
            lines: lines?,
            kanji_lines: kanji_lines?,
            keep,
            kept: if keep { lines::marks(conn)? } else { HashMap::new() },
            gone: lines::gone(conn)?,
        })
    }
}

enum Dictionary {
    /// There is none, or it can't be opened.
    Missing,
    /// It is opened with the first line that has text.
    Closed(PathBuf),
    Open(Box<Splitter>),
}

struct Count {
    word: String,
    first_day: NaiveDate,
    count: i64,
}

/// Counts the words of lines, one line after the other, and keeps their text if
/// that is wanted. Nothing is written before [`Reading::store`].
pub struct Reading {
    source: IngestSource,
    dictionary: Dictionary,
    before: Before,
    lines: HashSet<i64>,
    /// By work and key.
    counts: HashMap<(String, String), Count>,
    chars: BTreeMap<(String, NaiveDate), i64>,
    kanji_lines: HashSet<i64>,
    /// By work, day and kanji.
    kanji: BTreeMap<(String, NaiveDate, char), i64>,
    terms: Terms,
    /// Lines to keep, in the order they came, and the works they are from.
    keep: Vec<Line>,
    keep_ids: HashSet<i64>,
    works: Vec<String>,
    /// Lines the app took back, and those it gave back.
    gone: HashSet<i64>,
    back: HashSet<i64>,
}

/// What a reading came to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Told {
    pub lines: i64,
    pub characters: i64,
    /// Words that weren't there before.
    pub new_words: i64,
    /// Lines whose words were counted earlier, and now their kanji.
    pub only_kanji: i64,
    /// Lines whose words were counted earlier, and now their text is kept.
    pub only_text: i64,
    /// Kept lines that came with another text, or with a dictionary at last.
    pub changed: i64,
    /// Kept lines that the app took back.
    pub taken_back: i64,
    /// Lines whose text is kept now and wasn't before.
    pub text_kept: i64,
}

impl Told {
    pub fn text(&self) -> String {
        let lines = |count| amount(count, "line", "lines");
        let mut said = Vec::new();
        if self.lines > 0 {
            said.push(format!(
                "{} with {}, and {}.",
                lines(self.lines),
                amount(self.characters, "character", "characters"),
                amount(self.new_words, "new word", "new words"),
            ));
        } else if self.only_kanji > 0 {
            said.push(format!("Added the kanji of {}.", lines(self.only_kanji)));
        }
        if self.only_text > 0 {
            said.push(format!("Added the text of {}.", lines(self.only_text)));
        }
        if self.lines == 0 && !said.is_empty() {
            said.push("The words were there already.".into());
        }
        if self.changed > 0 {
            said.push(format!("{} changed.", lines(self.changed)));
        }
        if self.taken_back > 0 {
            said.push(format!("The text of {} that the app took back is gone.", lines(self.taken_back)));
        }
        if said.is_empty() {
            return "Nothing new in this file.".into();
        }
        said.join(" ")
    }
}

impl Reading {
    /// For a batch that also changes the log. Without a dictionary, or without
    /// text, it does nothing.
    pub fn new(conn: &Connection, source: IngestSource, batch: &Batch) -> anyhow::Result<Self> {
        let dictionary = batch.words.clone().map_or(Dictionary::Missing, Dictionary::Closed);
        Ok(Self::with(source, dictionary, Before::read(conn)?))
    }

    fn with(source: IngestSource, dictionary: Dictionary, before: Before) -> Self {
        Self {
            source,
            dictionary,
            before,
            lines: HashSet::new(),
            counts: HashMap::new(),
            chars: BTreeMap::new(),
            kanji_lines: HashSet::new(),
            kanji: BTreeMap::new(),
            terms: Terms::default(),
            keep: Vec::new(),
            keep_ids: HashSet::new(),
            works: Vec::new(),
            gone: HashSet::new(),
            back: HashSet::new(),
        }
    }

    /// A line that the app no longer counts as reading: a menu, a name plate or
    /// practice. If its text was kept, it goes.
    pub fn take_back(&mut self, id: &str) {
        self.gone.insert(line_id(self.source, id));
    }

    /// Counts the words and the kanji of a line, unless they were counted
    /// before. An app that keeps its text to itself can send the `kanji` in
    /// it. An error is a sentence for [`crate::ingest::Report::problems`].
    pub fn line(
        &mut self,
        id: &str,
        work: &str,
        at: DateTime<Utc>,
        text: &str,
        kanji: &str,
    ) -> std::result::Result<(), String> {
        let line = line_id(self.source, id);
        let is_copy = copied(self.source, id).is_some();
        if self.before.gone.contains(&line) {
            if is_copy {
                return Ok(());
            }
            self.back.insert(line);
        }
        self.gone.remove(&line);
        if !text.is_empty() && self.words_of(line, is_copy, id, work, at, text)? {
            return Ok(());
        }
        let from = if text.is_empty() { kanji } else { text };
        if from.is_empty() || self.before.kanji_lines.contains(&line) || !self.kanji_lines.insert(line) {
            return Ok(());
        }
        let day = self.before.calendar.day_of(at);
        for kanji in kanji_in(from) {
            *self.kanji.entry((work.to_owned(), day, kanji)).or_default() += 1;
        }
        Ok(())
    }

    /// Opens the dictionary with the first line that needs it.
    fn open(&mut self) {
        if let Dictionary::Closed(path) = &self.dictionary {
            self.dictionary = Splitter::open(path).map_or_else(
                |error| {
                    // Time and characters don't need it, so the rest goes on.
                    tracing::error!("Words aren't counted: {error:#}");
                    Dictionary::Missing
                },
                |splitter| Dictionary::Open(Box::new(splitter)),
            );
        }
    }

    /// Counts the words of a line and keeps its text, whichever of the two is
    /// to be done. True if its kanji are taken care of with that.
    fn words_of(
        &mut self,
        line: i64,
        is_copy: bool,
        id: &str,
        work: &str,
        at: DateTime<Utc>,
        text: &str,
    ) -> std::result::Result<bool, String> {
        let counted = self.before.lines.contains(&line) || self.lines.contains(&line);
        let has_dictionary = !matches!(self.dictionary, Dictionary::Missing);
        let how = if !self.before.keep || self.keep_ids.contains(&line) {
            None
        } else if let Some((mark, is_own)) = self.before.kept.get(&line) {
            // Two apps can have the same line with small differences. Then the
            // one that read it is right, or the text would change each time.
            let other = *mark != lines::mark_of(text) && !(is_copy && *is_own);
            let waits = *mark == lines::mark_of(text) && !counted && has_dictionary;
            if !(other || waits) {
                return Ok(true);
            }
            Some(How::Instead)
        } else if counted {
            Some(How::Counted)
        } else {
            Some(How::New)
        };
        let counts = !counted && has_dictionary && how != Some(How::Instead);
        if !counts && how.is_none() {
            return Ok(false);
        }
        self.open();
        // An error of the dictionary could have a part of the line in it.
        let parts = match &self.dictionary {
            Dictionary::Open(splitter) => Some(
                self.terms
                    .parts(splitter, text)
                    .map_err(|_| "Its words can’t be counted: the dictionary can’t read it.".to_owned())?,
            ),
            _ => None,
        };
        let day = self.before.calendar.day_of(at);
        if let Some(parts) = parts.as_ref().filter(|_| counts) {
            self.lines.insert(line);
            *self.chars.entry((work.to_owned(), day)).or_default() += gsm::characters(text);
            for part in parts {
                let count = self.counts.entry((work.to_owned(), part.term.key.clone())).or_insert(Count {
                    word: part.term.word.clone(),
                    first_day: day,
                    count: 0,
                });
                count.count += i64::from(part.count);
                count.first_day = count.first_day.min(day);
            }
        }
        let Some(how) = how else { return Ok(false) };
        let place = self.works.iter().rposition(|known| known == work).unwrap_or_else(|| {
            self.works.push(work.to_owned());
            self.works.len() - 1
        });
        let (app_id, text) = (id.to_owned(), text.to_owned());
        self.keep_ids.insert(line);
        self.keep.push(Line { line, work: place, app_id, at, day, text, parts, how });
        Ok(how == How::Instead)
    }

    /// Adds everything to what is there. `names` are from lines, for works
    /// whose own row hasn't come.
    pub fn store(self, conn: &Connection, works: &Works, names: &Works) -> anyhow::Result<Told> {
        let only_kanji = self.kanji_lines.difference(&self.lines).count() as i64;
        let kept = |how| self.keep.iter().filter(|line| line.how == how).count() as i64;
        let mut told = Told {
            lines: self.lines.len() as i64,
            only_kanji,
            only_text: kept(How::Counted),
            changed: kept(How::Instead),
            text_kept: kept(How::Counted) + kept(How::New),
            ..Told::default()
        };
        lines::give_back(conn, &self.back)?;
        let mut put_work = conn.prepare_cached(
            "INSERT INTO word_works (source, work, title, activity) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT DO UPDATE SET (title, activity) = (excluded.title, excluded.activity)
             RETURNING id",
        )?;
        let mut find_work =
            conn.prepare_cached("SELECT title FROM word_works WHERE source = ?1 AND work = ?2")?;
        let mut ids: HashMap<&str, i64> = HashMap::new();
        let works_read = self.chars.keys().map(|(work, _)| work);
        let works_read = works_read.chain(self.kanji.keys().map(|(work, _, _)| work)).chain(&self.works);
        for work in works_read.map(String::as_str) {
            if ids.contains_key(work) {
                continue;
            }
            let there: Option<String> =
                find_work.query_row(params![self.source, work], |row| row.get(0)).optional()?;
            let named = [works, names]
                .into_iter()
                .filter_map(|works| works.get(work))
                .find(|work| !work.title.is_empty());
            let title = named.map(|work| work.title.clone()).or(there).unwrap_or_default();
            let kind = works.get(work).map_or("", |work| work.kind.as_str());
            let activity = match self.source {
                IngestSource::Gsm => gsm::activity_of(kind),
                _ => "visual_novels",
            };
            let id = put_work.query_row(params![self.source, work, title, activity], |row| row.get(0))?;
            ids.insert(work, id);
        }

        for (table, lines) in COUNTED.into_iter().zip([&self.lines, &self.kanji_lines]) {
            let mut put_line = conn.prepare_cached(&format!("INSERT INTO {table} (id) VALUES (?1)"))?;
            for line in lines {
                put_line.execute([line])?;
            }
        }
        let mut put_kanji = conn.prepare_cached(
            "INSERT INTO kanji_read (kanji, work, day, count) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT DO UPDATE SET count = count + excluded.count",
        )?;
        for ((work, day, kanji), count) in &self.kanji {
            put_kanji.execute(params![kanji.to_string(), ids[work.as_str()], day, count])?;
        }
        let mut put_chars = conn.prepare_cached(
            "INSERT INTO word_days (work, day, chars) VALUES (?1, ?2, ?3)
             ON CONFLICT DO UPDATE SET chars = chars + excluded.chars",
        )?;
        for ((work, day), chars) in &self.chars {
            put_chars.execute(params![ids[work.as_str()], day, chars])?;
            told.characters += chars;
        }
        let mut find_word = conn.prepare_cached("SELECT id FROM words WHERE key = ?1")?;
        let mut put_word = conn.prepare_cached("INSERT INTO words (key, word) VALUES (?1, ?2)")?;
        let mut put_count = conn.prepare_cached(
            "INSERT INTO word_counts (word, work, first_day, count, kept) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT DO UPDATE SET (first_day, count, kept) =
                 (min(first_day, excluded.first_day), count + excluded.count, kept + excluded.kept)",
        )?;
        // In the same order each time, whatever the hash map says.
        let mut counts: Vec<_> = self.counts.into_iter().collect();
        counts.sort_by(|a, b| (a.1.first_day, &a.0).cmp(&(b.1.first_day, &b.0)));
        for ((work, key), count) in counts {
            let word = match find_word.query_row([&key], |row| row.get(0)).optional()? {
                Some(id) => id,
                None => {
                    put_word.execute([&key, &count.word])?;
                    told.new_words += 1;
                    conn.last_insert_rowid()
                }
            };
            // If lines are kept, each one that is counted here is.
            let kept = if self.before.keep { count.count } else { 0 };
            put_count.execute(params![word, ids[work.as_str()], count.first_day, count.count, kept])?;
        }
        let works: Vec<i64> = self.works.iter().map(|work| ids[work.as_str()]).collect();
        told.new_words += lines::put(conn, &works, self.keep)?;
        told.taken_back = lines::take_back(conn, self.gone)?;
        Ok(told)
    }
}

/// A file of GameSentenceMiner or LearnFromGames, read for its words alone:
/// the log doesn't change. It is split before the database is needed.
pub struct Upload {
    pub source: IngestSource,
    reading: Reading,
    works: Works,
    names: Works,
    pub problems: Vec<String>,
}

impl Upload {
    pub fn read(dictionary: &Path, batch: &Batch, before: Before) -> Result<Self> {
        let Payload::File(file) = &batch.payload else {
            return Err(Error::field("file", "Nothing was sent. Send gsm.db, lfg.db or bsm.db."));
        };
        let source = source_of(file)?;
        // An upload that can't count anything has to say so.
        let splitter = Splitter::open(dictionary).map_err(|error| {
            tracing::error!("Words aren't counted: {error:#}");
            no_dictionary()
        })?;
        let mut reading = Reading::with(source, Dictionary::Open(Box::new(splitter)), before);
        let mut problems = Vec::new();
        let (works, names) = match source {
            IngestSource::Gsm => gsm::words(batch, &mut reading, &mut problems)?,
            IngestSource::Bsm => bsm::words(batch, &mut reading, &mut problems)?,
            _ => lfg::words(batch, &mut reading, &mut problems)?,
        };
        Ok(Self { source, reading, works, names, problems })
    }

    pub fn store(self, conn: &mut Connection) -> Result<Told> {
        let tx = conn.transaction()?;
        for (table, line) in COUNTED
            .into_iter()
            .zip([&self.reading.lines, &self.reading.kanji_lines])
            .flat_map(|(table, lines)| lines.iter().map(move |line| (table, *line)))
        {
            if was_counted(&tx, table, line)? {
                return Err(meanwhile());
            }
        }
        let Before { keep, kept, .. } = &self.reading.before;
        let mut is_same = *keep == lines::keeps(&tx)?;
        for line in &self.reading.keep_ids {
            is_same = is_same && lines::is_still(&tx, *line, kept.get(line).map(|(mark, _)| *mark))?;
        }
        if !is_same {
            return Err(meanwhile());
        }
        let told = self.reading.store(&tx, &self.works, &self.names)?;
        tx.commit()?;
        Ok(told)
    }
}

fn meanwhile() -> Error {
    Error::conflict(
        "Some of these lines came from somewhere else at the same moment, or the setting for keeping them changed. Send the file again.",
    )
}

pub fn no_dictionary() -> Error {
    Error::new(
        StatusCode::NOT_IMPLEMENTED,
        "Michi has no dictionary, so it can’t count words. docs/DEPLOY.md says how to install it.",
    )
}

/// Which app a file is from. All three have `game_lines` and `games`.
fn source_of(file: &Path) -> Result<IngestSource> {
    let conn = crate::apps::tables::open_file(file).map_err(crate::apps::tables::broken)?;
    let has = |table: &str, column: &str| -> Result<bool> {
        conn.prepare("SELECT 1 FROM pragma_table_info(?1) WHERE name = ?2")
            .and_then(|mut statement| statement.exists([table, column]))
            .map_err(crate::apps::tables::broken)
    };
    if has("game_lines", "screenshot_in_anki")? {
        Ok(IngestSource::Gsm)
    } else if has("games", "title_original")? {
        Ok(IngestSource::Bsm)
    } else if has("game_lines", "line_text")? {
        Ok(IngestSource::Lfg)
    } else {
        Err(Error::field(
            "file",
            "This file has no lines of text in it. Send gsm.db from GameSentenceMiner, lfg.db from LearnFromGames, or bsm.db from LearnFromGames Desktop.",
        ))
    }
}

/* ---------- Anki ---------- */

/// Takes the place of the words on their cards. `fields` has the word of
/// each note, and whether one of its cards is known.
pub fn store_cards(conn: &Connection, dictionary: &Path, fields: &[(&str, bool)]) -> anyhow::Result<()> {
    let splitter = Splitter::open(dictionary)?;
    let mut found: BTreeMap<String, bool> = BTreeMap::new();
    for (text, known) in fields {
        if let Some(word) = splitter.on_card(text)? {
            *found.entry(word.key).or_default() |= known;
        }
    }
    conn.execute("DELETE FROM anki_words", [])?;
    let mut put = conn.prepare_cached("INSERT INTO anki_words (key, known) VALUES (?1, ?2)")?;
    for (key, known) in found {
        put.execute(params![key, known])?;
    }
    Ok(())
}

/* ---------- What comes of it ---------- */

#[derive(PartialEq)]
pub struct Work {
    pub title: String,
    /// The built-in activity.
    pub activity: String,
}

/// Every work whose words or kanji were counted, by its ID.
pub fn works(conn: &Connection) -> rusqlite::Result<HashMap<i64, Work>> {
    conn.prepare_cached("SELECT id, title, activity FROM word_works")?
        .query_map([], |row| Ok((row.get(0)?, Work { title: row.get(1)?, activity: row.get(2)? })))?
        .collect()
}

/// A word with every title it was in.
#[derive(PartialEq)]
pub struct Met {
    pub id: i64,
    pub word: String,
    /// Whether it is on a card, and whether that one is known.
    pub on_card: Option<bool>,
    /// The work, the first day there, and how often.
    pub places: Vec<(i64, NaiveDate, i64)>,
}

impl Met {
    /// When they met it first, and where. If that was in two titles on one day,
    /// the one that has it more often.
    pub fn first(&self) -> (NaiveDate, i64) {
        let (work, day, _) =
            self.places.iter().min_by_key(|(work, day, count)| (*day, -count, *work)).expect("it was met");
        (*day, *work)
    }

    pub fn times(&self) -> i64 {
        self.places.iter().map(|(_, _, count)| count).sum()
    }
}

#[derive(PartialEq)]
pub struct Vocabulary {
    pub works: HashMap<i64, Work>,
    pub words: Vec<Met>,
    /// Characters whose words were counted: the work, the day, how many.
    pub read: Vec<(i64, NaiveDate, i64)>,
    /// Whether there are any words from Anki.
    pub has_cards: bool,
}

impl Vocabulary {
    pub fn read(conn: &Connection) -> rusqlite::Result<Self> {
        let works = works(conn)?;
        let read = conn
            .prepare_cached("SELECT work, day, chars FROM word_days ORDER BY day, work")?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let mut words: Vec<Met> = Vec::new();
        let mut last = None;
        let mut statement = conn.prepare_cached(
            "SELECT c.word, c.work, c.first_day, c.count, w.word, a.known
             FROM word_counts c JOIN words w ON w.id = c.word LEFT JOIN anki_words a ON a.key = w.key
             ORDER BY c.word, c.work",
        )?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let id: i64 = row.get(0)?;
            if last != Some(id) {
                words.push(Met { id, word: row.get(4)?, on_card: row.get(5)?, places: Vec::new() });
                last = Some(id);
            }
            let place = (row.get(1)?, row.get(2)?, row.get(3)?);
            words.last_mut().expect("one was just added").places.push(place);
        }
        let has_cards = conn.query_row("SELECT EXISTS (SELECT 1 FROM anki_words)", [], |row| row.get(0))?;
        Ok(Self { works, words, read, has_cards })
    }
}

/// Where the dictionary is, if it is there.
pub fn dictionary_at(path: PathBuf) -> Option<PathBuf> {
    path.is_file().then_some(path)
}
