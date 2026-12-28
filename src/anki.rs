//! Reads Anki: the review history in the collection on their own sync server.
//! docs/INGEST.md explains every number.
//!
//! The sync server keeps the collection locked, so Michi copies the file and
//! its WAL and reads the copy ([`Place::copy`]). Nothing here can write to the
//! original. Copying takes a while and is done before the database is needed;
//! [`store`] then works everything out from the whole history.

mod cards;
mod collection;
mod fields;
mod history;
mod place;
mod words;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::PathBuf;

use anyhow::Context;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::{Connection, params};
use serde_json::json;

use crate::days::{Calendar, DayFinder};
use crate::error::{self, Error};
use crate::ingest::{self, Batch, Payload, Report, amount};
use crate::model::{Entry, Hidden, IngestSource, Source, new_id, utc_text};
use crate::{copies, db};

pub use cards::{Kind, Mined, Stages, Step, due, mined, origins, stages, title_in};
pub use collection::{Card, Chosen, Collection, Deck, State};
pub use fields::NoteType;
pub use history::{Answer, Change, Day, Reset, Sitting, Worked, days, is_known, sittings};
pub use place::{Copy, Place};
pub use words::{Level, Shown, known_kanji, levels, note_types};

/// Raise this when the numbers are worked out in another way, so that the next
/// look reads the collection again, also if it hasn't changed.
const RULES: u32 = 6;

/// From this share of the cards they had studied on, setting cards back to new
/// is worth a mark in a chart: without one, the fall looks like a mistake.
const MANY_RESET: f64 = 0.1;

/// The setting with the decks that don't count: a JSON list of deck IDs.
const LEFT_OUT: &str = "anki_decks_left_out";

/// The setting with the fields they chose for the word: a JSON object with the ID
/// of a note type and the name of a field, or `null` if none has a word.
const WORD_FIELDS: &str = "anki_word_fields";

/// The start of the `source_key` of a sitting. The rest is Anki's ID of one of
/// its reviews.
const KEY: &str = "anki:";

/// The decks whose reviews and cards don't count.
pub fn decks_left_out(conn: &Connection) -> anyhow::Result<BTreeSet<i64>> {
    let Some(list) = db::setting(conn, LEFT_OUT)? else { return Ok(BTreeSet::new()) };
    serde_json::from_str(&list)
        .with_context(|| format!("The setting {LEFT_OUT} is “{list}”, not a list of deck IDs"))
}

/// Decides whether a deck counts. The next look at the collection applies it.
pub fn count_deck(conn: &Connection, deck: i64, counts: bool) -> anyhow::Result<()> {
    let mut left_out = decks_left_out(conn)?;
    if counts {
        left_out.remove(&deck);
    } else {
        left_out.insert(deck);
    }
    db::set_setting(conn, LEFT_OUT, &serde_json::to_string(&left_out)?)?;
    Ok(())
}

/// The fields they chose for the word.
pub fn word_fields(conn: &Connection) -> anyhow::Result<Chosen> {
    let Some(text) = db::setting(conn, WORD_FIELDS)? else { return Ok(Chosen::new()) };
    serde_json::from_str(&text)
        .with_context(|| format!("The setting {WORD_FIELDS} is “{text}”, not a list of fields"))
}

/// Chooses the field with the word. The next look at the collection applies it.
pub fn choose_field(conn: &Connection, note_type: i64, field: Option<String>) -> anyhow::Result<()> {
    let mut chosen = word_fields(conn)?;
    chosen.insert(note_type, field);
    db::set_setting(conn, WORD_FIELDS, &serde_json::to_string(&chosen)?)?;
    Ok(())
}

/// The days on which many cards were set back to new at once: so many more are
/// new, and as many fewer are studied.
pub fn reset_days(conn: &Connection) -> rusqlite::Result<BTreeSet<NaiveDate>> {
    let rows: Vec<(NaiveDate, i64, i64)> = conn
        .prepare_cached("SELECT day, new, learning + young + mature FROM anki_stages ORDER BY day")?
        .query_map([], |row| row.try_into())?
        .collect::<rusqlite::Result<_>>()?;
    let falls = rows.windows(2).filter(|pair| {
        let ((_, new, studied), (_, new_then, studied_then)) = (pair[0], pair[1]);
        let reset = (new_then - new).min(studied - studied_then);
        reset > 0 && reset as f64 >= studied as f64 * MANY_RESET
    });
    Ok(falls.map(|pair| pair[1].0).collect())
}

