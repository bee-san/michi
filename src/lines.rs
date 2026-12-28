//! The text of the lines they read, for when they want it kept: to see a word in
//! its sentences, to search them, and to count again once words are found better.
//!
//! It is off until they switch it on. The text is in the table `lines` and
//! nowhere else. It never goes into the log, a message about an error or
//! `/health`. docs/INGEST.md has the rules.

use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::apps::gsm::characters;
use crate::apps::records::moment;
use crate::days::Calendar;
use crate::db;
use crate::ingest::amount;
use crate::kanji::kanji_in;
use crate::model::IngestSource;
use crate::words::{Splitter, Word};

/// The setting. It is off unless it says “yes”.
const KEEP: &str = "keep_lines";

pub fn keeps(conn: &Connection) -> rusqlite::Result<bool> {
    Ok(db::setting(conn, KEEP)?.as_deref() == Some("yes"))
}

pub fn set_keep(conn: &Connection, on: bool) -> rusqlite::Result<()> {
    db::set_setting(conn, KEEP, if on { "yes" } else { "no" })
}

/// Tells one text from another, for as long as the program runs.
pub fn mark_of(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/* ---------- The words of a line ---------- */

/// A word in a line: how often, and where the first one stands.
#[derive(Debug, Clone)]
pub struct Part {
    pub term: Arc<Word>,
    pub count: u32,
    place: u32,
}

/// Where a word stands, as one number.
fn place_of(from: usize, length: usize) -> u32 {
    u32::try_from(from * 256 + length.min(255)).unwrap_or(0)
}

/// Every word once, however many lines it is in: a long history has the same few
/// thousand again and again.
#[derive(Default)]
pub struct Terms(HashMap<Word, Arc<Word>>);

impl Terms {
    /// The words of a text, in the order they come.
    pub fn parts(&mut self, splitter: &Splitter, text: &str) -> anyhow::Result<Vec<Part>> {
        let mut parts: Vec<Part> = Vec::new();
        let mut known: HashMap<Arc<Word>, usize> = HashMap::new();
        let mut by_key: HashMap<String, usize> = HashMap::new();
        for (word, from, length) in splitter.places(text)? {
            let term = match self.0.get(&word) {
                Some(term) => term.clone(),
                None => {
                    let term = Arc::new(word.clone());
                    self.0.insert(word, term.clone());
                    term
                }
            };
            let at = known.get(&term).or_else(|| by_key.get(&term.key)).copied();
            match at {
                Some(at) => parts[at].count += 1,
                None => {
                    known.insert(term.clone(), parts.len());
                    by_key.insert(term.key.clone(), parts.len());
                    parts.push(Part { term, count: 1, place: place_of(from, length) });
                }
            }
        }
        Ok(parts)
    }
}

/// The ID of a word, and whether it is new.
pub fn word_id(conn: &Connection, term: &Word) -> rusqlite::Result<(i64, bool)> {
    if let Some(id) = known_word(conn, &term.key)? {
        return Ok((id, false));
    }
    conn.prepare_cached("INSERT INTO words (key, word) VALUES (?1, ?2)")?.execute([&term.key, &term.word])?;
    Ok((conn.last_insert_rowid(), true))
}

fn known_word(conn: &Connection, key: &str) -> rusqlite::Result<Option<i64>> {
    conn.prepare_cached("SELECT id FROM words WHERE key = ?1")?.query_row([key], |row| row.get(0)).optional()
}

/* ---------- Keeping lines ---------- */

/// Which text each kept line has, and whether it is the app's own and not the
/// copy that another app has of it.
pub fn marks(conn: &Connection) -> rusqlite::Result<HashMap<i64, (u64, bool)>> {
    conn.prepare_cached(
        "SELECT l.line, l.text, w.source <> 'gsm' OR instr(l.app_id, '|') = 0 OR l.app_id LIKE '%|telly-%'
         FROM lines l JOIN word_works w ON w.id = l.work",
    )?
    .query_map([], |row| Ok((row.get(0)?, (mark_of(row.get_ref(1)?.as_str()?), row.get(2)?))))?
    .collect()
}

/// Whether a line is kept with this text, or not at all.
pub fn is_still(conn: &Connection, line: i64, mark: Option<u64>) -> rusqlite::Result<bool> {
    Ok(find(conn, "line", line)?.map(|kept| mark_of(&kept.text)) == mark)
}

/// Lines that their app has taken back.
pub fn gone(conn: &Connection) -> rusqlite::Result<HashSet<i64>> {
    conn.prepare_cached("SELECT line FROM lines_gone")?.query_map([], |row| row.get(0))?.collect()
}

/// The app says that they are lines after all.
pub fn give_back(conn: &Connection, lines: &HashSet<i64>) -> rusqlite::Result<()> {
    let mut back = conn.prepare_cached("DELETE FROM lines_gone WHERE line = ?1")?;
    lines.iter().try_for_each(|line| back.execute([line]).map(drop))
}

/// What is to be done with a line whose text came.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// Its words are counted together with keeping it.
    New,
    /// Its words were counted before, when its text wasn't kept.
    Counted,
    /// It is kept already, with another text or without its words.
    Instead,
}

