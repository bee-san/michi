//! A week in a few words, and the one thing in it that got better
//! (docs/GOALS.md, “Recaps”).
//!
//! Nothing is stored: a corrected entry corrects the recap of its week. Only
//! good news is said, and only if it rests on enough.

use std::collections::BTreeMap;

use chrono::{Datelike, Days, NaiveDate};
use rusqlite::Connection;
use serde::Serialize;

use crate::ingest::amount;
use crate::kanji::is_joyo;
use crate::model::Activity;
use crate::progress::length;
use crate::speed::Kind;
use crate::totals::{Log, Sum};

/// A week with less time than this is a quiet one, in seconds.
const QUIET: i64 = 3600;
/// “Your best week so far” needs so many weeks with time before it.
const FEWEST_WEEKS: usize = 4;
/// “Your best week since May” needs so many weeks in between.
const WEEKS_SINCE: i64 = 8;
/// Cards that came back: in the week, and in the four weeks before it. With
/// fewer, three more of 100 can be chance.
const LEAST_DUE: i64 = 200;
const LEAST_DUE_BEFORE: i64 = 400;
const LEAST_MORE_OF_100: i64 = 3;
/// A speed is news if it is so many percent more than a week ago.
const LEAST_MORE_PERCENT: i64 = 3;
/// More time than the week before, in seconds.
const LEAST_MORE_TIME: i64 = 600;

/// One thing that got better.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Better {
    /// `best_week`, `best_week_since`, `remembered`, `speed`, `kanji`, `time`
    /// or `days`.
    pub kind: &'static str,
    pub text: String,
}

/// What Anki knows about days.
#[derive(Debug, Default)]
pub struct Cards {
    /// Cards that came back, and how many of them were remembered.
    pub due: BTreeMap<NaiveDate, (i64, i64)>,
    /// The days on which a kanji became known, or no longer was.
    kanji: BTreeMap<char, Vec<(NaiveDate, bool)>>,
}

impl Cards {
    pub fn read(conn: &Connection) -> rusqlite::Result<Self> {
        let due = conn
            .prepare_cached("SELECT day, due, remembered FROM anki_reviews")?
            .query_map([], |row| Ok((row.get(0)?, (row.get(1)?, row.get(2)?))))?
            .collect::<rusqlite::Result<_>>()?;
        let mut kanji: BTreeMap<char, Vec<_>> = BTreeMap::new();
        let mut statement =
            conn.prepare_cached("SELECT kanji, day, known FROM anki_kanji_known ORDER BY kanji, day")?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            if let Some(sign) = row.get_ref(0)?.as_str()?.chars().next() {
                kanji.entry(sign).or_default().push((row.get(1)?, row.get(2)?));
            }
        }
        Ok(Self { due, kanji })
    }

    /// Whether a kanji was known at the end of a day.
    fn knew(changes: &[(NaiveDate, bool)], day: NaiveDate) -> bool {
        changes.iter().take_while(|(on, _)| *on <= day).last().is_some_and(|(_, known)| *known)
    }

    /// How many kanji were known at the end of a day.
    pub fn known_kanji(&self, day: NaiveDate) -> i64 {
        self.kanji.values().filter(|changes| Self::knew(changes, day)).count() as i64
    }

    /// The kanji that became known on these days for the first time, in the order
    /// they came. Of one day, the jōyō kanji come first. One whose card was set
    /// back later was learned all the same, and learning it again isn't new.
    pub fn new_kanji(&self, from: NaiveDate, to: NaiveDate) -> Vec<char> {
        let mut new: Vec<_> = self
            .kanji
            .iter()
            .filter_map(|(sign, changes)| {
                let (first, _) = changes.iter().find(|(_, known)| *known)?;
                (from..=to).contains(first).then_some((*first, !is_joyo(*sign), *sign))
            })
            .collect();
        new.sort_unstable();
        new.into_iter().map(|(_, _, sign)| sign).collect()
    }

    /// Of the cards that came back on these days: all, and those remembered.
    fn came_back(&self, from: NaiveDate, to: NaiveDate) -> (i64, i64) {
        self.due.range(from..=to).fold((0, 0), |sum, (_, day)| (sum.0 + day.0, sum.1 + day.1))
    }
}

pub fn is_quiet(week: &Sum) -> bool {
    week.seconds < QUIET
}