/// The decks at the last read, by name.
pub fn decks(conn: &Connection) -> rusqlite::Result<Vec<Deck>> {
    conn.prepare_cached("SELECT id, name, cards FROM anki_decks ORDER BY name, id")?
        .query_map([], |row| Ok(Deck { id: row.get(0)?, name: row.get(1)?, cards: row.get(2)? }))?
        .collect()
}

/// Everything besides the collection that the numbers depend on. `words` is
/// whether there is a dictionary for the words on the cards.
fn settings(calendar: &Calendar, left_out: &BTreeSet<i64>, fields: &Chosen, words: bool) -> String {
    format!("{RULES} {calendar:?} {left_out:?} {fields:?} {words} ")
}

/// Which version of the collection the numbers are from. `None` if they have
/// to be worked out again anyway: after an error, a change to the settings, or
/// an update of Michi.
pub fn seen(conn: &Connection, words: bool) -> anyhow::Result<Option<String>> {
    let (status, cursor): (String, Option<String>) = conn.query_row(
        "SELECT status, cursor FROM ingest_sources WHERE name = ?1",
        [IngestSource::Anki],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let settings = settings(&db::calendar(conn)?, &decks_left_out(conn)?, &word_fields(conn)?, words);
    Ok(cursor.filter(|_| status == "ok").and_then(|cursor| cursor.strip_prefix(&settings).map(str::to_owned)))
}

/// Reads what [`Place::copy`] brought, and notes how it went. `None` if the
/// collection hadn't changed: that is noted as a look, not as a run.
pub fn store(
    conn: &mut Connection,
    now: DateTime<Utc>,
    device_id: Option<String>,
    words: Option<PathBuf>,
    copied: error::Result<Option<Copy>>,
) -> error::Result<Option<Report>> {
    match copied {
        Ok(Some(copy)) => {
            let batch = Batch { payload: Payload::Copy(copy), device_id, now, words };
            ingest::run(conn, IngestSource::Anki, read, &batch).map(Some)
        }
        Ok(None) => {
            conn.execute(
                "UPDATE ingest_sources SET last_run_at = ?2 WHERE name = ?1",
                params![IngestSource::Anki, utc_text(Utc::now())],
            )?;
            Ok(None)
        }
        Err(error) => {
            let run = ingest::start_run(conn, IngestSource::Anki)?;
            ingest::finish_run(conn, &run, Err(&error.message))?;
            Err(error)
        }
    }
}

/// The reader for `/ingest/anki`. Only a copy that Michi made is read: the
/// collection is larger than an upload can be, and another one sent by mistake
/// would take the place of theirs.
pub fn read(conn: &Connection, batch: &Batch) -> error::Result<Report> {
    let Payload::Copy(copy) = &batch.payload else {
        return Err(Error::new(
            StatusCode::BAD_REQUEST,
            "Michi gets Anki’s collection from the sync server by itself. Send this call without a body.",
        ));
    };
    let fields = word_fields(conn)?;
    let collection = Collection::read(&copy.file(), &fields).map_err(|error| {
        tracing::error!("Can't read the copy of Anki's collection: {error:#}");
        Error::new(
            StatusCode::BAD_GATEWAY,
            "Anki’s collection was copied but can’t be read. If Anki was just updated, Michi may need an \
             update too. Michi’s log has the reason.",
        )
    })?;
    let calendar = db::calendar(conn)?;
    let left_out = decks_left_out(conn)?;
    let report = write(conn, batch, &calendar, &left_out, &collection)?;
    conn.execute(
        "UPDATE ingest_sources SET cursor = ?2 WHERE name = ?1",
        params![
            IngestSource::Anki,
            settings(&calendar, &left_out, &fields, batch.words.is_some()) + copy.version()
        ],
    )?;
    Ok(report)
}

fn write(
    conn: &Connection,
    batch: &Batch,
    calendar: &Calendar,
    left_out: &BTreeSet<i64>,
    collection: &Collection,
) -> anyhow::Result<Report> {
    // A deleted card is in no deck any more, so its reviews always count.
    let counts = |card: i64| collection.cards.get(&card).is_none_or(|card| !left_out.contains(&card.deck));
    let answers: Vec<Answer> =
        collection.answers.iter().filter(|answer| counts(answer.card)).copied().collect();
    let Worked { days, known, changes } = days(calendar, &answers, &collection.resets, |card| {
        collection.cards.get(&card).map(|card| card.state)
    });

    // Days with a review in the collection are worked out again. All other
    // days stay as they are, so a new, empty collection takes nothing away.
    let mut finder = DayFinder::new(calendar);
    let read: BTreeSet<NaiveDate> = collection.answers.iter().map(|answer| finder.day(answer.at())).collect();
    copies::note_anki_days(conn, &read)?;
    write_days(conn, batch.now, &read, &days)?;
    write_cards(conn, batch.now, calendar, left_out, collection)?;
    write_looks(conn, batch.now, calendar, left_out, collection, &known)?;
    write_kanji(conn, left_out, collection, &known, &changes)?;
    write_words(conn, batch, left_out, collection, &known);
    let mut report = write_sittings(conn, batch, calendar, &read, &answers)?;
    report.note = Some(match days.last_key_value() {
        _ if collection.answers.is_empty() => "0 reviews; collection has no review history yet.".to_owned(),
        None => "0 reviews in the decks that count.".to_owned(),
        Some((last, day)) => format!(
            "{} on {}, the last one on {last}. {} known.",
            amount(answers.len() as i64, "review", "reviews"),
            amount(days.len() as i64, "day", "days"),
            amount(day.known_cards, "card", "cards"),
        ),
    });
    Ok(report)
}

fn write_days(
    conn: &Connection,
    now: DateTime<Utc>,
    read: &BTreeSet<NaiveDate>,
    days: &BTreeMap<NaiveDate, Day>,
) -> rusqlite::Result<()> {
    let mut put_day = conn.prepare_cached(
        "INSERT INTO anki_days (day, reviews, cards, seconds, retention, new_cards, known_cards, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT DO UPDATE SET
             (reviews, cards, seconds, retention, new_cards, known_cards, updated_at) = (excluded.reviews,
             excluded.cards, excluded.seconds, excluded.retention, excluded.new_cards, excluded.known_cards,
             excluded.updated_at)
         WHERE (reviews, cards, seconds, retention, new_cards, known_cards) IS NOT (excluded.reviews,
             excluded.cards, excluded.seconds, excluded.retention, excluded.new_cards, excluded.known_cards)",
    )?;
    let mut put_known = conn.prepare_cached(
        "INSERT INTO anki_known (day, net) VALUES (?1, ?2) ON CONFLICT DO UPDATE SET net = excluded.net",
    )?;
    let mut put_reviews = conn.prepare_cached(
        "INSERT OR REPLACE INTO anki_reviews (day, due, remembered, seconds) VALUES (?1, ?2, ?3, ?4)",
    )?;
    let mut drop_day = conn.prepare_cached("DELETE FROM anki_days WHERE day = ?1")?;
    let mut drop_reviews = conn.prepare_cached("DELETE FROM anki_reviews WHERE day = ?1")?;
    let mut drop_known = conn.prepare_cached("DELETE FROM anki_known WHERE day = ?1")?;
    for date in read {
        let day = days.get(date);
        match day {
            Some(day) => put_day.execute(params![
                date,
                day.reviews,
                day.cards,
                day.seconds,
                day.retention(),
                day.new_cards,
                day.known_cards,
                utc_text(now),
            ])?,
            // Only decks that don't count came up.
            None => drop_day.execute([date])?,
        };
        match day {
            Some(day) => put_reviews.execute(params![date, day.due, day.remembered, day.counted_seconds])?,
            None => drop_reviews.execute([date])?,
        };
        match day.map_or(0, |day| day.known_net) {
            0 => drop_known.execute([date])?,
            net => put_known.execute(params![date, net])?,
        };
    }
    Ok(())
}

fn write_cards(
    conn: &Connection,
    now: DateTime<Utc>,
    calendar: &Calendar,
    left_out: &BTreeSet<i64>,
    collection: &Collection,
) -> rusqlite::Result<()> {
    let cards: Vec<&Card> = collection.cards.values().filter(|card| !left_out.contains(&card.deck)).collect();
    let notes: HashSet<i64> = cards.iter().map(|card| card.note).collect();
    let number = |state: State| cards.iter().filter(|card| card.state == state).count() as i64;
    conn.execute(
        "INSERT OR REPLACE INTO anki_counts (day, notes, new, learning, review, suspended, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            calendar.day_of(now),
            notes.len() as i64,
            number(State::New),
            number(State::Learning),
            number(State::Review),
            number(State::Suspended),
            utc_text(now),
        ],
    )?;
    conn.execute("DELETE FROM anki_decks", [])?;
    let mut put = conn.prepare_cached("INSERT INTO anki_decks (id, name, cards) VALUES (?1, ?2, ?3)")?;
    for deck in &collection.decks {
        put.execute(params![deck.id, deck.name, deck.cards])?;
    }
    Ok(())
}