/// A line to keep. `work` says which of the works of a reading it is from.
pub struct Line {
    pub line: i64,
    pub work: usize,
    pub app_id: String,
    pub at: DateTime<Utc>,
    pub day: NaiveDate,
    pub text: String,
    /// `None` without a dictionary.
    pub parts: Option<Vec<Part>>,
    pub how: How,
}

/// A row of `lines`.
#[derive(Debug, Clone, PartialEq)]
struct Kept {
    id: i64,
    line: i64,
    work: i64,
    at_us: i64,
    day: NaiveDate,
    counted: bool,
    text: String,
}

const KEPT: &str = "id, line, work, at_us, day, counted, text";

impl Kept {
    fn from(row: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            line: row.get(1)?,
            work: row.get(2)?,
            at_us: row.get(3)?,
            day: row.get(4)?,
            counted: row.get(5)?,
            text: row.get(6)?,
        })
    }
}

fn find(conn: &Connection, column: &str, value: i64) -> rusqlite::Result<Option<Kept>> {
    conn.prepare_cached(&format!("SELECT {KEPT} FROM lines WHERE {column} = ?1"))?
        .query_row([value], Kept::from)
        .optional()
}

fn is_in(conn: &Connection, table: &str, line: i64) -> rusqlite::Result<bool> {
    conn.prepare_cached(&format!("SELECT 1 FROM {table} WHERE id = ?1"))?.exists([line])
}

/// Has SQLite write zeros over a line that goes. Only [`delete_all`] is sure to
/// leave nothing in the file.
fn wipe(conn: &Connection, on: bool) -> rusqlite::Result<()> {
    conn.pragma_update_and_check(None, "secure_delete", on, |_| Ok(()))
}

