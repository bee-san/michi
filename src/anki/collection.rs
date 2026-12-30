//! What Michi takes from an Anki collection (schema 18, Anki 26.11).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use anyhow::Context;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use rusqlite::{Connection, OpenFlags, OptionalExtension};

use super::cards::{Kind, Step, mined_in_batches, title_in};
use super::fields::{NoteType, guess, word_in};
use super::history::{Answer, Reset};

/// What Anki does with a card at the moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Never studied, or set back to new.
    New,
    /// Learning and relearning.
    Learning,
    Review,
    Suspended,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Card {
    pub note: i64,
    /// Its own deck, also while a filtered deck has it.
    pub deck: i64,
    pub state: State,
    /// In days.
    pub interval: i64,
    /// The day it comes back, counted from the first one of the collection, or
    /// a Unix time in seconds. It says nothing about a new card.
    pub due: i64,
    /// Put off until the next day.
    pub buried: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deck {
    pub id: i64,
    /// “Japanese::Mining” for a deck inside another one, as Anki writes it.
    pub name: String,
    pub cards: i64,
}

#[derive(Debug, Default)]
pub struct Collection {
    /// Every answer, oldest first.
    pub answers: Vec<Answer>,
    /// Every change of an interval, oldest first.
    pub steps: Vec<Step>,
    /// Every time a card was set back to new, oldest first.
    pub resets: Vec<Reset>,
    /// By ID. Cards that were deleted are only in `answers`.
    pub cards: HashMap<i64, Card>,
    pub decks: Vec<Deck>,
    /// Every note by its ID, with the game or show in its tags.
    pub notes: HashMap<i64, Option<(Kind, String)>>,
    /// Notes that an app mined many at a time, by its tag.
    pub in_batches: HashSet<i64>,
    /// The word of a note, if it has one that is short enough.
    pub words: HashMap<i64, String>,
    /// The type of each note.
    pub kinds: HashMap<i64, i64>,
    pub note_types: Vec<NoteType>,
    /// When the collection was made, and the date there was where they made it.
    /// Anki counts due dates from that one.
    pub made_at: Option<DateTime<Utc>>,
    pub made_on: Option<NaiveDate>,
}

/// The field they chose for a note type, by its ID. `None` if none has a word.
pub type Chosen = BTreeMap<i64, Option<String>>;

impl Collection {
    /// Reads a copy of a collection. SQLite takes in the WAL beside it.
    pub fn read(file: &Path, chosen: &Chosen) -> anyhow::Result<Self> {
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let conn = Connection::open_with_flags(file, flags)?;
        // Anki compares names without regard to case. SQLite needs to know the
        // order as soon as it uses an index on them.
        conn.create_collation("unicase", |a, b| a.to_lowercase().cmp(&b.to_lowercase()))?;
        let (answers, steps, resets) = history(&conn).context("the review history")?;
        let cards = cards(&conn).context("the cards")?;
        let decks = decks(&conn, &cards).context("the decks")?;
        let note_types = note_types(&conn, chosen).context("the note types")?;
        let (made_at, made_on) = made(&conn).context("the day it was made")?;
        let mut all =
            Self { answers, steps, resets, cards, decks, note_types, made_at, made_on, ..Self::default() };
        read_notes(&conn, &mut all).context("the notes")?;
        Ok(all)
    }
}

/// The answers they gave, and every change of an interval. Types 4 and 5 are
/// changes to a card's schedule, and a rating of 0 is no answer either. A look
/// in a filtered deck that doesn't reschedule has type 3 and factor 0
/// (`is_cramming` in Anki's source), and changes no interval. Type 4 without an
/// interval is a card that was set back to new.
fn history(conn: &Connection) -> rusqlite::Result<(Vec<Answer>, Vec<Step>, Vec<Reset>)> {
    let (mut answers, mut steps, mut resets) = (Vec::new(), Vec::new(), Vec::new());
    let mut statement = conn.prepare(
        "SELECT id, cid, ease, time, type, factor, ivl, lastIvl FROM revlog WHERE type BETWEEN 0 AND 5 ORDER BY id",
    )?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let (id, card, rating): (i64, i64, i64) = (row.get(0)?, row.get(1)?, row.get(2)?);
        let (kind, factor): (i64, i64) = (row.get(4)?, row.get(5)?);
        let (interval, before): (i64, i64) = (row.get(6)?, row.get(7)?);
        let preview = kind == 3 && factor == 0;
        if !preview {
            steps.push(Step { at: id, card, interval });
        }
        if kind == 4 && interval == 0 {
            resets.push(Reset { at: id, card });
        }
        if kind <= 3 && (1..=4).contains(&rating) {
            // As in Anki's own retention (`calculate_true_retention`): reviews,
            // and any other answer to a card that had been away for a day.
            let due = !preview && (kind == 1 || before >= 1 || before <= -86_400);
            let milliseconds = row.get::<_, i64>(3)?.max(0);
            answers.push(Answer { id, card, rating, milliseconds, preview, due });
        }
    }
    Ok((answers, steps, resets))
}

