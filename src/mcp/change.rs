//! The tools that change something. Each one says what was there before, and
//! what the day has now.

use chrono::{DateTime, Days, Duration, NaiveDate, NaiveTime, Utc};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::look::{day_json, entry_json, find_kind, goal_json};
use super::plain::{clock, day, here, tidy, with_weekday};
use crate::days::day_at_offset;
use crate::error::{Error, Result};
use crate::fields::{Fields, need, refuse};
use crate::goals::{self, Goal};
use crate::ingest::amount;
use crate::model::{Activity, Entry, GoalKind, Hidden, new_id, utc_text};
use crate::progress::length as say;
use crate::totals::Log;
use crate::{db, entries};

/// How long the same words mean the same entry.
const SAME_FOR: Duration = Duration::minutes(10);

/// Time without a clock time on an earlier day ends by this hour if it can,
/// and not in the middle of the night.
const EVENING: NaiveTime = NaiveTime::from_hms_opt(22, 0, 0).expect("it is a time");

/// A timer that ran longer was probably forgotten.
const LONG_TIMER: i64 = 4 * 3600;

const WHICH_KIND: &str = "Send what it was, such as “Reading”.";

/// The entry with exactly this ID.
fn find(conn: &Connection, fields: &mut Fields) -> Result<Entry> {
    let how = "Take the “id” of the entry from “today” or “entries”.";
    let id = need(fields.text("id", 100)?, "id", how)?;
    db::entry(conn, &id)?.ok_or_else(|| {
        Error::not_found(format!("There is no entry with the ID “{}”. {how} Don’t guess it.", tidy(&id)))
    })
}

/// What `entries::add` and `entries::change` are given.
fn as_fields(value: Value) -> Result<Fields> {
    Fields::from_item(value, "arguments")
}

/// The day an entry is on.
fn day_of(log: &Log, entry: &Entry) -> NaiveDate {
    let calendar = &log.calendar;
    // An entry from a trip that the calendar doesn't know of has its own clock.
    if entry.utc_offset_min == calendar.offset_at(entry.start_at) {
        calendar.day_of(entry.start_at)
    } else {
        day_at_offset(entry.start_at, entry.utc_offset_min, calendar.rollover())
    }
}

fn overlaps(entry: &Entry, from: DateTime<Utc>, to: DateTime<Utc>, now: DateTime<Utc>) -> bool {
    entry.start_at < to && entry.end_or(now) > from
}

/// The latest stretch of this length on a day that no entry is in. Two things
/// they did one after the other would otherwise both end now, and share their
/// minutes, because each minute counts once.
fn free_time(log: &Log, day: NaiveDate, length: Duration) -> Option<DateTime<Utc>> {
    let taken: Vec<_> = log.entries_on(day).into_iter().map(|(entry, _)| entry).collect();
    let start = log.calendar.day_start(day);
    let latest = |mut end: DateTime<Utc>| {
        while end - length >= start {
            let in_the_way = taken.iter().filter(|entry| overlaps(entry, end - length, end, log.now));
            match in_the_way.map(|entry| entry.start_at).min() {
                Some(earlier) => end = earlier,
                None => return Some(end - length),
            }
        }
        None
    };
    if day == log.today {
        return latest(log.now);
    }
    let night = log.calendar.day_start(day + Days::new(1)) - Duration::minutes(1);
    latest(log.calendar.moment(day, EVENING).min(night)).or_else(|| latest(night))
}

/// Refuses times that are still to come, with the time it is.
fn has_passed(log: &Log, at: DateTime<Utc>, field: &str) -> Result<()> {
    if at <= log.now + Duration::minutes(5) {
        return Ok(());
    }
    Err(Error::field(
        field,
        format!(
            "That would end at {}, which is still to come: it is {} now. Send time that has passed, or use start_timer.",
            here(&log.calendar, at),
            here(&log.calendar, log.now)
        ),
    ))
}

/// The start of the key of everything logged with the same words by the same
/// device. The time it was logged comes after it.
fn key_of(parts: &Value) -> String {
    let hash: String =
        Sha256::digest(parts.to_string()).iter().take(16).map(|byte| format!("{byte:02x}")).collect();
    format!("chat:{hash}:")
}

