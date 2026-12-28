//! What an app sent, as rows. A row reads the same whether it came in the
//! app's SQLite file or as JSON with the names of the file's columns, so each
//! app needs only one reader.

use std::path::Path;

use chrono::{DateTime, Datelike, Duration, Utc};
use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;

use crate::error::{Error, Result};
use crate::fields::{YEARS, shown};
use crate::ingest::{Batch, Payload};

/// An app and the tables Michi reads.
pub struct App {
    pub name: &'static str,
    /// What its file is called.
    pub file: &'static str,
    /// The first one is where JSON rows without a “table” belong.
    pub tables: &'static [Table],
}

pub struct Table {
    pub name: &'static str,
    /// The columns a file has to have. The first one names a row in messages.
    pub needs: &'static [&'static str],
    /// More that can be there: from newer versions, or only in JSON.
    pub takes: &'static [&'static str],
    /// Whether a file can be without the table.
    pub optional: bool,
}

impl Table {
    fn columns(&self) -> impl Iterator<Item = &'static str> {
        self.needs.iter().chain(self.takes).copied()
    }
}

enum Sent<'a> {
    Rows(&'a [Value]),
    File(Connection),
}

pub struct Tables<'a> {
    app: &'static App,
    sent: Sent<'a>,
    now: DateTime<Utc>,
}

/// One row. Every getter that can fail gives a sentence for
/// [`crate::ingest::Report::problems`].
pub struct Row {
    table: &'static Table,
    values: Vec<Value>,
    now: DateTime<Utc>,
}

impl<'a> Tables<'a> {
    /// Refuses what isn't this app's.
    pub fn open(batch: &'a Batch, app: &'static App) -> Result<Self> {
        let sent = match &batch.payload {
            Payload::Nothing | Payload::Copy(_) => {
                return Err(Error::field(
                    "file",
                    format!("Nothing was sent. Send {}, or its rows as JSON.", app.file),
                ));
            }
            Payload::Rows(rows) => {
                check_rows(rows, app)?;
                Sent::Rows(rows)
            }
            Payload::File(path) => {
                let conn = open_file(path).map_err(broken)?;
                check_file(&conn, app)?;
                Sent::File(conn)
            }
        };
        Ok(Self { app, sent, now: batch.now })
    }

    /// The app's database, if that is what was sent.
    pub fn file(&self) -> Option<&Connection> {
        match &self.sent {
            Sent::File(conn) => Some(conn),
            Sent::Rows(_) => None,
        }
    }

    /// Reads each row of a table. One that `read` refuses goes into `problems`.
    pub fn read<T>(
        &self,
        table: &str,
        problems: &mut Vec<String>,
        mut read: impl FnMut(&Row) -> std::result::Result<T, String>,
    ) -> Result<Vec<T>> {
        let table = self.app.tables.iter().find(|known| known.name == table).expect("the app has the table");
        let mut found = Vec::new();
        let mut take = |values: Vec<Value>, place: usize| {
            let row = Row { table, values, now: self.now };
            match read(&row) {
                Ok(item) => found.push(item),
                Err(why) => {
                    let id = row.id(table.needs[0]).unwrap_or_else(|_| format!("(row {place})"));
                    problems.push(format!("{} {id}: {why} It was left out.", table.name));
                }
            }
        };
        match &self.sent {
            Sent::Rows(rows) => {
                let main = self.app.tables[0].name;
                for (place, row) in (1..).zip(*rows) {
                    if row["table"].as_str().unwrap_or(main) == table.name {
                        take(table.columns().map(|column| row[column].clone()).collect(), place);
                    }
                }
            }
            Sent::File(conn) => {
                let have = columns(conn, table.name).map_err(broken)?;
                if have.is_empty() {
                    return Ok(found);
                }
                let wanted: Vec<_> = table
                    .columns()
                    .map(|column| if have.iter().any(|name| name == column) { column } else { "NULL" })
                    .collect();
                let sql = format!("SELECT {} FROM {} ORDER BY rowid", wanted.join(", "), table.name);
                let mut statement = conn.prepare(&sql).map_err(broken)?;
                let mut rows = statement.query([]).map_err(broken)?;
                let mut place = 0;
                while let Some(row) = rows.next().map_err(broken)? {
                    place += 1;
                    let values = (0..wanted.len())
                        .map(|index| row.get_ref(index).map(as_json))
                        .collect::<rusqlite::Result<_>>()
                        .map_err(broken)?;
                    take(values, place);
                }
            }
        }
        Ok(found)
    }
}