/// Keeps lines. The words of new ones are in `word_counts` by now. `works` has
/// the row of each work. Gives how many words are new.
pub fn put(conn: &Connection, works: &[i64], lines: impl IntoIterator<Item = Line>) -> rusqlite::Result<i64> {
    let mut insert = conn.prepare_cached(
        "INSERT INTO lines (line, work, app_id, at_us, day, counted, text) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )?;
    let mut put_word =
        conn.prepare_cached("INSERT INTO line_words (word, line, count, place) VALUES (?1, ?2, ?3, ?4)")?;
    let mut ids: HashMap<Arc<Word>, Option<i64>> = HashMap::new();
    let mut before = Vec::new();
    let mut books = Books::new(conn);
    for line in lines {
        let work = works[line.work];
        if line.how == How::Instead {
            books.put_instead(&line, work)?;
            continue;
        }
        let counted = line.how == How::New && line.parts.is_some();
        let at = line.at.timestamp_micros();
        insert.execute(params![line.line, work, line.app_id, at, line.day, counted, line.text])?;
        let id = conn.last_insert_rowid();
        let Some(parts) = line.parts else { continue };
        let mut found = Vec::with_capacity(parts.len());
        for part in &parts {
            let word = match ids.get(&part.term) {
                Some(word) => *word,
                None => {
                    let word = known_word(conn, &part.term.key)?;
                    ids.insert(part.term.clone(), word);
                    word
                }
            };
            if let Some(word) = word {
                put_word.execute(params![word, id, part.count, part.place])?;
                found.push((word, i64::from(part.count)));
            }
        }
        if line.how == How::Counted && found.len() == parts.len() {
            before.push(Before { id, work, words: found });
        }
    }
    adopt(conn, &before)?;
    books.close()
}

/// A line that was counted before its text came.
struct Before {
    id: i64,
    work: i64,
    words: Vec<(i64, i64)>,
}

/// Finds the words of such lines among those that were counted, and notes that
/// they are from there. If they aren't all there, the line was counted in
/// another way: by other rules, with another text, or as a line of another app.
/// Then nothing says which words are its own, and they are left alone for good.
fn adopt(conn: &Connection, lines: &[Before]) -> rusqlite::Result<()> {
    let mut wanted: HashMap<(i64, i64), i64> = HashMap::new();
    for line in lines {
        for (word, count) in &line.words {
            *wanted.entry((*word, line.work)).or_default() += count;
        }
    }
    let mut free =
        conn.prepare_cached("SELECT count - kept FROM word_counts WHERE word = ?1 AND work = ?2")?;
    wanted.retain(|_, count| *count > 0);
    let mut enough = HashMap::new();
    for ((word, work), count) in &wanted {
        let there: Option<i64> = free.query_row([word, work], |row| row.get(0)).optional()?;
        enough.insert((*word, *work), there.unwrap_or(0) >= *count);
    }
    let mut mark = conn.prepare_cached("UPDATE lines SET counted = 1 WHERE id = ?1")?;
    let mut sums: HashMap<(i64, i64), i64> = HashMap::new();
    for line in lines.iter().filter(|line| line.words.iter().all(|(word, _)| enough[&(*word, line.work)])) {
        mark.execute([line.id])?;
        for (word, count) in &line.words {
            *sums.entry((*word, line.work)).or_default() += count;
        }
    }
    let mut take =
        conn.prepare_cached("UPDATE word_counts SET kept = kept + ?3 WHERE word = ?1 AND work = ?2")?;
    for ((word, work), count) in sums {
        take.execute([word, work, count])?;
    }
    Ok(())
}

/// Takes single lines out of the numbers and puts them in again.
struct Books<'c> {
    conn: &'c Connection,
    /// Words of a work whose first day may be a later one now.
    first_days: BTreeSet<(i64, i64)>,
    new_words: i64,
}

impl<'c> Books<'c> {
    fn new(conn: &'c Connection) -> Self {
        Self { conn, first_days: BTreeSet::new(), new_words: 0 }
    }