/// The entry that the same words made a moment ago, if it is still there.
fn logged_just_now(conn: &Connection, key: &str, now: DateTime<Utc>) -> Result<Option<Entry>> {
    let from = format!("added:{key}{}", utc_text(now - SAME_FOR));
    let to = format!("added:{key}{}", utc_text(now + SAME_FOR));
    let id: Option<String> = conn
        .prepare_cached(
            "SELECT id FROM entries WHERE source_key BETWEEN ?1 AND ?2 AND hidden <> ?3
             ORDER BY source_key DESC LIMIT 1",
        )?
        .query_row(rusqlite::params![from, to, Hidden::Deleted], |row| row.get(0))
        .optional()?;
    Ok(id.map(|id| db::entry(conn, &id)).transpose()?.flatten())
}

pub fn log_time(
    conn: &mut Connection,
    now: DateTime<Utc>,
    device_id: Option<String>,
    mut fields: Fields,
) -> Result<Value> {
    let before = Log::read(conn, now)?;
    let kind = need(fields.text("kind", 200)?, "kind", WHICH_KIND)?;
    let title = fields.text("title", 500)?.unwrap_or_default();
    let minutes = fields.whole("minutes", 1..=24 * 60)?;
    let day = day(&mut fields, "day", before.today)?.unwrap_or(before.today);
    let (start, end) = (clock(&mut fields, "start_time")?, clock(&mut fields, "end_time")?);
    let characters = fields.whole("characters", 0..=10_000_000)?;
    let again = fields.yes_no("again")?.unwrap_or(false);
    fields.finish()?;
    let kind = find_kind(conn, &kind)?;

    let key =
        key_of(&json!([device_id, kind.id, title.to_lowercase(), minutes, day, start, end, characters]));
    if !again && let Some(entry) = logged_just_now(conn, &key, now)? {
        return Ok(json!({
            "already_logged": true,
            "entry": entry_json(&entry, &db::activities(conn)?, now),
            "day": day_json(&before, day_of(&before, &entry)),
            "notes": ["The same time was logged less than 10 minutes ago, so nothing was added. \
                       If they really did it twice, call this again with again: true."],
        }));
    }

    let at = |time: NaiveTime| before.calendar.moment(day, time);
    let length = minutes.map(Duration::minutes);
    let mut notes = Vec::new();
    let (start, end) = match (start.map(at), end.map(at), length) {
        (Some(_), Some(_), Some(_)) => {
            return Err(Error::field(
                "minutes",
                "Leave out one of minutes, start_time and end_time: two are enough.",
            ));
        }
        (Some(start), Some(end), None) => (start, end),
        (Some(start), None, Some(length)) => (start, start + length),
        (None, Some(end), Some(length)) => (end - length, end),
        (None, None, Some(length)) => {
            let start = free_time(&before, day, length).unwrap_or_else(|| {
                let latest = before.calendar.day_start(day + Days::new(1)) - Duration::minutes(1);
                latest.min(now) - length
            });
            notes.push(
                "Nobody said when it was, so the clock times are a guess. The length is what counts."
                    .to_owned(),
            );
            (start, start + length)
        }
        _ => {
            return Err(Error::field(
                "minutes",
                "How long was it? Send “minutes”, or both “start_time” and “end_time”. If the user didn’t say, ask them.",
            ));
        }
    };
    if end <= start {
        return Err(Error::field("end_time", "“end_time” isn’t after “start_time”. Check both."));
    }
    has_passed(&before, end, if minutes.is_some() { "minutes" } else { "end_time" })?;

    // What they may have meant, from before this entry.
    let same_title = |other: &str| {
        let (one, other) = (title.to_lowercase(), other.to_lowercase());
        if one.is_empty() || other.is_empty() {
            one == other
        } else {
            one.contains(&other) || other.contains(&one)
        }
    };
    let already: Vec<_> = before
        .entries_on(day)
        .into_iter()
        .filter(|(entry, _)| entry.activity_id == kind.id && same_title(&entry.title))
        .collect();
    if !already.is_empty() {
        let seconds: i64 = already.iter().map(|(_, seconds)| seconds).sum();
        notes.push(format!(
            "That day already had {} of this, from {}. If this is the same time, remove the new entry.",
            say(seconds / 60),
            amount(already.len() as i64, "entry", "entries")
        ));
    }

    let (_, entry) = entries::add(
        conn,
        now,
        device_id,
        as_fields(json!({
            "activity": kind.id,
            "title": title,
            "start": utc_text(start),
            "end": utc_text(end),
            "characters": characters,
            "source_key": format!("{key}{}:{}", utc_text(now), new_id()),
        }))?,
    )?;
    let after = Log::read(conn, now)?;
    let days = [day_of(&after, &entry), after.calendar.day_of(end - Duration::milliseconds(1))];
    let sum = |log: &Log| log.sum(days[0], days[1]).seconds;
    let added = sum(&after) - sum(&before);
    let wanted = (end - start).num_seconds();
    if added < wanted {
        notes.push(format!(
            "It overlaps other entries, and each minute counts once, so the total grew by {} and not by {}.",
            say(added / 60),
            say(wanted / 60)
        ));
    }
    if days[0] != days[1] {
        notes.push(format!(
            "It runs over the start of {}, so it is split between two days.",
            with_weekday(days[1])
        ));
    }
    if already.is_empty() {
        notes.extend(other_titles(&before, &kind, &title));
    }
    Ok(json!({
        "already_logged": false,
        "entry": entry_json(&entry, &db::activities(conn)?, now),
        "day": day_json(&after, days[0]),
        "notes": notes,
    }))
}

