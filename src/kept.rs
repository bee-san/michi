//! The log, its titles and what is known about them, kept from one call to the
//! next. A page makes up to ten calls, and nearly all of them need the log.
//!
//! What is kept holds for as long as nothing in the database changes, whatever
//! it is: an entry, a goal, a setting, the time zone, or a row that has nothing
//! to do with the log. SQLite counts what this connection changes, and notices
//! when another one has changed something, such as `michi anki sync`. So nobody
//! who writes has to think of this.
//!
//! After a change everything is read again. Only the entries, by far the most
//! rows, aren't: SQLite names each row that changes. If it counted more changes
//! than it named, or fewer, they are too. What was worked out before stays if it
//! comes from exactly the same as now, as after a milestone was seen.
//!
//! A build for tests works everything out each time as well, and compares.
//!
//! What day it is, and how long a timer has run, isn't kept.

use std::cell::RefCell;
use std::collections::HashSet;
use std::ops::{Deref, DerefMut};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::Connection;

use crate::achievements::{self, Sources, Standing};
use crate::db;
use crate::facts::Known;
use crate::model::{Activity, Entry};
use crate::titles::{self, Notes, Title};
use crate::totals::{Log, Read};
use crate::words::Vocabulary;

/// The database, and what was worked out from it. It is a connection wherever
/// one is needed.
pub struct Store {
    conn: Connection,
    kept: RefCell<Kept>,
    changes: Arc<Mutex<Changes>>,
    /// Whether it is [`Still`].
    still: bool,
}

/// A store that stays as it is while another connection writes. Nothing can be
/// written with it, and what is worked out is kept all the same.
pub struct Still<'a>(&'a mut Store);

/// With more rows to read than this, all are read.
const MOST_AGAIN: usize = 500;

/// How the database was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct State {
    /// How many rows this connection has changed.
    ours: u64,
    /// SQLite's number for what the others have.
    others: i64,
    /// Another one after `VACUUM`, which can give rows other numbers.
    schema: i64,
}

/// What SQLite has named of what this connection changed.
#[derive(Default)]
struct Changes {
    rows: u64,
    /// The rows of the table `entries`.
    entries: HashSet<i64>,
    /// Whether there was one that [`Known`] is read from.
    known: bool,
    /// The same for [`Vocabulary`].
    words: bool,
}

impl Changes {
    fn note(&mut self, table: &str, row: i64) {
        self.rows += 1;
        match table {
            "entries" => drop(self.entries.insert(row)),
            "title_facts" | "title_suggestions" | "covers" => self.known = true,
            // The other tables of words have no numbers for their rows. SQLite counts
            // changes there without naming any, and then nothing is kept.
            "words" | "word_works" => self.words = true,
            _ => {}
        }
    }
}

/// Those that count, by their row, as they are in the database.
type Entries = Vec<(i64, Arc<Entry>)>;

#[derive(Default)]
struct Kept {
    state: Option<State>,
    entries: Option<Entries>,
    log: Option<Log>,
    known: Option<Arc<Known>>,
    vocabulary: Option<Arc<Vocabulary>>,
    /// What the log says about achievements, and the day on which it does.
    standings: Option<(NaiveDate, Arc<Vec<Standing>>)>,
    /// The log that was worked out last, also if there was a change since.
    last_log: Option<Log>,
    /// The same for titles. With a timer they are never kept, since it goes on.
    titles: Option<Titles>,
}

/// Titles, and all that they come from.
struct Titles {
    all: Arc<Vec<Title>>,
    log: Log,
    activities: Vec<Activity>,
    notes: Notes,
}

impl Store {
    pub fn new(mut conn: Connection) -> Self {
        let changes = Arc::<Mutex<Changes>>::default();
        let noted = changes.clone();
        let hook = move |_, _: &str, table: &str, row| locked(&noted).note(table, row);
        if let Err(error) = conn.update_hook(Some(hook)) {
            // Then all entries are read again each time.
            tracing::warn!("SQLite doesn't say what changes: {error}");
        }
        Self { conn, kept: RefCell::default(), changes, still: false }
    }