    /// Takes a line out of every number it is in, and out of the lists of lines
    /// that were counted. If it isn't known what was counted, that stays.
    fn take_out(&mut self, line: &Kept) -> rusqlite::Result<()> {
        let conn = self.conn;
        if line.counted {
            let words: Vec<(i64, i64)> = conn
                .prepare_cached("SELECT word, count FROM line_words WHERE line = ?1")?
                .query_map([line.id], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?;
            for (word, count) in words {
                let first: Option<NaiveDate> = conn
                    .prepare_cached("SELECT first_day FROM word_counts WHERE word = ?1 AND work = ?2")?
                    .query_row([word, line.work], |row| row.get(0))
                    .optional()?;
                if first == Some(line.day) {
                    self.first_days.insert((word, line.work));
                }
                conn.prepare_cached("DELETE FROM word_counts WHERE word = ?1 AND work = ?2 AND count <= ?3")?
                    .execute([word, line.work, count])?;
                conn.prepare_cached(
                    "UPDATE word_counts SET count = count - ?3, kept = kept - ?3 WHERE word = ?1 AND work = ?2",
                )?
                .execute([word, line.work, count])?;
            }
            let read = characters(&line.text);
            conn.prepare_cached(
                "UPDATE word_days SET chars = max(chars - ?3, 0) WHERE work = ?1 AND day = ?2",
            )?
            .execute(params![line.work, line.day, read])?;
            conn.prepare_cached("DELETE FROM word_days WHERE work = ?1 AND day = ?2 AND chars = 0")?
                .execute(params![line.work, line.day])?;
            conn.prepare_cached("DELETE FROM word_lines WHERE id = ?1")?.execute([line.line])?;
        }
        conn.prepare_cached("DELETE FROM line_words WHERE line = ?1")?.execute([line.id])?;
        self.take_out_kanji(line)
    }

    fn take_out_kanji(&self, line: &Kept) -> rusqlite::Result<()> {
        let conn = self.conn;
        if !is_in(conn, "kanji_lines", line.line)? {
            return Ok(());
        }
        let kanji = counted_kanji(&line.text);
        let mut there =
            conn.prepare_cached("SELECT count FROM kanji_read WHERE kanji = ?1 AND work = ?2 AND day = ?3")?;
        for (kanji, count) in &kanji {
            let found: Option<i64> =
                there.query_row(params![kanji, line.work, line.day], |row| row.get(0)).optional()?;
            if found.unwrap_or(0) < *count {
                // They were counted as those of another text or day.
                return Ok(());
            }
        }
        for (kanji, count) in &kanji {
            let place = params![kanji, line.work, line.day, count];
            conn.prepare_cached(
                "DELETE FROM kanji_read WHERE kanji = ?1 AND work = ?2 AND day = ?3 AND count = ?4",
            )?
            .execute(place)?;
            conn.prepare_cached(
                "UPDATE kanji_read SET count = count - ?4 WHERE kanji = ?1 AND work = ?2 AND day = ?3",
            )?
            .execute(place)?;
        }
        conn.prepare_cached("DELETE FROM kanji_lines WHERE id = ?1")?.execute([line.line])?;
        Ok(())
    }

    /// Counts a line that was taken out. Gives whether its words are counted
    /// now, and known.
    fn put_in(&mut self, line: &Kept, parts: Option<&[Part]>) -> rusqlite::Result<bool> {
        let conn = self.conn;
        if !is_in(conn, "kanji_lines", line.line)? {
            for (kanji, count) in counted_kanji(&line.text) {
                conn.prepare_cached(
                    "INSERT INTO kanji_read (kanji, work, day, count) VALUES (?1, ?2, ?3, ?4)
                     ON CONFLICT DO UPDATE SET count = count + excluded.count",
                )?
                .execute(params![kanji, line.work, line.day, count])?;
            }
            conn.prepare_cached("INSERT INTO kanji_lines (id) VALUES (?1)")?.execute([line.line])?;
        }
        let Some(parts) = parts else {
            conn.prepare_cached("UPDATE lines SET counted = 0 WHERE id = ?1")?.execute([line.id])?;
            return Ok(false);
        };
        let counts = !is_in(conn, "word_lines", line.line)?;
        let mut words = Vec::with_capacity(parts.len());
        for part in parts {
            let word = if counts {
                let (word, is_new) = word_id(conn, &part.term)?;
                self.new_words += i64::from(is_new);
                word
            } else {
                let Some(word) = known_word(conn, &part.term.key)? else { continue };
                word
            };
            conn.prepare_cached("INSERT INTO line_words (word, line, count, place) VALUES (?1, ?2, ?3, ?4)")?
                .execute(params![word, line.id, part.count, part.place])?;
            words.push((word, i64::from(part.count)));
        }
        conn.prepare_cached("UPDATE lines SET counted = ?2 WHERE id = ?1")?
            .execute(params![line.id, counts])?;
        if !counts {
            if words.len() == parts.len() {
                adopt(conn, &[Before { id: line.id, work: line.work, words }])?;
            }
            return Ok(find(conn, "id", line.id)?.is_some_and(|line| line.counted));
        }
        for (word, count) in words {
            conn.prepare_cached(
                "INSERT INTO word_counts (word, work, first_day, count, kept) VALUES (?1, ?2, ?3, ?4, ?4)
                 ON CONFLICT DO UPDATE SET (first_day, count, kept) =
                     (min(first_day, excluded.first_day), count + excluded.count, kept + excluded.kept)",
            )?
            .execute(params![word, line.work, line.day, count])?;
        }
        conn.prepare_cached(
            "INSERT INTO word_days (work, day, chars) VALUES (?1, ?2, ?3)
             ON CONFLICT DO UPDATE SET chars = chars + excluded.chars",
        )?
        .execute(params![line.work, line.day, characters(&line.text)])?;
        conn.prepare_cached("INSERT INTO word_lines (id) VALUES (?1)")?.execute([line.line])?;
        Ok(true)
    }

    /// Another version of a kept line takes its place.
    fn put_instead(&mut self, line: &Line, work: i64) -> rusqlite::Result<()> {
        let Some(old) = find(self.conn, "line", line.line)? else { return Ok(()) };
        wipe(self.conn, true)?;
        self.take_out(&old)?;
        let at_us = line.at.timestamp_micros();
        self.conn
            .prepare_cached(
                "UPDATE lines SET (work, app_id, at_us, day, text) = (?2, ?3, ?4, ?5, ?6) WHERE id = ?1",
            )?
            .execute(params![old.id, work, line.app_id, at_us, line.day, line.text])?;
        let new = Kept { work, at_us, day: line.day, text: line.text.clone(), ..old };
        self.put_in(&new, line.parts.as_deref())?;
        wipe(self.conn, false)
    }

    /// Works out the first days that were those of a line that has gone. Where
    /// some of a word is from lines without text, one of them may be the first,
    /// so the day stays.
    fn close(self) -> rusqlite::Result<i64> {
        let mut settle = self.conn.prepare_cached(
            "UPDATE word_counts SET first_day = (
                 SELECT min(l.day) FROM line_words w JOIN lines l ON l.id = w.line
                 WHERE w.word = ?1 AND l.work = ?2 AND l.counted = 1)
             WHERE word = ?1 AND work = ?2 AND kept = count",
        )?;
        for (word, work) in self.first_days {
            settle.execute([word, work])?;
        }
        Ok(self.new_words)
    }
}