/// What is known about the cards themselves. All of it is about the collection
/// as it is now, so it takes the place of what was there. An empty one takes
/// nothing away, and neither does a new one for the days before it.
fn write_looks(
    conn: &Connection,
    now: DateTime<Utc>,
    calendar: &Calendar,
    left_out: &BTreeSet<i64>,
    collection: &Collection,
    known: &HashSet<i64>,
) -> rusqlite::Result<()> {
    if collection.cards.is_empty() {
        return Ok(());
    }
    let counts = |card: &Card| !left_out.contains(&card.deck);
    let today = calendar.day_of(now);

    let rows = stages(calendar, collection, counts, today);
    conn.execute("DELETE FROM anki_stages WHERE day >= ?1", [rows.keys().next()])?;
    let mut put = conn.prepare_cached(
        "INSERT INTO anki_stages (day, new, learning, young, mature) VALUES (?1, ?2, ?3, ?4, ?5)",
    )?;
    for (day, stages) in rows {
        put.execute(params![day, stages.new, stages.learning, stages.young, stages.mature])?;
    }

    conn.execute("DELETE FROM anki_due", [])?;
    let mut put = conn.prepare_cached("INSERT INTO anki_due (day, cards) VALUES (?1, ?2)")?;
    for row in due(calendar, collection, counts, today) {
        put.execute(row)?;
    }

    conn.execute("DELETE FROM anki_mined", [])?;
    let mut put = conn.prepare_cached(
        "INSERT INTO anki_mined (day, cards, known, new, suspended) VALUES (?1, ?2, ?3, ?4, ?5)",
    )?;
    for (day, mined) in mined(calendar, collection, counts, known) {
        put.execute(params![day, mined.cards, mined.known, mined.new, mined.suspended])?;
    }

    conn.execute("DELETE FROM anki_origins", [])?;
    let mut put =
        conn.prepare_cached("INSERT INTO anki_origins (kind, name, cards, known) VALUES (?1, ?2, ?3, ?4)")?;
    for ((kind, name), (cards, known)) in origins(collection, counts, known) {
        put.execute(params![kind.as_str(), name, cards, known])?;
    }
    Ok(())
}

