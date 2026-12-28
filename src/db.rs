//! The SQLite database: opening it, migrations, the first rows, and the reads
//! and writes every part needs.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Context, bail};
use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::types::ValueRef;
use rusqlite::{Connection, ErrorCode, OptionalExtension, Row, Transaction, TransactionBehavior, params};
use tokio::sync::Mutex;

use crate::days::{Calendar, DEFAULT_ROLLOVER};
use crate::facts;
use crate::kept::Store;
use crate::model::{Activity, Entry, new_id, utc_text};

/// Schema changes in order. `PRAGMA user_version` records how many have run,
/// so never edit one that has shipped: add another file.
const MIGRATIONS: &[&str] = &[
    include_str!("schema/001_start.sql"),
    include_str!("schema/002_anki_collection.sql"),
    include_str!("schema/003_app_records.sql"),
    include_str!("schema/004_read_only_devices.sql"),
    include_str!("schema/005_titles.sql"),
    include_str!("schema/006_covers.sql"),
    include_str!("schema/007_jiten.sql"),
    include_str!("schema/008_colours.sql"),
    include_str!("schema/009_fixes.sql"),
    include_str!("schema/010_anki_cards.sql"),
    include_str!("schema/011_words.sql"),
    include_str!("schema/012_kanji.sql"),
    include_str!("schema/013_plans.sql"),
    include_str!("schema/014_lines.sql"),
    include_str!("schema/015_finish.sql"),
    include_str!("schema/016_achievements.sql"),
    include_str!("schema/017_bsm.sql"),
];

/// The version a database is at once every migration has run.
const LATEST: u32 = MIGRATIONS.len() as u32;

/// The default activities, in Tidepool's order: (builtin key, name). The
/// position is also the colour slot: blue, orange, aqua, yellow, magenta, green.
const DEFAULT_ACTIVITIES: &[(&str, &str)] = &[
    ("anki", "Anki"),
    ("visual_novels", "Visual novels"),
    ("reading", "Reading"),
    ("watching", "Watching"),
    ("listening", "Listening"),
    ("study", "Study"),
];

/// Opens the database, making it (and its folder) if needed, and brings it up
/// to date.
pub fn open(path: &Path) -> anyhow::Result<Connection> {
    if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
        make_private_dir(dir).with_context(|| format!("Can't make the folder {}", dir.display()))?;
    }
    let mut conn = Connection::open(path).with_context(|| format!("Can't open {}", path.display()))?;
    prepare(&mut conn).with_context(|| format!("Can't set up {}", path.display()))?;
    Ok(conn)
}

/// The log is private: a folder made here is for this user only.
fn make_private_dir(dir: &Path) -> std::io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(dir)
}

/// Settings of the connection, then migrations.
pub fn prepare(conn: &mut Connection) -> anyhow::Result<()> {
    set_up(conn)?;
    migrate(conn)?;
    facts::complete_covers(conn).context("The covers can't be completed")
}

fn set_up(conn: &Connection) -> rusqlite::Result<()> {
    // `michi token add` may write while the server does.
    conn.busy_timeout(Duration::from_secs(5))?;
    use_wal(conn)?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.pragma_update(None, "foreign_keys", "ON")
}

/// Lets reads go on during a write. A new database changes over once, and
/// SQLite doesn't always wait for its lock then (another program may be doing
/// the same), so this tries again for up to 5 seconds.
fn use_wal(conn: &Connection) -> rusqlite::Result<()> {
    let give_up = Instant::now() + Duration::from_secs(5);
    loop {
        match conn.pragma_update_and_check(None, "journal_mode", "WAL", |_| Ok(())) {
            Err(error)
                if error.sqlite_error_code() == Some(ErrorCode::DatabaseBusy) && Instant::now() < give_up =>
            {
                std::thread::sleep(Duration::from_millis(20));
            }
            result => return result,
        }
    }
}

/// How many migrations have run.
pub fn schema_version(conn: &Connection) -> rusqlite::Result<u32> {
    conn.query_row("PRAGMA user_version", [], |row| row.get(0))
}