fn counted_kanji(text: &str) -> Vec<(String, i64)> {
    let mut found: HashMap<char, i64> = HashMap::new();
    for kanji in kanji_in(text) {
        *found.entry(kanji).or_default() += 1;
    }
    found.into_iter().map(|(kanji, count)| (kanji.to_string(), count)).collect()
}

/// Lines that their app no longer counts as reading lose their text, and no copy
/// brings it back. What was counted of them goes too, as far as it is known.
/// Gives how many had a text.
pub fn take_back(conn: &Connection, lines: impl IntoIterator<Item = i64>) -> rusqlite::Result<i64> {
    let mut gone = conn.prepare_cached("INSERT OR IGNORE INTO lines_gone (line) VALUES (?1)")?;
    let mut books = Books::new(conn);
    let mut taken = 0;
    for line in lines {
        gone.execute([line])?;
        if let Some(kept) = find(conn, "line", line)? {
            wipe(conn, true)?;
            books.take_out(&kept)?;
            conn.prepare_cached("DELETE FROM lines WHERE id = ?1")?.execute([kept.id])?;
            wipe(conn, false)?;
            taken += 1;
        }
    }
    books.close()?;
    Ok(taken)
}

/// Deletes the text of every line. The numbers stay as they are. Gives how many
/// lines there were, and whether nothing of them is left in the file.
pub fn delete_all(conn: &mut Connection) -> rusqlite::Result<(i64, bool)> {
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM line_words", [])?;
    let deleted = tx.execute("DELETE FROM lines", [])? as i64;
    tx.execute("UPDATE word_counts SET kept = 0 WHERE kept > 0", [])?;
    tx.commit()?;
    // Parts of the text are still in places of the file that nobody uses, so it
    // is written anew. The WAL has the pages from before until it starts again.
    let anew = conn.execute_batch("VACUUM").and_then(|()| {
        conn.pragma_update_and_check(None, "wal_checkpoint", "TRUNCATE", |row| row.get::<_, bool>(0))
    });
    let is_clean = match anew {
        Ok(busy) => !busy,
        Err(error) => {
            tracing::error!("The database can't be written anew after deleting text: {error}");
            false
        }
    };
    Ok((deleted, is_clean))
}

/// Puts lines read since a moment on the day they have now, with everything that
/// was counted of them: their day was that of a time zone that was a slip. The
/// day of a kept line has to be the one its numbers are on.
pub fn put_right(conn: &Connection, calendar: &Calendar, since: DateTime<Utc>) -> rusqlite::Result<()> {
    let lines: Vec<Kept> = conn
        .prepare_cached(&format!("SELECT {KEPT} FROM lines WHERE at_us >= ?1 ORDER BY id"))?
        .query_map([since.timestamp_micros()], Kept::from)?
        .collect::<rusqlite::Result<_>>()?;
    let mut books = Books::new(conn);
    for line in lines {
        let day = calendar.day_of(moment(line.at_us));
        if day == line.day {
            continue;
        }
        // Its words are the same, so nothing has to be split again. If it isn't
        // known what was counted, that stays, and only the kanji move.
        let parts = if line.counted { Some(noted_parts(conn, line.id)?) } else { None };
        if parts.is_some() {
            books.take_out(&line)?;
        } else {
            books.take_out_kanji(&line)?;
        }
        conn.prepare_cached("UPDATE lines SET day = ?2 WHERE id = ?1")?.execute(params![line.id, day])?;
        books.put_in(&Kept { day, ..line }, parts.as_deref())?;
    }
    books.close()?;
    Ok(())
}