/// The words as they are on their cards, and the kanji in them. Like the rest,
/// this is about the collection as it is, and an empty one takes nothing away.
fn write_kanji(
    conn: &Connection,
    left_out: &BTreeSet<i64>,
    collection: &Collection,
    known: &HashSet<i64>,
    changes: &[Change],
) -> anyhow::Result<()> {
    if collection.cards.is_empty() {
        return Ok(());
    }
    let counts = |card: &Card| !left_out.contains(&card.deck);
    conn.execute("DELETE FROM anki_note_types", [])?;
    let mut put = conn.prepare_cached(
        "INSERT INTO anki_note_types (id, name, notes, fields, field, examples) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    for kind in note_types(collection, counts) {
        let (fields, examples) =
            (serde_json::to_string(&kind.fields)?, serde_json::to_string(&kind.examples)?);
        put.execute(params![kind.id, kind.name, kind.notes, fields, kind.field, examples])?;
    }

    conn.execute("DELETE FROM anki_card_words", [])?;
    let mut put = conn.prepare_cached("INSERT INTO anki_card_words (word, level) VALUES (?1, ?2)")?;
    for (word, level) in levels(collection, counts, known) {
        put.execute(params![word, level as i64])?;
    }

    conn.execute("DELETE FROM anki_kanji_known", [])?;
    let mut put =
        conn.prepare_cached("INSERT INTO anki_kanji_known (kanji, day, known) VALUES (?1, ?2, ?3)")?;
    for (day, kanji, known) in known_kanji(collection, changes) {
        put.execute(params![kanji.to_string(), day, known])?;
    }
    Ok(())
}