/// All or nothing, and safe when two programs start at once: the version is
/// read again once this one holds the write lock.
fn migrate(conn: &mut Connection) -> anyhow::Result<()> {
    if schema_version(conn)? == LATEST {
        return Ok(());
    }
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let done = schema_version(&tx)?;
    if done > LATEST {
        bail!(
            "The database is at version {done}, and this Michi only knows up to version {LATEST}. \
             Start the newer Michi, or restore a backup from before the update."
        );
    }
    for (version, sql) in (1u32..).zip(MIGRATIONS).skip(done as usize) {
        tx.execute_batch(sql).with_context(|| format!("Migration {version} failed"))?;
        tx.pragma_update(None, "user_version", version)?;
    }
    if done == 0 {
        add_default_activities(&tx)?;
    }
    tx.commit()?;
    Ok(())
}

fn add_default_activities(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    for (position, (builtin, name)) in (0u32..).zip(DEFAULT_ACTIVITIES) {
        tx.execute(
            "INSERT INTO activities (id, name, colour, builtin, position) VALUES (?1, ?2, ?3, ?4, ?3)",
            params![new_id(), name, position, builtin],
        )?;
    }
    Ok(())
}

/// The database as the server shares it: one connection, used off the async
/// threads, and one more for as long as a long job runs.
///
/// Whoever waits for its turn holds no thread. With one for each, twenty calls
/// at once were twenty threads, and glibc keeps memory for every thread.
#[derive(Clone)]
pub struct Db {
    main: Arc<Mutex<Store>>,
    /// Held by whoever changes something, and always taken before `main`.
    writing: Arc<Mutex<()>>,
    /// Whether a job is running that `main` can look past.
    at_work: Arc<AtomicBool>,
}

impl Db {
    pub fn new(store: Store) -> Self {
        Self { main: Arc::new(Mutex::new(store)), writing: Arc::default(), at_work: Arc::default() }
    }

    /// Runs a function that may change something, after a job that is running.
    pub async fn call<T, F>(&self, run: F) -> anyhow::Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Store) -> anyhow::Result<T> + Send + 'static,
    {
        let db = self.clone();
        whole(async move {
            let writing = db.writing.lock_owned().await;
            let mut store = db.main.lock_owned().await;
            apart(move || {
                let _writing = writing;
                run(&mut store)
            })
            .await
        })
        .await
    }

    /// Runs a function that only looks. It doesn't wait for a job: until that is
    /// done, it sees the database as it was before. It can note something on
    /// the way, such as a milestone, but not if it is in a transaction already.
    pub async fn look<T, F>(&self, run: F) -> anyhow::Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Store) -> anyhow::Result<T> + Send + 'static,
    {
        let db = self.clone();
        whole(async move {
            let mut store = db.main.lock_owned().await;
            let at_work = db.at_work.load(Ordering::SeqCst);
            apart(move || if at_work { run(&mut *store.still()?) } else { run(&mut store) }).await
        })
        .await
    }

    /// Runs a function that can take seconds, such as an import, on a connection
    /// of its own.
    pub async fn job<T, F>(&self, run: F) -> anyhow::Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> anyhow::Result<T> + Send + 'static,
    {
        let db = self.clone();
        whole(async move {
            let writing = db.writing.lock_owned().await;
            let at_work = AtWork::begin(db.at_work);
            // Whoever is looking since before that may be noting something.
            let mut store = db.main.lock_owned().await;
            let file = store.path().filter(|path| !path.is_empty()).map(PathBuf::from);
            apart(move || {
                let _held = (writing, at_work);
                // One in memory has no second connection.
                let Some(file) = file else { return run(&mut store) };
                drop(store);
                let mut conn = Connection::open(file)?;
                set_up(&conn)?;
                run(&mut conn)
            })
            .await
        })
        .await
    }
}

/// Says that a job is running, until it is dropped.
struct AtWork(Arc<AtomicBool>);

