//! Moving to another time zone, and taking it back when it was the wrong one
//! (docs/GOALS.md, "Days and weeks").
//!
//! A move holds from now on, so a day that has begun in Tokyo stays begun. That
//! is right after a flight and wrong after a slip: London, Tokyo and London
//! again at eight in the evening would leave a day of 32 hours. So a stay that
//! was too short to be one is taken out, as if it had never been chosen.

use chrono::{DateTime, Duration, NaiveDate, Utc};
use chrono_tz::Tz;
use rusqlite::{Connection, params};

use crate::days::Calendar;
use crate::facts::Known;
use crate::model::utc_text;
use crate::titles::{self, Notes};
use crate::totals::Log;
use crate::{achievements, db, lines, milestones};

/// Nobody arrives somewhere and leaves again in less.
const SHORTEST_STAY: Duration = Duration::hours(3);
/// Back to the zone before within a day is a slip that was noticed late.
const NOTICED_LATE: Duration = Duration::hours(24);

/// Days start by the clock of another zone from now on. Earlier days stay as
/// they are. Gives the moment from which a slip was taken back, if one was:
/// then [`settle`] has to follow, after everything else is on its day again.
pub fn move_to(conn: &Connection, zone: Tz, now: DateTime<Utc>) -> anyhow::Result<Option<DateTime<Utc>>> {
    let before = db::calendar(conn)?;
    if before.zone_at(now) == zone {
        return Ok(None);
    }
    let zones = before.zones();
    let mut kept = zones.len();
    while let [.., (_, home), (from, _)] = &zones[..kept] {
        let stay = now - *from;
        if stay >= SHORTEST_STAY && (*home != zone || stay >= NOTICED_LATE) {
            break;
        }
        kept -= 1;
    }
    let slip = zones.get(kept).map(|(from, _)| *from);
    if let Some(from) = slip {
        conn.execute("DELETE FROM zones WHERE effective_from >= ?1", [utc_text(from)])?;
    }
    if zones[kept - 1].1 != zone {
        conn.execute(
            "INSERT INTO zones (effective_from, tz) VALUES (?1, ?2)",
            params![utc_text(now), zone.name()],
        )?;
    }
    if let Some(from) = slip {
        let after = db::calendar(conn)?;
        correct_offsets(conn, &before, &after, from)?;
        if after.day_of(now) < before.day_of(now) {
            bring_back(conn, after.day_of(now))?;
        }
        lines::put_right(conn, &after, from)?;
    }
    Ok(slip)
}

/// Entries of the slip were written with its offset, and would go on being in
/// a place where they never were. One with another offset brought its own.
fn correct_offsets(
    conn: &Connection,
    before: &Calendar,
    after: &Calendar,
    from: DateTime<Utc>,
) -> anyhow::Result<()> {
    let entries: Vec<(String, DateTime<Utc>, i32)> = conn
        .prepare("SELECT id, start_at, utc_offset_min FROM entries WHERE start_at >= ?1")?
        .query_map([utc_text(from)], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, start, offset) in entries {
        if offset == before.offset_at(start) && offset != after.offset_at(start) {
            conn.execute(
                "UPDATE entries SET utc_offset_min = ?2 WHERE id = ?1",
                params![id, after.offset_at(start)],
            )?;
        }
    }
    Ok(())
}

/// The clock of the slip had begun a day that hasn't begun yet. What was noted
/// on it as today belongs to today. Days they chose themselves, such as rest days
/// and the end of a goal, stay. Anki's days follow at its next reading. A kept
/// line goes along with its numbers, or it couldn't be taken out of them again.
fn bring_back(conn: &Connection, today: NaiveDate) -> rusqlite::Result<()> {
    for sql in [
        // This one was replaced before it ever applied.
        "DELETE FROM goals WHERE effective_from >= ?1 AND effective_to > ?1",
        "UPDATE goals SET effective_to = ?1 WHERE effective_to > ?1",
        "UPDATE goals SET effective_from = ?1 WHERE effective_from > ?1",
        "UPDATE titles SET status_day = ?1 WHERE status_day > ?1",
        "UPDATE plans SET reached_on = ?1 WHERE reached_on > ?1",
        // These begin on the day they are made, which nobody chooses.
        "UPDATE plans SET from_day = ?1 WHERE from_day > ?1 AND kind IN ('title', 'known_words')",
        "DELETE FROM anki_counts WHERE day > ?1",
        "INSERT INTO word_days (work, day, chars)
         SELECT work, ?1, sum(chars) FROM word_days WHERE day > ?1 GROUP BY work
         ON CONFLICT DO UPDATE SET chars = chars + excluded.chars",
        "DELETE FROM word_days WHERE day > ?1",
        "INSERT INTO kanji_read (kanji, work, day, count)
         SELECT kanji, work, ?1, sum(count) FROM kanji_read WHERE day > ?1 GROUP BY kanji, work
         ON CONFLICT DO UPDATE SET count = count + excluded.count",
        "DELETE FROM kanji_read WHERE day > ?1",
        "UPDATE word_counts SET first_day = ?1 WHERE first_day > ?1",
        "UPDATE lines SET day = ?1 WHERE day > ?1",
    ] {
        conn.execute(sql, [today])?;
    }
    Ok(())
}

/// Takes back milestones and achievements that only the slip made, such as a
/// day more in a row.
pub fn settle(conn: &Connection, since: DateTime<Utc>, now: DateTime<Utc>) -> anyhow::Result<()> {
    let log = Log::read(conn, now)?;
    milestones::take_back(conn, &log, since)?;
    let activities = db::activities(conn)?;
    let titles = titles::titles(&log, &activities, &Notes::read(conn)?);
    let known = Known::read(conn)?;
    let sources =
        achievements::Sources { log: &log, activities: &activities, titles: &titles, known: &known };
    achievements::take_back(conn, &sources, since)
}