/// The words on their cards, to tell which of the ones they meet are there.
/// Reviews don't need them, so without a dictionary the rest goes on.
fn write_words(
    conn: &Connection,
    batch: &Batch,
    left_out: &BTreeSet<i64>,
    collection: &Collection,
    known: &HashSet<i64>,
) {
    let Some(dictionary) = batch.words.as_deref().filter(|_| !collection.cards.is_empty()) else { return };
    let mut notes: BTreeMap<i64, bool> = BTreeMap::new();
    for (id, card) in collection.cards.iter().filter(|(_, card)| !left_out.contains(&card.deck)) {
        *notes.entry(card.note).or_default() |= known.contains(id);
    }
    let fields: Vec<(&str, bool)> = notes
        .iter()
        .filter_map(|(note, known)| Some((collection.words.get(note)?.as_str(), *known)))
        .collect();
    if let Err(error) = crate::words::store_cards(conn, dictionary, &fields) {
        tracing::error!("The words on the cards can't be read: {error:#}");
    }
}

/// Puts each sitting into the log as an entry, which is where time counts.
fn write_sittings(
    conn: &Connection,
    batch: &Batch,
    calendar: &Calendar,
    read: &BTreeSet<NaiveDate>,
    answers: &[Answer],
) -> anyhow::Result<Report> {
    let activity_id = db::activities(conn)?
        .into_iter()
        .find(|activity| activity.builtin.as_deref() == Some("anki"))
        .context("The built-in activity for Anki is missing")?
        .id;
    let mut old = old_entries(conn)?;
    let mut report = Report::default();
    for sitting in sittings(answers) {
        // Nothing to log: Anki notes no time for cards that were answered in
        // bulk, or from outside through AnkiConnect.
        if sitting.seconds == 0.0 {
            continue;
        }
        // The key is the first review. When a phone syncs an earlier one
        // later, the entry that is there goes on, above all one they changed.
        let there = || sitting.reviews.iter().filter(|id| old.contains_key(id));
        let id =
            *there().find(|id| old[id].by_hand).or_else(|| there().next()).unwrap_or(&sitting.reviews[0]);
        old.remove(&id);
        let entry = Entry {
            id: new_id(),
            activity_id: activity_id.clone(),
            title: String::new(),
            start_at: sitting.start,
            end_at: Some(sitting.end),
            utc_offset_min: calendar.offset_at(sitting.start),
            seconds: Some(sitting.seconds),
            chars: 0,
            lines: 0,
            cards_mined: 0,
            source: Source::Anki,
            via: None,
            device_id: batch.device_id.clone(),
            detail: Some(json!({ "reviews": sitting.reviews.len(), "cards": sitting.cards })),
            edited: false,
            hidden: Hidden::No,
            source_key: Some(format!("{KEY}{id}")),
            updated_at: batch.now,
        };
        report.put(conn, &entry)?;
    }
    // What is left was part of a sitting that now has another key, or is in a
    // deck that no longer counts.
    for (review, entry) in old {
        let day = DateTime::from_timestamp_millis(review).map(|at| calendar.day_of(at));
        if !entry.by_hand && day.is_some_and(|day| read.contains(&day)) {
            conn.execute("DELETE FROM entries WHERE id = ?1", [entry.id])?;
            report.counts.updated += 1;
        }
    }
    Ok(report)
}

struct OldEntry {
    id: String,
    /// They changed or deleted it, so it stays as it is.
    by_hand: bool,
}

/// The entries from earlier reads, by the review in their key.
fn old_entries(conn: &Connection) -> rusqlite::Result<HashMap<i64, OldEntry>> {
    let mut found = HashMap::new();
    let mut statement = conn.prepare_cached(
        "SELECT source_key, id, edited = 1 OR hidden = ?1 FROM entries
         WHERE source = 'anki' AND via IS NULL AND source_key IS NOT NULL",
    )?;
    let mut rows = statement.query([Hidden::Deleted])?;
    while let Some(row) = rows.next()? {
        let key: String = row.get(0)?;
        if let Some(review) = key.strip_prefix(KEY).and_then(|id| id.parse().ok()) {
            found.insert(review, OldEntry { id: row.get(1)?, by_hand: row.get(2)? });
        }
    }
    Ok(found)
}