/// The file belongs to the app, so what is wrong with it isn't Michi's fault.
pub fn broken(error: impl std::fmt::Display) -> Error {
    Error::field(
        "file",
        format!("The file can’t be read: {error}. Copy it again while the app is closed, and send that."),
    )
}

/// Opens an app's database without changing anything. Newer changes that are
/// still in a WAL beside it are read too. Without one the file is taken as it
/// is, or SQLite would make files next to it.
pub fn open_file(path: &Path) -> rusqlite::Result<Connection> {
    let beside = |end: &str| {
        let mut name = path.as_os_str().to_owned();
        name.push(end);
        Path::new(&name).exists()
    };
    let as_it_is = if beside("-wal") || beside("-journal") { "" } else { "&immutable=1" };
    let name = path.to_string_lossy().replace('%', "%25").replace('?', "%3f").replace('#', "%23");
    let flags =
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX | OpenFlags::SQLITE_OPEN_URI;
    let conn = Connection::open_with_flags(format!("file:{name}?mode=ro{as_it_is}"), flags)?;
    conn.busy_timeout(std::time::Duration::from_secs(5))?;
    // The file comes from elsewhere: nothing in its schema may do anything.
    conn.pragma_update(None, "trusted_schema", "OFF")?;
    Ok(conn)
}

fn columns(conn: &Connection, table: &str) -> rusqlite::Result<Vec<String>> {
    conn.prepare("SELECT name FROM pragma_table_info(?1)")?.query_map([table], |row| row.get(0))?.collect()
}

fn check_file(conn: &Connection, app: &App) -> Result<()> {
    for table in app.tables {
        let have = columns(conn, table.name).map_err(broken)?;
        if have.is_empty() {
            if table.optional {
                continue;
            }
            return Err(Error::field(
                "file",
                format!(
                    "This isn’t {}’s data: it has no table “{}”. Send {}.",
                    app.name, table.name, app.file
                ),
            ));
        }
        if let Some(missing) = table.needs.iter().find(|column| !have.iter().any(|name| name == *column)) {
            return Err(Error::field(
                "file",
                format!(
                    "The table “{}” has no column “{missing}”. Check that this is {}. If {} was just updated, \
                     Michi may need an update too.",
                    table.name, app.file, app.name
                ),
            ));
        }
    }
    Ok(())
}

/// What is said here is kept with the run and shown in Settings, so it has nothing
/// of what was sent in it: that could be a line they have read.
fn check_rows(rows: &[Value], app: &App) -> Result<()> {
    for row in rows {
        if !row.is_object() {
            return Err(Error::field(
                "rows",
                "“rows” has something in it that isn’t an object. Send only objects.",
            ));
        }
        let table = &row["table"];
        if !table.is_null() && !app.tables.iter().any(|known| table.as_str() == Some(known.name)) {
            let known: Vec<_> = app.tables.iter().map(|table| format!("“{}”", table.name)).collect();
            return Err(Error::field(
                "table",
                format!("“table” has a name that isn’t in {}. Send one of {}.", app.name, known.join(", ")),
            ));
        }
    }
    Ok(())
}

fn as_json(value: ValueRef<'_>) -> Value {
    match value {
        ValueRef::Integer(number) => number.into(),
        ValueRef::Real(number) => number.into(),
        ValueRef::Text(text) => String::from_utf8_lossy(text).into(),
        ValueRef::Null | ValueRef::Blob(_) => Value::Null,
    }
}

