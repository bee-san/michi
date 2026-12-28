//! What a device or a page can do to the log: add, change, delete and restore
//! entries, and run the timer.

use chrono::{DateTime, Duration, FixedOffset, SecondsFormat, SubsecRound, Utc};
use rusqlite::Connection;
use serde_json::{Value, json};

use crate::copies;
use crate::days::Calendar;
use crate::db;
use crate::error::{Error, Result};
use crate::fields::{Fields, Sent, need};
use crate::model::{Activity, Entry, Hidden, Source, new_id};

/// The start of the `source_key` of an entry a device added, so that its own
/// keys can't meet those of a source.
const ADDED: &str = "added:";

/// The longest entry that can be added, in minutes.
const LONGEST: i64 = 24 * 60;

/// The most characters one entry can have.
const MOST_CHARACTERS: i64 = 10_000_000;

const HOW_LONG: &str = "Send “start” and “end”, or “minutes”.";

/// A moment as the API writes it: local time with its offset.
pub fn local_text(at: DateTime<Utc>, offset_min: i32) -> String {
    let offset = FixedOffset::east_opt(offset_min * 60).expect("the database only takes real offsets");
    at.with_timezone(&offset).to_rfc3339_opts(SecondsFormat::Secs, false)
}

/// An entry as the API writes it.
pub fn json(entry: &Entry, activities: &[Activity], now: DateTime<Utc>) -> Value {
    let name =
        activities.iter().find(|activity| activity.id == entry.activity_id).map(|activity| &activity.name);
    let seconds = entry
        .seconds
        .unwrap_or_else(|| (entry.end_or(now) - entry.start_at).num_milliseconds() as f64 / 1000.0);
    json!({
        "id": entry.id,
        "activity": name,
        "activity_id": entry.activity_id,
        "title": entry.title,
        "start": local_text(entry.start_at, entry.utc_offset_min),
        "end": entry.end_at.map(|end| local_text(end, entry.utc_offset_min)),
        "seconds": seconds.round() as i64,
        "characters": entry.chars,
        "lines": entry.lines,
        "cards_mined": entry.cards_mined,
        "source": entry.source,
        "source_key": entry.source_key.as_deref().map(|key| key.strip_prefix(ADDED).unwrap_or(key)),
        "edited": entry.edited,
        "deleted": entry.hidden == Hidden::Deleted,
    })
}

/// The activity in the field “activity”: its ID, its built-in key such as
/// `visual_novels`, or its name.
pub fn find_activity(conn: &Connection, sent: &str) -> Result<Activity> {
    let mut all = db::activities(conn)?;
    let found = all
        .iter()
        .position(|activity| activity.id == sent)
        .or_else(|| all.iter().position(|activity| activity.builtin.as_deref() == Some(sent)))
        .or_else(|| all.iter().position(|activity| activity.name.eq_ignore_ascii_case(sent)));
    if let Some(index) = found {
        return Ok(all.swap_remove(index));
    }
    let names: Vec<_> = all.iter().filter(|a| !a.archived).map(|a| format!("“{}”", a.name)).collect();
    Err(Error::field(
        "activity",
        format!("There is no activity “{sent}”. Send one of {}, or add it first.", names.join(", ")),
    ))
}

/// When something was, as far as the request says.
struct Times {
    start: Option<Sent>,
    end: Option<Sent>,
    minutes: Option<i64>,
}

impl Times {
    fn take(fields: &mut Fields) -> Result<Self> {
        Ok(Self {
            start: fields.time("start")?,
            end: fields.time("end")?,
            minutes: fields.whole("minutes", 1..=LONGEST)?,
        })
    }

    fn is_empty(&self) -> bool {
        self.start.is_none() && self.end.is_none() && self.minutes.is_none()
    }

    /// The offset they sent, or else the one of the place they were in then.
    fn offset(&self, calendar: &Calendar, start: DateTime<Utc>) -> i32 {
        let sent = [self.start, self.end].into_iter().flatten().find_map(|time| time.offset);
        sent.unwrap_or_else(|| calendar.offset_at(start))
    }

    /// Start and end. `old` is what the entry has now, if it exists.
    fn resolve(
        &self,
        old: Option<(DateTime<Utc>, Option<DateTime<Utc>>)>,
        now: DateTime<Utc>,
    ) -> Result<(DateTime<Utc>, DateTime<Utc>)> {
        let start = self.start.map(|time| time.at);
        let end = self.end.map(|time| time.at);
        let (start, end) = match (start, end, self.minutes.map(Duration::minutes)) {
            (Some(_), Some(_), Some(_)) => {
                return Err(Error::field(
                    "minutes",
                    "“start”, “end” and “minutes” were all sent. Leave one of them out.",
                ));
            }
            (None, Some(end), Some(length)) => (end - length, end),
            (start, None, Some(length)) => match start.or(old.map(|old| old.0)) {
                Some(start) => (start, start + length),
                None => (now - length, now),
            },
            (None, None, None) if old.is_none() => {
                return Err(Error::field("minutes", format!("The entry has no length. {HOW_LONG}")));
            }
            (start, end, None) => (
                need(start.or(old.map(|old| old.0)), "start", HOW_LONG)?,
                need(end.or(old.and_then(|old| old.1)), "end", HOW_LONG)?,
            ),
        };
        // The field to blame: the one that was sent.
        let field = match (self.end, self.minutes) {
            (Some(_), _) => "end",
            (None, Some(_)) => "minutes",
            (None, None) => "start",
        };
        if end <= start {
            return Err(Error::field(
                field,
                "The entry would end before it starts, or at once. Check both times.",
            ));
        }
        if end - start > Duration::minutes(LONGEST) {
            return Err(Error::field(
                field,
                "The entry would be longer than 24 hours. Check both times, or add several entries.",
            ));
        }
        not_ahead(end, field, now)?;
        Ok((start, end))
    }
}