/// The titles this kind had lately, if this one is new. The same novel can be
/// “Kokoro” to them and “こころ” to the app.
fn other_titles(log: &Log, kind: &Activity, title: &str) -> Option<String> {
    let mut known = log.titles(log.first_day()?, log.today);
    known.retain(|known| known.activity_id == kind.id && !known.title.is_empty());
    if title.is_empty() || known.is_empty() || known.iter().any(|known| known.title == title) {
        return None;
    }
    known.sort_by_key(|known| std::cmp::Reverse(known.last_day));
    let names: Vec<_> = known.iter().take(5).map(|known| format!("“{}”", tidy(&known.title))).collect();
    Some(format!(
        "This title is new. Lately, this kind had {}. Only if one of them is the same novel, game or show in \
         another spelling, offer to give this entry that title. Anything else keeps the title it has.",
        names.join(", ")
    ))
}

pub fn start_timer(
    conn: &mut Connection,
    now: DateTime<Utc>,
    device_id: Option<String>,
    mut fields: Fields,
) -> Result<Value> {
    let kind = need(fields.text("kind", 200)?, "kind", WHICH_KIND)?;
    let title = fields.text("title", 500)?.unwrap_or_default();
    fields.finish()?;
    let kind = find_kind(conn, &kind)?;
    let activities = db::activities(conn)?;
    if let Some(timer) = db::running_timer(conn)? {
        let running = entry_json(&timer, &activities, now);
        if timer.activity_id == kind.id && timer.title == title {
            return Ok(json!({ "already_running": true, "timer": running, "notes": [] }));
        }
        return Err(Error::conflict(format!(
            "A timer is already running: {}, for {}. Ask them whether to stop it, then call stop_timer and start this one.",
            what(&timer, &activities),
            running["time"].as_str().unwrap_or_default()
        )));
    }
    let notes: Vec<_> = other_titles(&Log::read(conn, now)?, &kind, &title).into_iter().collect();
    let timer = entries::start_timer(
        conn,
        now,
        device_id,
        as_fields(json!({ "activity": kind.id, "title": title }))?,
    )?;
    Ok(json!({ "already_running": false, "timer": entry_json(&timer, &activities, now), "notes": notes }))
}

/// “Reading (こころ)”.
fn what(entry: &Entry, activities: &[Activity]) -> String {
    let kind = activities.iter().find(|activity| activity.id == entry.activity_id);
    let kind = kind.map_or("", |activity| activity.name.as_str());
    if entry.title.is_empty() { tidy(kind) } else { format!("{} ({})", tidy(kind), tidy(&entry.title)) }
}

pub fn stop_timer(
    conn: &mut Connection,
    now: DateTime<Utc>,
    _: Option<String>,
    fields: Fields,
) -> Result<Value> {
    fields.finish()?;
    if db::running_timer(conn)?.is_none() {
        return Err(Error::conflict(
            "No timer is running. “today” shows what is logged already. To log time that is over, use log_time.",
        ));
    }
    let entry = entries::stop_timer(conn, now, as_fields(json!({}))?)?;
    let log = Log::read(conn, now)?;
    let mut notes = Vec::new();
    if entry.seconds.unwrap_or(0.0) as i64 > LONG_TIMER {
        notes
            .push("It ran for a long time. Ask them if that is right; change_entry can set the real length.");
    }
    Ok(json!({
        "entry": entry_json(&entry, &db::activities(conn)?, now),
        "day": day_json(&log, day_of(&log, &entry)),
        "notes": notes,
    }))
}