    /// The database as it is now, until this is dropped.
    pub fn still(&mut self) -> rusqlite::Result<Still<'_>> {
        self.conn.execute_batch("BEGIN")?;
        self.still = true;
        Ok(Still(self))
    }

    /// Forgets everything if the database isn't as it was. Says whether what is
    /// worked out now can be kept: not in a transaction, which may be undone.
    ///
    /// It has to come before what is kept is read. If another connection writes
    /// in between, that is newer than its number, and is only read once more.
    fn look(&self) -> rusqlite::Result<bool> {
        let number = |sql: &str| self.conn.prepare_cached(sql)?.query_row([], |row| row.get(0));
        let (others, schema) = (number("PRAGMA data_version")?, number("PRAGMA schema_version")?);
        let state = State { ours: self.conn.total_changes(), others, schema };
        let mut kept = self.kept.borrow_mut();
        if kept.state == Some(state) {
            return Ok(true);
        }
        if !self.can_keep() {
            return Ok(false);
        }
        let changes = std::mem::take(&mut *locked(&self.changes));
        let old = std::mem::replace(&mut *kept, Kept { state: Some(state), ..Kept::default() });
        let named_all = old.state.is_some_and(|old| {
            let ours = old.ours + changes.rows;
            State { ours, ..old } == state
        });
        if named_all {
            kept.known = old.known.filter(|_| !changes.known);
            kept.vocabulary = old.vocabulary.filter(|_| !changes.words);
            kept.entries = match old.entries {
                Some(entries) if !changes.entries.is_empty() => self.read_again(entries, &changes.entries)?,
                entries => entries,
            };
        }
        // If all entries are read again, those from before go first: together they
        // would need twice the memory, just after a large import.
        if kept.entries.is_some() {
            (kept.last_log, kept.titles) = (old.last_log, old.titles);
        }
        Ok(true)
    }

    /// The entries with these rows as they are now. `None` if all have to be
    /// read: there are too many, or `REPLACE` has taken a row away, which SQLite
    /// neither names nor counts.
    fn read_again(&self, mut entries: Entries, rows: &HashSet<i64>) -> rusqlite::Result<Option<Entries>> {
        if rows.len() > MOST_AGAIN {
            return Ok(None);
        }
        entries.retain(|(row, _)| !rows.contains(row));
        for row in rows {
            let entry = db::row_that_counts(&self.conn, *row)?;
            entries.extend(entry.map(|entry| (*row, Arc::new(entry))));
        }
        let is_all = db::how_many_count(&self.conn)? == entries.len() as i64;
        Ok(is_all.then_some(entries))
    }

    /// Not in a transaction that writes, or what was undone would be kept.
    fn can_keep(&self) -> bool {
        self.still || self.conn.is_autocommit()
    }

    /// The whole log, added up.
    pub fn log(&self, now: DateTime<Utc>) -> anyhow::Result<Log> {
        if !self.look()? {
            return Log::read(&self.conn, now);
        }
        let kept = self.kept.borrow().log.clone();
        if let Some(log) = kept {
            let log = log.at(now);
            debug_assert!(log == Log::read(&self.conn, now)?, "the log that was kept is an old one");
            return Ok(log);
        }
        let mut kept = self.kept.borrow_mut();
        if kept.entries.is_none() {
            kept.entries = Some(db::rows_that_count(&self.conn)?);
        }
        let entries = kept.entries.iter().flatten().map(|(_, entry)| entry.clone()).collect();
        let read = Read::new(&self.conn, entries)?;
        let log = match &kept.last_log {
            Some(last) => last.after(read, now),
            None => Log::of(Arc::new(read), now),
        };
        debug_assert!(log == Log::read(&self.conn, now)?, "an entry that was kept is an old one");
        (kept.log, kept.last_log) = (Some(log.clone()), Some(log.clone()));
        Ok(log)
    }

    /// Every title of a log.
    pub fn titles(&self, log: &Log, activities: &[Activity]) -> anyhow::Result<Arc<Vec<Title>>> {
        let is_kept = self.look()? && self.kept.borrow().log.as_ref().is_some_and(|kept| kept.is(log));
        let notes = Notes::read(&self.conn)?;
        if !is_kept || log.timer().is_some() {
            return Ok(Arc::new(titles::titles(log, activities, &notes)));
        }
        let mut kept = self.kept.borrow_mut();
        let is_same = |old: &&Titles| old.log.is(log) && old.activities == activities && old.notes == notes;
        if let Some(titles) = kept.titles.as_ref().filter(is_same) {
            let is_new = || *titles.all == titles::titles(log, activities, &notes);
            debug_assert!(is_new(), "the titles that were kept are old ones");
            return Ok(titles.all.clone());
        }
        let all = Arc::new(titles::titles(log, activities, &notes));
        kept.titles =
            Some(Titles { all: all.clone(), log: log.clone(), activities: activities.to_vec(), notes });
        Ok(all)
    }

    /// What is known about all titles.
    pub fn known(&self) -> rusqlite::Result<Arc<Known>> {
        if !self.look()? {
            return Ok(Arc::new(Known::read(&self.conn)?));
        }
        let kept = self.kept.borrow().known.clone();
        if let Some(known) = kept {
            debug_assert!(*known == Known::read(&self.conn)?, "the facts that were kept are old ones");
            return Ok(known);
        }
        let known = Arc::new(Known::read(&self.conn)?);
        if self.can_keep() {
            self.kept.borrow_mut().known = Some(known.clone());
        }
        Ok(known)
    }

    /// The words they have met.
    pub fn vocabulary(&self) -> rusqlite::Result<Arc<Vocabulary>> {
        if !self.look()? {
            return Ok(Arc::new(Vocabulary::read(&self.conn)?));
        }
        let kept = self.kept.borrow().vocabulary.clone();
        if let Some(words) = kept {
            debug_assert!(*words == Vocabulary::read(&self.conn)?, "the words that were kept are old ones");
            return Ok(words);
        }
        let words = Arc::new(Vocabulary::read(&self.conn)?);
        self.kept.borrow_mut().vocabulary = Some(words.clone());
        Ok(words)
    }

    /// What the log says about each achievement.
    pub fn standings(&self, from: &Sources) -> anyhow::Result<Arc<Vec<Standing>>> {
        let is_kept = self.look()? && self.kept.borrow().log.as_ref().is_some_and(|kept| kept.is(from.log));
        if !is_kept || from.log.timer().is_some() {
            return Ok(Arc::new(achievements::look(&self.conn, from)?));
        }
        let kept = self.kept.borrow().standings.clone();
        if let Some((_, standings)) = kept.filter(|(day, _)| *day == from.log.today) {
            debug_assert!(
                *standings == achievements::look(&self.conn, from)?,
                "the achievements that were kept are old ones"
            );
            return Ok(standings);
        }
        let standings = Arc::new(achievements::look(&self.conn, from)?);
        self.kept.borrow_mut().standings = Some((from.log.today, standings.clone()));
        Ok(standings)
    }
}

fn locked(changes: &Mutex<Changes>) -> MutexGuard<'_, Changes> {
    changes.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Deref for Still<'_> {
    type Target = Store;

    fn deref(&self) -> &Store {
        self.0
    }
}

impl DerefMut for Still<'_> {
    fn deref_mut(&mut self) -> &mut Store {
        self.0
    }
}

impl Drop for Still<'_> {
    fn drop(&mut self) {
        self.0.still = false;
        if let Err(error) = self.0.conn.execute_batch("ROLLBACK") {
            tracing::error!("A look at the database doesn't end: {error}");
        }
    }
}

impl From<Connection> for Store {
    fn from(conn: Connection) -> Self {
        Self::new(conn)
    }
}

impl Deref for Store {
    type Target = Connection;

    fn deref(&self) -> &Connection {
        &self.conn
    }
}

impl DerefMut for Store {
    fn deref_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }
}