/// The words that are noted for a line.
fn noted_parts(conn: &Connection, line: i64) -> rusqlite::Result<Vec<Part>> {
    conn.prepare_cached(
        "SELECT w.key, w.word, l.count, l.place FROM line_words l JOIN words w ON w.id = l.word WHERE l.line = ?1",
    )?
    .query_map([line], |row| {
        let term = Arc::new(Word { key: row.get(0)?, word: row.get(1)? });
        Ok(Part { term, count: row.get(2)?, place: row.get(3)? })
    })?
    .collect()
}

/* ---------- Counting again ---------- */

/// So many lines are counted at once, and other calls get their turn between.
const AT_ONCE: i64 = 2000;

/// What counting again came to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Recounted {
    pub lines: i64,
    /// Lines that have other words now, or whose words are counted only now.
    pub changed: i64,
    pub new_words: i64,
}

impl Recounted {
    pub fn text(&self) -> String {
        let lines = amount(self.lines, "line", "lines");
        match self {
            Self { lines: 0, .. } => "There is no line with its text, so nothing was counted.".into(),
            Self { changed: 0, .. } => format!("{lines} counted again, and every number is as before."),
            _ => format!(
                "{lines} counted again. {} changed, with {}.",
                amount(self.changed, "line", "lines"),
                amount(self.new_words, "new word", "new words")
            ),
        }
    }
}

/// A line with the words that are noted for it: key, count and place.
struct Noted {
    line: Kept,
    words: Vec<(String, u32, u32)>,
}

/// Counts the words of all kept lines again, a part at a time: [`Recount::next`]
/// needs the database, [`Recount::split`] takes long and doesn't, and
/// [`Recount::store`] writes. Whatever stops it, each line is counted once.
pub struct Recount {
    splitter: Splitter,
    terms: Terms,
    after: i64,
    calendar: Calendar,
    lines: Vec<Noted>,
    found: Vec<(Noted, Vec<Part>)>,
    pub told: Recounted,
}

impl Recount {
    pub fn new(splitter: Splitter, calendar: Calendar) -> Self {
        let (terms, told) = (Terms::default(), Recounted::default());
        Self { splitter, terms, after: 0, calendar, lines: vec![], found: vec![], told }
    }