pub fn change_entry(
    conn: &mut Connection,
    now: DateTime<Utc>,
    _: Option<String>,
    mut fields: Fields,
) -> Result<Value> {
    let log = Log::read(conn, now)?;
    let old = find(conn, &mut fields)?;
    let kind = fields.text("kind", 200)?;
    let title = fields.text("title", 500)?;
    let minutes = fields.whole("minutes", 1..=24 * 60)?;
    let day = day(&mut fields, "day", log.today)?;
    let (start, end) = (clock(&mut fields, "start_time")?, clock(&mut fields, "end_time")?);
    let characters = fields.whole("characters", 0..=10_000_000)?;
    fields.finish()?;

    if old.hidden == Hidden::Deleted {
        return Err(Error::conflict(
            "This entry was removed. Call restore_entry with its ID first, then change it.",
        ));
    }
    let mut sent = json!({});
    if let Some(kind) = kind {
        sent["activity"] = json!(find_kind(conn, &kind)?.id);
    }
    if let Some(title) = title {
        sent["title"] = json!(title);
    }
    if let Some(characters) = characters {
        sent["characters"] = json!(characters);
    }
    let times = minutes.is_some() || day.is_some() || start.is_some() || end.is_some();
    if times {
        let Some(old_end) = old.end_at else {
            return Err(Error::conflict(
                "This timer is still running. Call stop_timer first, then change its time.",
            ));
        };
        if minutes.is_some() && start.is_some() && end.is_some() {
            return Err(Error::field(
                "minutes",
                "Leave out one of minutes, start_time and end_time: two are enough.",
            ));
        }
        let on = day.unwrap_or_else(|| day_of(&log, &old));
        let at = |time| log.calendar.moment(on, time);
        // The clock where they were.
        let old_clock = (old.start_at.naive_utc() + Duration::minutes(old.utc_offset_min.into())).time();
        let old_start = if day.is_some() { at(old_clock) } else { old.start_at };
        let keeps_length = minutes.is_some() || day.is_some();
        // Breaks that an app left out stay out.
        let counted = Duration::milliseconds((old.seconds.unwrap_or(0.0) * 1000.0) as i64);
        let length = minutes.map_or(counted, Duration::minutes);
        let (start, end) = match (start.map(at), end.map(at)) {
            (Some(start), Some(end)) => (start, end),
            (Some(start), None) if keeps_length => (start, start + length),
            (Some(start), None) => (start, old_end),
            (None, Some(end)) if keeps_length => (end - length, end),
            (None, Some(end)) => (old_start, end),
            // Time that has just ended can only have begun earlier.
            (None, None) if day.is_none() && old_start + length > now => (old_end - length, old_end),
            (None, None) => (old_start, old_start + length),
        };
        if end <= start {
            return Err(Error::field("end_time", "The entry would end before it starts. Check both times."));
        }
        has_passed(&log, end, if minutes.is_some() { "minutes" } else { "end_time" })?;
        sent["end"] = json!(utc_text(end));
        // Without a new start, they stay where they were.
        if start != old.start_at {
            sent["start"] = json!(utc_text(start));
        }
    }
    if sent == json!({}) {
        return Err(Error::field(
            "id",
            "Nothing was sent to change. Send “kind”, “title”, “minutes”, “day”, “start_time”, “end_time” or “characters” too.",
        ));
    }
    let new = entries::change(conn, now, &old.id, as_fields(sent)?)?;
    let after = Log::read(conn, now)?;
    let activities = db::activities(conn)?;
    let (day_before, day_after) = (day_of(&log, &old), day_of(&after, &new));
    let mut answer = json!({
        "before": entry_json(&old, &activities, now),
        "after": entry_json(&new, &activities, now),
        "day": day_json(&after, day_after),
    });
    if day_before != day_after {
        answer["day_it_was_on_before"] = day_json(&after, day_before);
    }
    answer["notes"] = json!([]);
    Ok(answer)
}

pub fn remove_entry(
    conn: &mut Connection,
    now: DateTime<Utc>,
    _: Option<String>,
    mut fields: Fields,
) -> Result<Value> {
    let entry = find(conn, &mut fields)?;
    fields.finish()?;
    entries::delete(conn, now, &entry.id)?;
    let log = Log::read(conn, now)?;
    let note = if entry.end_at.is_none() { "It was the running timer, which is gone now. " } else { "" };
    Ok(json!({
        "already_removed": entry.hidden == Hidden::Deleted,
        "removed": entry_json(&entry, &db::activities(conn)?, now),
        "day": day_json(&log, day_of(&log, &entry)),
        "notes": [format!("{note}restore_entry with this ID brings it back.")],
    }))
}