fn cards(conn: &Connection) -> rusqlite::Result<HashMap<i64, Card>> {
    conn.prepare(
        "SELECT id, nid, CASE odid WHEN 0 THEN did ELSE odid END, type, queue, ivl,
             CASE WHEN odid <> 0 AND odue <> 0 THEN odue ELSE due END FROM cards",
    )?
    .query_map([], |row| {
        let (kind, queue): (i64, i64) = (row.get(3)?, row.get(4)?);
        let state = match (queue, kind) {
            (-1, _) => State::Suspended,
            (_, 0) => State::New,
            (_, 2) => State::Review,
            _ => State::Learning,
        };
        let (note, deck, interval, due) = (row.get(1)?, row.get(2)?, row.get(5)?, row.get(6)?);
        let buried = matches!(queue, -2 | -3);
        Ok((row.get(0)?, Card { note, deck, state, interval, due, buried }))
    })?
    .collect()
}

fn decks(conn: &Connection, cards: &HashMap<i64, Card>) -> rusqlite::Result<Vec<Deck>> {
    let mut in_deck: HashMap<i64, i64> = HashMap::new();
    for card in cards.values() {
        *in_deck.entry(card.deck).or_default() += 1;
    }
    conn.prepare("SELECT id, name FROM decks ORDER BY name")?
        .query_map([], |row| {
            let id = row.get(0)?;
            let name = row.get::<_, String>(1)?.replace('\u{1f}', "::");
            Ok(Deck { id, name, cards: in_deck.get(&id).copied().unwrap_or(0) })
        })?
        .collect()
}

/// The names of the fields of each note type, in order.
fn note_types(conn: &Connection, chosen: &Chosen) -> rusqlite::Result<Vec<NoteType>> {
    let mut fields: HashMap<i64, Vec<String>> = HashMap::new();
    let mut statement = conn.prepare("SELECT ntid, name FROM fields ORDER BY ntid, ord")?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        fields.entry(row.get(0)?).or_default().push(row.get(1)?);
    }
    let mut newest = conn.prepare("SELECT flds FROM notes WHERE mid = ?1 ORDER BY id DESC LIMIT ?2")?;
    let mut types = conn.prepare("SELECT id, name FROM notetypes ORDER BY id")?;
    let mut rows = types.query([])?;
    let mut found = Vec::new();
    while let Some(row) = rows.next()? {
        let id = row.get(0)?;
        let fields = fields.remove(&id).unwrap_or_default();
        let place = |name: &String| fields.iter().position(|field| field == name);
        let word = match chosen.get(&id) {
            Some(None) => None,
            // A field that was renamed since then has to be guessed again.
            Some(Some(name)) if place(name).is_some() => place(name),
            _ => {
                let notes = newest.query_map([id, LOOK_AT], |row| row.get(0))?;
                guess(&fields, &notes.collect::<rusqlite::Result<Vec<String>>>()?)
            }
        };
        found.push(NoteType { id, name: row.get(1)?, fields, word });
    }
    Ok(found)
}

/// So many of the newest notes of a type say which field has the word.
const LOOK_AT: i64 = 200;

/// The title is taken out of the tags, and the word out of its field. The other
/// fields aren't looked at, except to find that one ([`guess`]).
fn read_notes(conn: &Connection, collection: &mut Collection) -> rusqlite::Result<()> {
    let places: HashMap<i64, Option<usize>> =
        collection.note_types.iter().map(|kind| (kind.id, kind.word)).collect();
    let mut statement = conn.prepare("SELECT id, tags, mid, flds FROM notes")?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let (id, kind) = (row.get(0)?, row.get(2)?);
        let tags = row.get_ref(1)?.as_str()?;
        collection.notes.insert(id, title_in(tags));
        if mined_in_batches(tags) {
            collection.in_batches.insert(id);
        }
        collection.kinds.insert(id, kind);
        // Without its type, the first field is the likeliest.
        let Some(place) = places.get(&kind).copied().unwrap_or(Some(0)) else { continue };
        let field = row.get_ref(3)?.as_str()?.split('\u{1f}').nth(place).unwrap_or_default();
        collection.words.extend(word_in(field).map(|word| (id, word)));
    }
    Ok(())
}

/// `creationOffset` is in minutes west of UTC. Collections from very old
/// versions of Anki don't have it.
fn made(conn: &Connection) -> rusqlite::Result<(Option<DateTime<Utc>>, Option<NaiveDate>)> {
    let seconds = conn.query_row("SELECT crt FROM col", [], |row| row.get(0)).optional()?;
    let at = seconds.and_then(DateTime::from_timestamp_secs);
    let west = conn
        .query_row("SELECT val FROM config WHERE KEY = 'creationOffset'", [], |row| row.get::<_, Vec<u8>>(0))
        .optional()?
        .and_then(|value| serde_json::from_slice::<i64>(&value).ok())
        .and_then(Duration::try_minutes);
    Ok((at, at.zip(west).map(|(at, west)| (at - west).date_naive())))
}