    /// Reads the next lines. False if there are none.
    pub fn next(&mut self, conn: &Connection) -> rusqlite::Result<bool> {
        let lines: Vec<Kept> = conn
            .prepare_cached(&format!("SELECT {KEPT} FROM lines WHERE id > ?1 ORDER BY id LIMIT ?2"))?
            .query_map([self.after, AT_ONCE], Kept::from)?
            .collect::<rusqlite::Result<_>>()?;
        let Some(last) = lines.last() else { return Ok(false) };
        self.after = last.id;
        let mut words = conn.prepare_cached(
            "SELECT w.key, l.count, l.place FROM line_words l JOIN words w ON w.id = l.word WHERE l.line = ?1",
        )?;
        for line in lines {
            let words = words
                .query_map([line.id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
                .collect::<rusqlite::Result<_>>()?;
            self.lines.push(Noted { line, words });
        }
        Ok(true)
    }

    /// Finds the words of those lines, and leaves aside those that are as before.
    pub fn split(&mut self) -> anyhow::Result<()> {
        for mut noted in std::mem::take(&mut self.lines) {
            let parts = self.terms.parts(&self.splitter, &noted.line.text)?;
            self.told.lines += 1;
            let mut now: Vec<_> =
                parts.iter().map(|part| (part.term.key.clone(), part.count, part.place)).collect();
            now.sort();
            noted.words.sort();
            let same_day = self.calendar.day_of(moment(noted.line.at_us)) == noted.line.day;
            if !(noted.line.counted && same_day && now == noted.words) {
                self.found.push((noted, parts));
            }
        }
        Ok(())
    }

    /// Writes what is different. A line that has changed meanwhile was counted
    /// by the same rules when it did.
    pub fn store(&mut self, conn: &mut Connection) -> rusqlite::Result<()> {
        let tx = conn.transaction()?;
        let mut books = Books::new(&tx);
        for (Noted { line, words }, parts) in std::mem::take(&mut self.found) {
            if find(&tx, "id", line.id)?.as_ref() != Some(&line) {
                continue;
            }
            books.take_out(&line)?;
            let day = self.calendar.day_of(moment(line.at_us));
            tx.prepare_cached("UPDATE lines SET day = ?2 WHERE id = ?1")?.execute(params![line.id, day])?;
            let new = Kept { day, ..line.clone() };
            let counted = books.put_in(&new, Some(&parts))?;
            let now = tx
                .prepare_cached("SELECT count(*) FROM line_words WHERE line = ?1")?
                .query_row([line.id], |row| row.get::<_, i64>(0))?;
            // Words that can't be told from those of others stay as they were counted.
            self.told.changed += i64::from(counted || now != words.len() as i64);
        }
        self.told.new_words += books.close()?;
        tx.commit()
    }

    /// Lets go of words that are in nothing any more.
    pub fn finish(self, conn: &Connection) -> rusqlite::Result<Recounted> {
        conn.execute(
            "DELETE FROM words WHERE NOT EXISTS (SELECT 1 FROM word_counts WHERE word = words.id)
                 AND NOT EXISTS (SELECT 1 FROM line_words WHERE word = words.id)",
            [],
        )?;
        Ok(self.told)
    }
}

/* ---------- Reading them ---------- */

/// How many lines there are, and when the first and the last one were read.
pub struct Status {
    pub lines: i64,
    pub first: Option<DateTime<Utc>>,
    pub last: Option<DateTime<Utc>>,
}

pub fn status(conn: &Connection) -> rusqlite::Result<Status> {
    let of = |what: &str| -> rusqlite::Result<Option<i64>> {
        conn.query_row(&format!("SELECT {what}(at_us) FROM lines"), [], |row| row.get(0))
    };
    Ok(Status {
        lines: of("count")?.unwrap_or(0),
        first: of("min")?.map(moment),
        last: of("max")?.map(moment),
    })
}

/// A line to show.
pub struct Shown {
    pub id: i64,
    pub source: IngestSource,
    pub work: i64,
    pub at: DateTime<Utc>,
    pub text: String,
    /// What was asked for: the first character of it, and how many there are.
    pub marks: Vec<(usize, usize)>,
}

fn shown(conn: &Connection, id: i64) -> rusqlite::Result<Shown> {
    conn.prepare_cached(
        "SELECT l.id, w.source, l.work, l.at_us, l.text FROM lines l JOIN word_works w ON w.id = l.work
         WHERE l.id = ?1",
    )?
    .query_row([id], |row| {
        Ok(Shown {
            id: row.get(0)?,
            source: row.get(1)?,
            work: row.get(2)?,
            at: moment(row.get(3)?),
            text: row.get(4)?,
            marks: vec![],
        })
    })
}

/// A word of theirs, and how often they met it.
pub struct Asked {
    pub id: i64,
    pub word: String,
    pub times: i64,
    /// How many of those are in kept lines, and in how many.
    pub in_lines: i64,
    pub lines: i64,
}

fn asked(conn: &Connection, id: i64) -> rusqlite::Result<Option<Asked>> {
    conn.prepare_cached(
        "SELECT w.id, w.word, (SELECT coalesce(sum(count), 0) FROM word_counts WHERE word = w.id),
             (SELECT coalesce(sum(count), 0) FROM line_words WHERE word = w.id),
             (SELECT count(*) FROM line_words WHERE word = w.id)
         FROM words w WHERE w.id = ?1",
    )?
    .query_row([id], |row| {
        Ok(Asked {
            id: row.get(0)?,
            word: row.get(1)?,
            times: row.get(2)?,
            in_lines: row.get(3)?,
            lines: row.get(4)?,
        })
    })
    .optional()
}

/// How many kept lines a word is in.
pub fn lines_with(conn: &Connection, word: i64) -> rusqlite::Result<i64> {
    conn.prepare_cached("SELECT count(*) FROM line_words WHERE word = ?1")?
        .query_row([word], |row| row.get(0))
}

/// The lines a word is in, the newest first: so many after the first `skip`.
pub fn of_word(
    conn: &Connection,
    word: i64,
    skip: i64,
    most: i64,
) -> rusqlite::Result<Option<(Asked, Vec<Shown>)>> {
    let Some(asked) = asked(conn, word)? else { return Ok(None) };
    let places: Vec<(i64, i64)> = conn
        .prepare_cached(
            "SELECT l.id, w.place FROM line_words w JOIN lines l ON l.id = w.line WHERE w.word = ?1
             ORDER BY l.at_us DESC, l.id DESC LIMIT ?2 OFFSET ?3",
        )?
        .query_map([word, most, skip], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let lines = places.into_iter().map(|(id, place)| {
        let place = place as usize;
        Ok(Shown { marks: vec![(place / 256, place % 256)], ..shown(conn, id)? })
    });
    Ok(Some((asked, lines.collect::<rusqlite::Result<_>>()?)))
}

/// The same for ａｂｃ, ABC and abc, and for サマー and さまー. One sign stays one
/// sign, so that places are the same in both.
fn plain(sign: char) -> char {
    match sign {
        '\u{3000}' => ' ',
        '\u{ff01}'..='\u{ff5e}' => plain(char::from_u32(sign as u32 - 0xfee0).unwrap_or(sign)),
        'ァ'..='ヶ' => char::from_u32(sign as u32 - 0x60).unwrap_or(sign),
        'A'..='Z' => sign.to_ascii_lowercase(),
        _ => sign,
    }
}

/// The parts of what was typed, each of which has to be in a line.
pub fn wanted(typed: &str) -> Vec<String> {
    let typed: String = typed.chars().map(plain).collect();
    typed.split_whitespace().map(str::to_owned).collect()
}

/// The lines with everything that is wanted, the newest first: how many there
/// are, and so many after the first `skip`.
pub fn search(
    conn: &Connection,
    wanted: &[String],
    skip: usize,
    most: usize,
) -> rusqlite::Result<(usize, Vec<Shown>)> {
    let mut found: Vec<(i64, i64)> = Vec::new();
    let mut statement = conn.prepare_cached("SELECT id, at_us, text FROM lines")?;
    let mut rows = statement.query([])?;
    let mut text = String::new();
    while let Some(row) = rows.next()? {
        text.clear();
        text.extend(row.get_ref(2)?.as_str()?.chars().map(plain));
        if wanted.iter().all(|part| text.contains(part.as_str())) {
            found.push((row.get(1)?, row.get(0)?));
        }
    }
    found.sort_unstable_by_key(|place| Reverse(*place));
    let lines = found.iter().skip(skip).take(most).map(|(_, id)| {
        let mut line = shown(conn, *id)?;
        let text: String = line.text.chars().map(plain).collect();
        let place = |part: &String| {
            let from = text.find(part.as_str())?;
            Some((text[..from].chars().count(), part.chars().count()))
        };
        line.marks = wanted.iter().filter_map(place).collect();
        line.marks.sort_unstable();
        Ok(line)
    });
    let lines = lines.collect::<rusqlite::Result<_>>()?;
    Ok((found.len(), lines))
}

/// Words of theirs that are just what was typed, and are in kept lines: a search
/// for 食べる doesn't find 食べた, but the word does.
pub fn words_named(conn: &Connection, typed: &str) -> rusqlite::Result<Vec<Asked>> {
    let ids: Vec<i64> = conn
        .prepare_cached("SELECT id FROM words WHERE key = ?1 OR word = ?1 ORDER BY id")?
        .query_map([typed.trim()], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let words: Vec<Option<Asked>> =
        ids.into_iter().map(|id| asked(conn, id)).collect::<rusqlite::Result<_>>()?;
    Ok(words.into_iter().flatten().filter(|word| word.lines > 0).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_takes_other_ways_to_write_the_same() {
        assert_eq!(wanted("ＡＢＣ　サマー Def"), ["abc", "さまー", "def"]);
        assert_eq!(wanted(" 　 "), [""; 0]);
    }

    #[test]
    fn a_place_is_one_number() {
        assert_eq!(place_of(3, 2), 3 * 256 + 2);
        assert_eq!(place_of(0, 400), 255);
    }
}