/// What the week was, in a sentence or two. `before` is all the time up to its
/// end.
pub fn text(week: &Sum, rest_days: i64, before: i64) -> String {
    let minutes = week.seconds / 60;
    if minutes == 0 {
        let hours = before / 3600;
        let first = if rest_days == 7 { "A week of rest." } else { "A quiet week." };
        return match hours {
            0 => first.into(),
            1 => format!("{first} Your first hour is still there."),
            hours => format!("{first} Your {} so far are all still there.", amount(hours, "hour", "hours")),
        };
    }
    if is_quiet(week) {
        return format!("A quiet week with {} of Japanese. It all counts.", length(minutes));
    }
    format!("{} of Japanese on {}.", length(minutes), amount(week.days_with_time, "day", "days"))
}

/// “May”, or “May 2025” if the week is in another year.
fn month_name(day: NaiveDate, week: NaiveDate) -> String {
    day.format(if day.year() == week.year() { "%B" } else { "%B %Y" }).to_string()
}

/// The first of these that is true, the rarest first. A quiet week isn't
/// measured.
pub fn better(
    log: &Log,
    cards: &Cards,
    kinds: &[Kind],
    activities: &[Activity],
    monday: NaiveDate,
) -> Option<Better> {
    let ends = |monday: NaiveDate| (monday, monday + Days::new(6));
    let last = monday - Days::new(7);
    let sunday = ends(monday).1;
    let (week, before) = (log.sum(monday, sunday), log.sum(last, ends(last).1));
    if is_quiet(&week) {
        return None;
    }
    let better = |kind, text| Some(Better { kind, text });

    // Back from week to week, to the first one that had as much.
    let first = log.first_day()?;
    let (mut other, mut with_time) = (last, 0);
    let as_much = loop {
        if ends(other).1 < first {
            break None;
        }
        let seconds = log.sum(other, ends(other).1).seconds;
        if seconds >= week.seconds {
            break Some(other);
        }
        with_time += usize::from(seconds > 0);
        other = other - Days::new(7);
    };
    match as_much {
        None if with_time >= FEWEST_WEEKS => {
            let still = log.best_week().is_some_and(|(best, _)| best == monday);
            let until = if still { "so far" } else { "up to then" };
            return better("best_week", format!("Your best week {until}."));
        }
        Some(other) if (monday - other).num_days() / 7 > WEEKS_SINCE => {
            return better("best_week_since", format!("Your best week since {}.", month_name(other, monday)));
        }
        _ => {}
    }

    let (now, then) =
        (cards.came_back(monday, sunday), cards.came_back(monday - Days::new(28), monday - Days::new(1)));
    if now.0 >= LEAST_DUE && then.0 >= LEAST_DUE_BEFORE {
        let of_100 = |(all, remembered): (i64, i64)| (remembered as f64 * 100.0 / all as f64).round() as i64;
        let (now, then) = (of_100(now), of_100(then));
        if now - then >= LEAST_MORE_OF_100 {
            let text = format!("You remembered {now} of 100 cards, up from {then} in the four weeks before.");
            return better("remembered", text);
        }
    }

    // What was read most in this week comes first.
    let mut read: Vec<_> = kinds.iter().filter(|kind| kind.sum(monday, sunday).seconds > 0.0).collect();
    read.sort_by(|a, b| b.sum(monday, sunday).seconds.total_cmp(&a.sum(monday, sunday).seconds));
    for kind in read {
        let Some(faster) = kind.faster(sunday) else { continue };
        let was = kind.faster(sunday - Days::new(7)).map_or(0, |faster| faster.percent);
        if faster.percent - was >= LEAST_MORE_PERCENT {
            let name = activities.iter().find(|activity| activity.id == kind.activity_id);
            let name = name.map_or("Reading", |activity| activity.name.as_str());
            return better("speed", format!("{name}: {}% faster than three months before.", faster.percent));
        }
    }

    let (now, then) = (cards.known_kanji(sunday), cards.known_kanji(monday - Days::new(1)));
    if now > then && then > 0 {
        let more = amount(now - then, "more kanji", "more kanji");
        return better("kanji", format!("You know {more} than the week before."));
    }
    let more = week.seconds - before.seconds;
    if before.seconds > 0 && more >= LEAST_MORE_TIME {
        return better("time", format!("{} more than the week before.", length(more / 60)));
    }
    let more = week.days_with_time - before.days_with_time;
    if before.days_with_time > 0 && more > 0 {
        let days = amount(more, "more day", "more days");
        return better("days", format!("{days} with Japanese than the week before."));
    }
    None
}