/// Refuses times in the future, except for a clock that is a little fast.
fn not_ahead(at: DateTime<Utc>, field: &str, now: DateTime<Utc>) -> Result<()> {
    if at > now + Duration::minutes(5) {
        return Err(Error::field(
            field,
            "The entry would be in the future. Send time that has passed, and check the device’s clock.",
        ));
    }
    Ok(())
}

fn seconds(start: DateTime<Utc>, end: DateTime<Utc>) -> f64 {
    (end - start).num_milliseconds() as f64 / 1000.0
}

fn find(conn: &Connection, id: &str) -> Result<Entry> {
    db::entry(conn, id)?.ok_or_else(|| {
        Error::not_found(
            "There is no entry with this ID. GET /api/v1/today and /api/v1/days/{day} list the IDs.",
        )
    })
}

fn blank(activity: Activity, device_id: Option<String>, start: DateTime<Utc>, now: DateTime<Utc>) -> Entry {
    Entry {
        id: new_id(),
        activity_id: activity.id,
        title: String::new(),
        start_at: start,
        end_at: None,
        utc_offset_min: 0,
        seconds: None,
        chars: 0,
        lines: 0,
        cards_mined: 0,
        source: Source::Timer,
        via: None,
        device_id,
        detail: None,
        edited: false,
        hidden: Hidden::No,
        source_key: None,
        updated_at: now,
    }
}

const WHICH_ACTIVITY: &str = "Send the name of one, such as “Reading”.";

/// Adds time. True if it is new; an entry whose `source_key` is already there
/// comes back as it is, also if they have changed or deleted it since.
pub fn add(
    conn: &Connection,
    now: DateTime<Utc>,
    device_id: Option<String>,
    mut fields: Fields,
) -> Result<(bool, Entry)> {
    let activity = fields.text("activity", 200)?;
    let title = fields.text("title", 500)?;
    let times = Times::take(&mut fields)?;
    let characters = fields.whole("characters", 0..=MOST_CHARACTERS)?;
    let source_key = fields.text("source_key", 200)?;
    fields.finish()?;

    if source_key.as_deref() == Some("") {
        return Err(Error::field("source_key", "“source_key” is empty. Send a UUID, or leave it out."));
    }
    let source_key = source_key.map(|key| format!("{ADDED}{key}"));
    if let Some(key) = &source_key
        && let Some(entry) = db::entry_by_key(conn, key)?
    {
        return Ok((false, entry));
    }

    let activity = find_activity(conn, &need(activity, "activity", WHICH_ACTIVITY)?)?;
    let (start, end) = times.resolve(None, now)?;
    let entry = Entry {
        title: title.unwrap_or_default(),
        end_at: Some(end),
        utc_offset_min: times.offset(&db::calendar(conn)?, start),
        seconds: Some(seconds(start, end)),
        chars: characters.unwrap_or(0),
        source: Source::Added,
        source_key,
        ..blank(activity, device_id, start, now)
    };
    db::insert_entry(conn, &entry)?;
    Ok((true, entry))
}

/// Changes what was sent and nothing else. The entry is theirs from then on:
/// reading its source again leaves it alone.
pub fn change(conn: &Connection, now: DateTime<Utc>, id: &str, mut fields: Fields) -> Result<Entry> {
    let mut entry = find(conn, id)?;
    let nothing = fields.is_empty();
    let activity = fields.text("activity", 200)?;
    let title = fields.text("title", 500)?;
    let times = Times::take(&mut fields)?;
    let characters = fields.whole("characters", 0..=MOST_CHARACTERS)?;
    fields.finish()?;

    if nothing {
        return Err(Error::new(
            axum::http::StatusCode::BAD_REQUEST,
            "Nothing was sent to change. Send “activity”, “title”, “start”, “end”, “minutes” or “characters”.",
        ));
    }
    if entry.hidden == Hidden::Deleted {
        return Err(Error::conflict("This entry was deleted. Restore it first, then change it."));
    }
    if let Some(activity) = activity {
        entry.activity_id = find_activity(conn, &activity)?.id;
    }
    entry.title = title.unwrap_or(entry.title);
    entry.chars = characters.unwrap_or(entry.chars);
    if entry.end_at.is_none() && !times.is_empty() {
        if times.end.is_some() || times.minutes.is_some() {
            return Err(Error::conflict(
                "This timer is still running. Stop it first, then change its length.",
            ));
        }
        if let Some(start) = times.start {
            not_ahead(start.at, "start", now)?;
            entry.start_at = start.at;
            entry.utc_offset_min = times.offset(&db::calendar(conn)?, start.at);
        }
    } else if !times.is_empty() {
        let (start, end) = times.resolve(Some((entry.start_at, entry.end_at)), now)?;
        if times.start.is_some() || times.end.is_some_and(|end| end.offset.is_some()) {
            entry.utc_offset_min = times.offset(&db::calendar(conn)?, start);
        }
        entry.start_at = start;
        entry.end_at = Some(end);
        entry.seconds = Some(seconds(start, end));
    }
    entry.edited = true;
    entry.updated_at = now;
    db::update_entry(conn, &entry)?;
    Ok(entry)
}