pub fn restore_entry(
    conn: &mut Connection,
    now: DateTime<Utc>,
    _: Option<String>,
    mut fields: Fields,
) -> Result<Value> {
    let old = find(conn, &mut fields)?;
    fields.finish()?;
    if old.hidden == Hidden::Deleted && old.end_at.is_none() && db::running_timer(conn)?.is_some() {
        return Err(Error::conflict(
            "This entry is a running timer, and another one runs now. Call stop_timer first.",
        ));
    }
    let entry = entries::restore(conn, now, &old.id)?;
    let log = Log::read(conn, now)?;
    // The app it is a copy of may have sent its own since.
    let entry = db::entry(conn, &entry.id)?.unwrap_or(entry);
    let mut notes = Vec::new();
    if entry.hidden == Hidden::Copy {
        notes.push("It is a copy of time that another app has sent since, so it doesn’t count twice.");
    }
    Ok(json!({
        "was_removed": old.hidden == Hidden::Deleted,
        "entry": entry_json(&entry, &db::activities(conn)?, now),
        "day": day_json(&log, day_of(&log, &entry)),
        "notes": notes,
    }))
}

/// Which goal a call is about.
fn which_goal(conn: &Connection, fields: &mut Fields) -> Result<(GoalKind, Option<Activity>)> {
    let kinds: Vec<_> = GoalKind::ALL.iter().map(|kind| kind.as_str()).collect();
    let kinds = format!("Send one of {}.", kinds.join(", "));
    let kind = need(fields.text("goal", 100)?, "goal", &kinds)?;
    let kind = GoalKind::parse(&kind).ok_or_else(|| refuse("goal", &kind.into(), &kinds))?;
    let activity = fields.text("for_kind", 200)?.filter(|kind| !kind.is_empty());
    if activity.is_some() && !kind.takes_activity() {
        return Err(Error::field(
            "for_kind",
            format!(
                "A {} goal is for all Japanese. Leave “for_kind” out, or use daily_minutes or weekly_minutes.",
                kind.as_str()
            ),
        ));
    }
    Ok((kind, activity.map(|activity| find_kind(conn, &activity)).transpose()?))
}

fn current(log: &Log, kind: GoalKind, activity: Option<&Activity>) -> Option<Goal> {
    let id = activity.map(|activity| activity.id.as_str());
    let same =
        |goal: &&Goal| goal.kind == kind && goal.activity_id.as_deref() == id && goal.effective_to.is_none();
    log.goals.iter().find(same).cloned()
}

/// Sets or ends a goal, and says what it was and is.
fn put_goal(
    conn: &mut Connection,
    now: DateTime<Utc>,
    kind: GoalKind,
    activity: Option<&Activity>,
    target: Option<i64>,
) -> Result<Value> {
    let log = Log::read(conn, now)?;
    let activities = db::activities(conn)?;
    let old = current(&log, kind, activity);
    if target.is_none() && old.is_none() {
        return Err(Error::not_found("There is no such goal now, so nothing was ended. “goals” lists them."));
    }
    goals::set(conn, kind, activity.map(|activity| activity.id.as_str()), target, log.today, now)?;
    let after = Log::read(conn, now)?;
    let new = current(&after, kind, activity);
    Ok(json!({
        "before": old.as_ref().map(|goal| goal_json(&log, &activities, goal)),
        "after": new.as_ref().map(|goal| goal_json(&after, &activities, goal)),
        "streak_days": after.streak().days,
        "notes": ["It applies from today. Earlier days keep the goal they had."],
    }))
}

pub fn set_goal(
    conn: &mut Connection,
    now: DateTime<Utc>,
    _: Option<String>,
    mut fields: Fields,
) -> Result<Value> {
    let (kind, activity) = which_goal(conn, &mut fields)?;
    let target =
        need(fields.whole("target", kind.targets())?, "target", "Send a number in the unit of the goal.")?;
    fields.finish()?;
    put_goal(conn, now, kind, activity.as_ref(), Some(target))
}

pub fn end_goal(
    conn: &mut Connection,
    now: DateTime<Utc>,
    _: Option<String>,
    mut fields: Fields,
) -> Result<Value> {
    let (kind, activity) = which_goal(conn, &mut fields)?;
    fields.finish()?;
    put_goal(conn, now, kind, activity.as_ref(), None)
}