impl AtWork {
    fn begin(at_work: Arc<AtomicBool>) -> Self {
        at_work.store(true, Ordering::SeqCst);
        Self(at_work)
    }
}

impl Drop for AtWork {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// Goes on to the end, also if whoever asked has gone: what they saved is saved.
async fn whole<T: Send + 'static>(
    work: impl Future<Output = anyhow::Result<T>> + Send + 'static,
) -> anyhow::Result<T> {
    tokio::spawn(work).await?
}

async fn apart<T: Send + 'static>(
    work: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
) -> anyhow::Result<T> {
    tokio::task::spawn_blocking(work).await?
}

pub fn setting(conn: &Connection, key: &str) -> rusqlite::Result<Option<String>> {
    conn.query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| row.get(0)).optional()
}

pub fn set_setting(conn: &Connection, key: &str, value: &str) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

/// The rollover hour and time zones, for working out days.
pub fn calendar(conn: &Connection) -> anyhow::Result<Calendar> {
    let rollover = match setting(conn, "rollover_hour")? {
        Some(hour) => {
            hour.parse().with_context(|| format!("The setting rollover_hour is “{hour}”, not an hour"))?
        }
        None => DEFAULT_ROLLOVER,
    };
    let zones = conn
        .prepare_cached("SELECT effective_from, tz FROM zones")?
        .query_map([], |row| Ok((row.get::<_, DateTime<Utc>>(0)?, row.get::<_, String>(1)?)))?
        .map(|row| {
            let (from, name) = row?;
            let tz =
                name.parse().map_err(|_| anyhow::anyhow!("“{name}” in the table zones isn't a time zone"))?;
            Ok((from, tz))
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    Calendar::new(rollover, zones)
        .context("The rollover hour has to be 0 to 23, and the table zones needs a row")
}

/// Every activity, archived ones too, in the order pages show them.
pub fn activities(conn: &Connection) -> rusqlite::Result<Vec<Activity>> {
    conn.prepare_cached(
        "SELECT id, name, colour, builtin, position, archived FROM activities ORDER BY position, id",
    )?
    .query_map([], |row| {
        Ok(Activity {
            id: row.get(0)?,
            name: row.get(1)?,
            colour: row.get(2)?,
            builtin: row.get(3)?,
            position: row.get(4)?,
            archived: row.get(5)?,
        })
    })?
    .collect()
}

/// Adds an activity after the others. Without a colour it gets the first one
/// nothing has, or else the next one round.
pub fn add_activity(conn: &Connection, name: &str, colour: Option<i64>) -> rusqlite::Result<String> {
    let all = activities(conn)?;
    let position = all.iter().map(|activity| activity.position + 1).max().unwrap_or(0);
    let free = (0..8).find(|slot| all.iter().all(|activity| i64::from(activity.colour) != *slot));
    let id = new_id();
    conn.execute(
        "INSERT INTO activities (id, name, colour, position) VALUES (?1, ?2, ?3, ?4)",
        params![id, name, colour.or(free).unwrap_or(position % 8), position],
    )?;
    Ok(id)
}

const ENTRY_COLUMNS: &str = "id, activity_id, title, start_at, end_at, utc_offset_min, seconds, chars, \
     lines, cards_mined, source, via, device_id, detail, edited, hidden, source_key, updated_at";

/// A time as the tables have it, `2026-12-18T20:00:00.000Z`. Reading ten years
/// of entries takes half as long as with the parser for every form of a time.
fn moment(row: &Row<'_>, column: usize) -> rusqlite::Result<Option<DateTime<Utc>>> {
    let quick = |text: &[u8]| {
        let [
            year @ ..,
            b'-',
            m1,
            m2,
            b'-',
            d1,
            d2,
            b'T',
            h1,
            h2,
            b':',
            n1,
            n2,
            b':',
            s1,
            s2,
            b'.',
            f1,
            f2,
            f3,
            b'Z',
        ] = text
        else {
            return None;
        };
        let number = |digits: &[u8]| {
            digits
                .iter()
                .try_fold(0, |sum, digit| digit.is_ascii_digit().then(|| sum * 10 + u32::from(digit - b'0')))
        };
        NaiveDate::from_ymd_opt(number(year)? as i32, number(&[*m1, *m2])?, number(&[*d1, *d2])?)?
            .and_hms_milli_opt(
                number(&[*h1, *h2])?,
                number(&[*n1, *n2])?,
                number(&[*s1, *s2])?,
                number(&[*f1, *f2, *f3])?,
            )
            .map(|time| time.and_utc())
    };
    match row.get_ref(column)? {
        ValueRef::Text(text) if text.len() == 24 => match quick(text) {
            Some(time) => Ok(Some(time)),
            None => row.get(column),
        },
        _ => row.get(column),
    }
}

/// The same for a column that always has one.
fn moment_in(row: &Row<'_>, column: usize) -> rusqlite::Result<DateTime<Utc>> {
    // Without a time, the usual way says what is wrong.
    moment(row, column)?.map_or_else(|| row.get(column), Ok)
}

fn entry_from(row: &Row<'_>) -> rusqlite::Result<Entry> {
    Ok(Entry {
        id: row.get(0)?,
        activity_id: row.get(1)?,
        title: row.get(2)?,
        start_at: moment_in(row, 3)?,
        end_at: moment(row, 4)?,
        utc_offset_min: row.get(5)?,
        seconds: row.get(6)?,
        chars: row.get(7)?,
        lines: row.get(8)?,
        cards_mined: row.get(9)?,
        source: row.get(10)?,
        via: row.get(11)?,
        device_id: row.get(12)?,
        detail: row.get(13)?,
        edited: row.get(14)?,
        hidden: row.get(15)?,
        source_key: row.get(16)?,
        updated_at: moment_in(row, 17)?,
    })
}

const ENTRY_VALUES: &str = "?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18";

/// Adds an entry. Fails if its `source_key` is already there.
pub fn insert_entry(conn: &Connection, entry: &Entry) -> rusqlite::Result<()> {
    write_entry(conn, entry, &format!("INSERT INTO entries ({ENTRY_COLUMNS}) VALUES ({ENTRY_VALUES})"))
}

/// Writes every column of the entry with this ID.
pub fn update_entry(conn: &Connection, entry: &Entry) -> rusqlite::Result<()> {
    write_entry(
        conn,
        entry,
        &format!("UPDATE entries SET ({ENTRY_COLUMNS}) = ({ENTRY_VALUES}) WHERE id = ?1"),
    )
}

fn write_entry(conn: &Connection, entry: &Entry, sql: &str) -> rusqlite::Result<()> {
    conn.prepare_cached(sql)?.execute(params![
        entry.id,
        entry.activity_id,
        entry.title,
        utc_text(entry.start_at),
        entry.end_at.map(utc_text),
        entry.utc_offset_min,
        entry.seconds,
        entry.chars,
        entry.lines,
        entry.cards_mined,
        entry.source,
        entry.via,
        entry.device_id,
        entry.detail,
        entry.edited,
        entry.hidden,
        entry.source_key,
        utc_text(entry.updated_at),
    ])?;
    Ok(())
}

pub fn entry(conn: &Connection, id: &str) -> rusqlite::Result<Option<Entry>> {
    conn.prepare_cached(&format!("SELECT {ENTRY_COLUMNS} FROM entries WHERE id = ?1"))?
        .query_row([id], entry_from)
        .optional()
}

/// The entry with a `source_key`, hidden or not.
pub fn entry_by_key(conn: &Connection, key: &str) -> rusqlite::Result<Option<Entry>> {
    conn.prepare_cached(&format!("SELECT {ENTRY_COLUMNS} FROM entries WHERE source_key = ?1"))?
        .query_row([key], entry_from)
        .optional()
}

/// The timer that is running, if one is.
pub fn running_timer(conn: &Connection) -> rusqlite::Result<Option<Entry>> {
    conn.prepare_cached(&format!("SELECT {ENTRY_COLUMNS} FROM entries WHERE end_at IS NULL AND hidden = 0"))?
        .query_row([], entry_from)
        .optional()
}

/// Every entry that counts, in no order, with the number of its row.
pub fn rows_that_count(conn: &Connection) -> rusqlite::Result<Vec<(i64, Arc<Entry>)>> {
    // SQLite takes three times as long if it has to give them in order.
    conn.prepare_cached(&format!("SELECT {ENTRY_COLUMNS}, rowid FROM entries WHERE hidden = 0"))?
        .query_map([], |row| Ok((row.get(18)?, Arc::new(entry_from(row)?))))?
        .collect()
}

pub fn how_many_count(conn: &Connection) -> rusqlite::Result<i64> {
    conn.prepare_cached("SELECT count(*) FROM entries WHERE hidden = 0")?.query_row([], |row| row.get(0))
}

/// The entry in a row, if there is one that counts.
pub fn row_that_counts(conn: &Connection, row: i64) -> rusqlite::Result<Option<Entry>> {
    conn.prepare_cached(&format!("SELECT {ENTRY_COLUMNS} FROM entries WHERE rowid = ?1 AND hidden = 0"))?
        .query_row([row], entry_from)
        .optional()
}

/// Characters with no time of their own: day, source, characters.
pub fn day_chars(conn: &Connection) -> rusqlite::Result<Vec<(NaiveDate, String, i64)>> {
    conn.prepare_cached("SELECT day, source, chars FROM day_chars")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
        .collect()
}

/// Different cards answered in Anki on each day.
pub fn cards_by_day(conn: &Connection) -> rusqlite::Result<Vec<(NaiveDate, i64)>> {
    conn.prepare_cached("SELECT day, cards FROM anki_days")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect()
}

/// Cards known at the end of each day with Anki reviews.
pub fn known_cards(conn: &Connection) -> rusqlite::Result<BTreeMap<NaiveDate, i64>> {
    conn.prepare_cached("SELECT day, known_cards FROM anki_days")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect()
}

/// The entries that overlap a stretch of time, hidden ones too, oldest first.
/// A running timer overlaps everything after its start.
pub fn entries_between(
    conn: &Connection,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> rusqlite::Result<Vec<Entry>> {
    conn.prepare_cached(&format!(
        "SELECT {ENTRY_COLUMNS} FROM entries
         WHERE start_at < ?2 AND (end_at IS NULL OR end_at > ?1) ORDER BY start_at, id"
    ))?
    .query_map([utc_text(from), utc_text(to)], entry_from)?
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_read_as_the_library_reads_it() {
        let conn = Connection::open_in_memory().unwrap();
        let read = |text: &str| {
            conn.query_row("SELECT ?1", [text], |row| {
                Ok((moment(row, 0).ok().flatten(), row.get::<_, DateTime<Utc>>(0).ok()))
            })
            .unwrap()
        };
        for text in ["2026-12-18T20:00:00.000Z", "2024-02-29T23:59:59.999Z", "1970-01-01T00:00:00.007Z"] {
            let (mine, usual) = read(text);
            assert!(mine.is_some(), "{text}");
            assert_eq!((mine, mine.map(utc_text).as_deref()), (usual, Some(text)));
        }
        // Other forms, and what is no time at all.
        for text in [
            "2026-12-18T20:00:00Z",
            "2026-12-18 20:00:00.000",
            "2026-12-18T20:00:00+09:00",
            "2026-02-30T20:00:00.000Z",
            "2026-12-18T24:00:00.000Z",
            "2026-12-18T20:00:0x.000Z",
            "today",
            "",
        ] {
            let (mine, usual) = read(text);
            assert_eq!(mine, usual, "{text}");
        }
        let nothing =
            conn.query_row("SELECT NULL", [], |row| Ok((moment(row, 0)?, moment_in(row, 0).is_err())));
        assert_eq!(nothing.unwrap(), (None, true));
    }
}