/// Stops an entry from counting. It stays in the database, so it can be
/// restored, and so its source doesn't add it again.
pub fn delete(conn: &Connection, now: DateTime<Utc>, id: &str) -> Result<Entry> {
    let mut entry = find(conn, id)?;
    if entry.hidden != Hidden::Deleted {
        entry.hidden = Hidden::Deleted;
        entry.updated_at = now;
        db::update_entry(conn, &entry)?;
    }
    Ok(entry)
}

/// Undoes [`delete`].
pub fn restore(conn: &Connection, now: DateTime<Utc>, id: &str) -> Result<Entry> {
    let mut entry = find(conn, id)?;
    if entry.hidden == Hidden::Deleted {
        if entry.end_at.is_none() {
            refuse_second_timer(conn)?;
        }
        entry.hidden = Hidden::No;
        entry.updated_at = now;
        db::update_entry(conn, &entry)?;
        // The app it is a copy of may have sent its own since.
        copies::settle(conn, now)?;
    }
    Ok(entry)
}

fn refuse_second_timer(conn: &Connection) -> Result<()> {
    if db::running_timer(conn)?.is_some() {
        return Err(Error::conflict("A timer is already running. Stop it first, then start the next one."));
    }
    Ok(())
}

pub fn start_timer(
    conn: &Connection,
    now: DateTime<Utc>,
    device_id: Option<String>,
    mut fields: Fields,
) -> Result<Entry> {
    let activity = fields.text("activity", 200)?;
    let title = fields.text("title", 500)?;
    fields.finish()?;
    let activity = find_activity(conn, &need(activity, "activity", WHICH_ACTIVITY)?)?;
    refuse_second_timer(conn)?;
    let entry = Entry {
        title: title.unwrap_or_default(),
        utc_offset_min: db::calendar(conn)?.offset_at(now),
        ..blank(activity, device_id, now, now)
    };
    db::insert_entry(conn, &entry)?;
    Ok(entry)
}

pub fn stop_timer(conn: &Connection, now: DateTime<Utc>, fields: Fields) -> Result<Entry> {
    fields.finish()?;
    let mut entry = db::running_timer(conn)?
        .ok_or_else(|| Error::conflict("No timer is running. Start one with POST /api/v1/timer/start."))?;
    let end = entry.end_or(now);
    entry.end_at = Some(end);
    entry.seconds = Some(seconds(entry.start_at, end));
    entry.updated_at = now;
    db::update_entry(conn, &entry)?;
    Ok(entry)
}

/// What [`put`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Added,
    Updated,
    Skipped,
}

/// Puts an entry from a source into the log. The rule every source follows:
///
/// - A `source_key` that isn't there yet is added.
/// - One that is there is updated if the source now says something else, and
///   skipped if not. So reading a source twice adds nothing.
/// - An entry they have edited or deleted is always skipped.
pub fn put(conn: &Connection, entry: &Entry) -> anyhow::Result<Outcome> {
    let key =
        entry.source_key.as_deref().ok_or_else(|| anyhow::anyhow!("An entry from a source needs a key"))?;
    let Some(old) = db::entry_by_key(conn, key)? else {
        db::insert_entry(conn, entry)?;
        return Ok(Outcome::Added);
    };
    if old.edited || old.hidden == Hidden::Deleted {
        return Ok(Outcome::Skipped);
    }
    let new = Entry {
        id: old.id.clone(),
        device_id: old.device_id.clone(),
        hidden: old.hidden,
        updated_at: old.updated_at,
        // The database keeps milliseconds. Anything finer isn't a change.
        start_at: entry.start_at.trunc_subsecs(3),
        end_at: entry.end_at.map(|end| end.trunc_subsecs(3)),
        ..entry.clone()
    };
    if new == old {
        return Ok(Outcome::Skipped);
    }
    db::update_entry(conn, &Entry { updated_at: entry.updated_at, ..new })?;
    Ok(Outcome::Updated)
}