/// A number, also one that was written as text: GSM has columns of both kinds.
fn number(value: &Value) -> Option<f64> {
    value.as_f64().or_else(|| value.as_str()?.trim().parse().ok()).filter(|number| number.is_finite())
}

impl Row {
    pub fn value(&self, name: &str) -> &Value {
        let index = self.table.columns().position(|column| column == name);
        &self.values[index.unwrap_or_else(|| panic!("{} doesn't list {name}", self.table.name))]
    }

    fn need(&self, name: &str) -> std::result::Result<&Value, String> {
        match self.value(name) {
            Value::Null => Err(format!("“{name}” is missing.")),
            value => Ok(value),
        }
    }

    /// Text without the spaces around it, empty if there is none.
    pub fn text(&self, name: &str) -> &str {
        self.value(name).as_str().unwrap_or_default().trim()
    }

    /// An ID, which can be text or a number.
    pub fn id(&self, name: &str) -> std::result::Result<String, String> {
        match self.need(name)? {
            Value::String(text) if !text.trim().is_empty() => Ok(text.trim().to_owned()),
            Value::Number(number) => Ok(number.to_string()),
            other => Err(format!("“{name}” is {}.", shown(other))),
        }
    }

    pub fn whole(&self, name: &str) -> std::result::Result<i64, String> {
        let value = self.need(name)?;
        let number = value.as_i64().or_else(|| number(value).filter(|n| n.fract() == 0.0).map(|n| n as i64));
        number.ok_or_else(|| format!("“{name}” is {}, not a whole number.", shown(value)))
    }

    /// How many of something. None is 0.
    pub fn count(&self, name: &str) -> std::result::Result<i64, String> {
        match self.value(name) {
            Value::Null => Ok(0),
            value => match self.whole(name)? {
                count @ 0..=1_000_000_000 => Ok(count),
                _ => Err(format!("“{name}” is {}, which can’t be right.", shown(value))),
            },
        }
    }

    /// A length in seconds or milliseconds (`unit` microseconds), in microseconds.
    pub fn length(&self, name: &str, unit: i64) -> std::result::Result<i64, String> {
        let value = self.need(name)?;
        number(value)
            .map(|number| (number * unit as f64).round())
            .filter(|length| (0.0..1e15).contains(length))
            .map(|length| length as i64)
            .ok_or_else(|| format!("“{name}” is {}, not a length of time.", shown(value)))
    }

    /// A Unix time in seconds or milliseconds (`unit` microseconds), in microseconds.
    pub fn at(&self, name: &str, unit: i64) -> std::result::Result<i64, String> {
        let value = self.need(name)?;
        let at = value
            .as_i64()
            .and_then(|number| number.checked_mul(unit))
            .or_else(|| number(value).map(|number| (number * unit as f64).round() as i64));
        self.possible(name, at.and_then(DateTime::from_timestamp_micros)).map(|at| at.timestamp_micros())
    }

    /// A time written as text, such as 2026-12-18T13:05:00.000Z.
    pub fn instant(&self, name: &str) -> std::result::Result<DateTime<Utc>, String> {
        let text = self.need(name)?.as_str().and_then(|text| DateTime::parse_from_rfc3339(text).ok());
        self.possible(name, text.map(|at| at.to_utc()))
    }

    /// Refuses a time that can only be a mistake. A clock can be a little fast.
    fn possible(&self, name: &str, at: Option<DateTime<Utc>>) -> std::result::Result<DateTime<Utc>, String> {
        let at = at
            .filter(|at| YEARS.contains(&at.year()))
            .ok_or_else(|| format!("“{name}” is {}, not a time.", shown(self.value(name))))?;
        if at > self.now + Duration::minutes(5) {
            return Err(format!("“{name}” is in the future. Check the device’s clock."));
        }
        Ok(at)
    }
}
