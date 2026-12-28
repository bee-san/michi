//! Goals with an end: “a million characters this year”, “finish this novel by
//! 1 March”. How far one is comes from the log each time, and so does what is
//! left for each day: after days off it is simply another number
//! (docs/GOALS.md).

use std::ops::RangeInclusive;

use chrono::{Datelike, NaiveDate};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;

use crate::heading::{Heading, heading, pace};
use crate::ingest::amount;
use crate::model::{PlanKind, PlanUnit, Status};
use crate::progress::{grouped, length};
use crate::titles::{EPISODE, Title};
use crate::totals::Log;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub id: String,
    pub kind: PlanKind,
    /// Minutes, characters, cards or words. `None` for a title.
    pub target: Option<i64>,
    /// `None` for all Japanese.
    pub activity_id: Option<String>,
    /// The ID of the title to finish. It can be one they haven't started yet.
    pub title: Option<String>,
    /// What the length of that title is in. `None` for other kinds.
    pub unit: Option<PlanUnit>,
    /// Its length, if that is in minutes or episodes. Its characters are kept
    /// with the title.
    pub length: Option<i64>,
    /// The first and the last day that count.
    pub from: NaiveDate,
    pub to: NaiveDate,
    /// Only noted for known words, whose number can go down again.
    pub reached_on: Option<NaiveDate>,
}

impl PlanKind {
    /// The targets that make sense.
    pub fn targets(self) -> RangeInclusive<i64> {
        match self {
            Self::Minutes => 60..=6_000_000,
            Self::Characters | Self::Title => 1..=1_000_000_000,
            Self::Cards => 1..=10_000_000,
            Self::KnownWords => 1..=1_000_000,
        }
    }

    /// Whether only what comes from a day on counts. A title and the words they
    /// knows count as a whole.
    pub fn counts_from(self) -> bool {
        matches!(self, Self::Minutes | Self::Characters | Self::Cards)
    }
}

impl PlanUnit {
    /// The lengths that make sense.
    pub fn lengths(self) -> RangeInclusive<i64> {
        match self {
            Self::Characters => 1..=100_000_000,
            Self::Minutes => 1..=6_000_000,
            Self::Episodes => 1..=10_000,
        }
    }

    /// The usual one for a title of an activity.
    pub fn usual(builtin: Option<&str>) -> Self {
        match builtin {
            Some("visual_novels" | "reading") => Self::Characters,
            Some("watching") => Self::Episodes,
            _ => Self::Minutes,
        }
    }
}

/// What a plan is counted in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Unit {
    Minutes,
    Characters,
    Cards,
    Words,
    Episodes,
}

impl Unit {
    /// How much of what is measured makes one.
    fn size(self) -> i64 {
        match self {
            Self::Minutes => 60,
            Self::Episodes => EPISODE,
            Self::Characters | Self::Cards | Self::Words => 1,
        }
    }

    /// “6,200 characters”, “2 h”.
    pub fn write(self, number: i64) -> String {
        match self {
            Self::Minutes => length(number),
            Self::Characters => amount(number, "character", "characters"),
            Self::Cards => amount(number, "card", "cards"),
            Self::Words => amount(number, "word", "words"),
            Self::Episodes => amount(number, "episode", "episodes"),
        }
    }
}

impl Plan {
    pub fn counted_in(&self) -> Unit {
        match (self.kind, self.unit) {
            (PlanKind::Minutes, _) | (PlanKind::Title, Some(PlanUnit::Minutes)) => Unit::Minutes,
            (PlanKind::Title, Some(PlanUnit::Episodes)) => Unit::Episodes,
            (PlanKind::Characters | PlanKind::Title, _) => Unit::Characters,
            (PlanKind::Cards, _) => Unit::Cards,
            (PlanKind::KnownWords, _) => Unit::Words,
        }
    }
}

const COLUMNS: &str = "id, kind, target, activity_id, title, from_day, to_day, reached_on, unit, length";

fn plan_from(row: &Row<'_>) -> rusqlite::Result<Plan> {
    Ok(Plan {
        id: row.get(0)?,
        kind: row.get(1)?,
        target: row.get(2)?,
        activity_id: row.get(3)?,
        title: row.get(4)?,
        from: row.get(5)?,
        to: row.get(6)?,
        reached_on: row.get(7)?,
        unit: row.get(8)?,
        length: row.get(9)?,
    })
}

/// Every plan, the one that ends first at the start.
pub fn all(conn: &Connection) -> rusqlite::Result<Vec<Plan>> {
    conn.prepare_cached(&format!("SELECT {COLUMNS} FROM plans ORDER BY to_day, created_at, id"))?
        .query_map([], plan_from)?
        .collect()
}

pub fn one(conn: &Connection, id: &str) -> rusqlite::Result<Option<Plan>> {
    conn.prepare_cached(&format!("SELECT {COLUMNS} FROM plans WHERE id = ?1"))?
        .query_row([id], plan_from)
        .optional()
}

/// Adds a plan, or writes over the one with its ID.
pub fn put(conn: &Connection, plan: &Plan, now: &str) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO plans
             (id, kind, target, activity_id, title, from_day, to_day, reached_on, created_at, unit, length)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
         ON CONFLICT (id) DO UPDATE SET (target, title, from_day, to_day, reached_on, unit, length) =
             (excluded.target, excluded.title, excluded.from_day, excluded.to_day, excluded.reached_on,
              excluded.unit, excluded.length)",
        params![
            plan.id,
            plan.kind,
            plan.target,
            plan.activity_id,
            plan.title,
            plan.from,
            plan.to,
            plan.reached_on,
            now,
            plan.unit,
            plan.length,
        ],
    )?;
    Ok(())
}

pub fn delete(conn: &Connection, id: &str) -> rusqlite::Result<()> {
    conn.execute("DELETE FROM plans WHERE id = ?1", [id])?;
    Ok(())
}

/// The words on their cards that they know. `None` if none are there at all.
pub fn known_words(conn: &Connection) -> rusqlite::Result<Option<i64>> {
    conn.query_row("SELECT count(*), coalesce(sum(known), 0) FROM anki_words", [], |row| {
        Ok((row.get::<_, i64>(0)? > 0).then_some(row.get(1)?))
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// It starts on a later day.
    Coming,
    Open,
    Reached,
    /// Its last day is over.
    Ended,
}

/// Their part of today.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Today {
    pub done: i64,
    pub left: i64,
}

/// How far a plan is. Everything is in its unit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Standing {
    pub state: State,
    pub unit: Unit,
    /// `None` for a title whose length nobody knows.
    pub target: Option<i64>,
    /// Rounded down.
    pub done: i64,
    /// Rounded up.
    pub left: Option<i64>,
    pub percent: Option<i64>,
    pub reached_on: Option<NaiveDate>,
    /// The days that remain, with today and without rest days.
    pub days_left: i64,
    /// Rest days until the end.
    pub rest_days: i64,
    /// What gets there on each of those days. It is worked out when a day
    /// begins, so that it stays the same until the next one.
    pub a_day: Option<i64>,
    /// That is needed once in so many days. More than 1 only for a few
    /// episodes in a long time.
    pub every_days: i64,
    /// `None` on a rest day, on a day between two episodes, and for words:
    /// Anki says how many they know, not which are from today.
    pub today: Option<Today>,
    pub heading: Option<Heading>,
    pub text: String,
}

/// What the log has for a plan. Time is in seconds here.
struct Measured<'a> {
    on: Box<dyn Fn(NaiveDate) -> i64 + 'a>,
    /// The first day with any of it, whether it counts for the plan or not.
    first: Option<NaiveDate>,
    before_today: i64,
    today: i64,
}

fn measure<'a>(plan: &'a Plan, log: &'a Log, title: Option<&'a Title>, known_words: i64) -> Measured<'a> {
    let on: Box<dyn Fn(NaiveDate) -> i64 + 'a> = match (plan.kind, title) {
        (PlanKind::Minutes, _) => match &plan.activity_id {
            Some(id) => Box::new(move |day| {
                log.days().get(&day).and_then(|day| day.activities.get(id)).copied().unwrap_or(0)
            }),
            None => Box::new(|day| log.days().get(&day).map_or(0, |day| day.seconds)),
        },
        (PlanKind::Characters, _) => Box::new(|day| log.days().get(&day).map_or(0, |day| day.characters)),
        (PlanKind::Cards, _) => Box::new(|day| log.days().get(&day).map_or(0, |day| day.cards)),
        (PlanKind::Title, Some(title)) => match plan.unit {
            Some(PlanUnit::Minutes) => Box::new(|day| title.days.get(&day).map_or(0, |day| day.seconds)),
            Some(PlanUnit::Episodes) => {
                let days = title.episodes(log);
                Box::new(move |day| days.get(&day).copied().unwrap_or(0))
            }
            _ => Box::new(|day| title.days.get(&day).map_or(0, |day| day.characters)),
        },
        (PlanKind::Title, None) => Box::new(|_| 0),
        (PlanKind::KnownWords, _) => {
            return Measured { on: Box::new(|_| 0), first: None, before_today: known_words, today: 0 };
        }
    };
    let from = if plan.kind.counts_from() { plan.from } else { NaiveDate::MIN };
    let counts = |day: &NaiveDate| (from..=plan.to.max(from)).contains(day) || plan.kind == PlanKind::Title;
    let before_today = log.days().range(..log.today).map(|(day, _)| *day).filter(counts).map(&on).sum();
    let today = if counts(&log.today) { on(log.today) } else { 0 };
    let first = log.days().keys().copied().find(|day| on(*day) > 0);
    Measured { on, first, before_today, today }
}

/// “1 March”, with the year if it isn't this one.
fn day_name(day: NaiveDate, today: NaiveDate) -> String {
    let format = if day.year() == today.year() { "%-d %B" } else { "%-d %B %Y" };
    day.format(format).to_string()
}

fn round_up(number: i64, unit: i64) -> i64 {
    (number + unit - 1) / unit
}

/// `title` is the one to finish, if it has time in the log, and `whole` is how
/// long it is, in the unit of the plan. `known_words` is how many they know now.
pub fn standing(
    plan: &Plan,
    log: &Log,
    title: Option<&Title>,
    whole: Option<i64>,
    known_words: i64,
) -> Standing {
    let today = log.today;
    let counted_in = plan.counted_in();
    let unit = counted_in.size();
    let target = plan.target.or(whole);
    let have = measure(plan, log, title, known_words);
    let all = have.before_today + have.today;
    let done = all / unit;
    let left = target.map(|target| round_up((target * unit - all).max(0), unit));
    let mark = title.and_then(|title| title.mark);
    let status_day = |status| mark.filter(|mark| mark.status == status).map(|mark| mark.day);

    let reached_on = match plan.kind {
        PlanKind::Title => status_day(Status::Finished),
        PlanKind::KnownWords => plan.reached_on,
        _ if left == Some(0) => {
            let mut sum = 0;
            plan.from.iter_days().take_while(|day| *day <= plan.to).find(|day| {
                sum += (have.on)(*day);
                sum >= target.unwrap_or(0) * unit
            })
        }
        _ => None,
    };
    let dropped_on = status_day(Status::Dropped);
    let state = match () {
        () if reached_on.is_some() => State::Reached,
        () if today > plan.to || dropped_on.is_some() => State::Ended,
        () if today < plan.from => State::Coming,
        () => State::Open,
    };

    let runs = matches!(state, State::Open | State::Coming);
    let remaining = || today.max(plan.from).iter_days().take_while(|day| *day <= plan.to);
    let (days_left, rest_days) = if runs {
        let rest = remaining().filter(|day| log.is_rest(*day)).count() as i64;
        (remaining().count() as i64 - rest, rest)
    } else {
        (0, 0)
    };
    let left_this_morning = target.map(|target| (target * unit - have.before_today).max(0));
    let a_day = left_this_morning
        .filter(|left| runs && *left > 0 && days_left > 0)
        .map(|left| round_up(round_up(left, unit), days_left))
        // A day has no more than that.
        .filter(|a_day| counted_in != Unit::Minutes || *a_day <= 24 * 60);
    // Fewer episodes than days: one now and then, and not one a day until they
    // run out long before the end.
    let every_days = match left_this_morning.map(|left| round_up(left, unit)) {
        Some(left) if counted_in == Unit::Episodes && a_day.is_some() => (days_left / left).max(1),
        _ => 1,
    };
    let rested_since = || {
        // Not backwards: that way, chrono begins at the end of time.
        let before = plan.from.iter_days().take_while(|day| *day < today);
        let last = before.filter(|day| (have.on)(*day) > 0).last();
        last.is_none_or(|last| {
            let days = last.iter_days().skip(1).take_while(|day| *day <= today);
            days.filter(|day| !log.is_rest(*day)).count() as i64 >= every_days
        })
    };
    let of_today = a_day
        .filter(|_| state == State::Open && plan.kind != PlanKind::KnownWords && !log.is_rest(today))
        .filter(|_| every_days == 1 || rested_since())
        .map(|a_day| Today { done: have.today / unit, left: (a_day - have.today / unit).max(0) });
    let heading =
        left_this_morning.zip(target).filter(|_| state == State::Open).and_then(|(before, target)| {
            heading(today, before, target * unit - all, pace(today, have.first, &have.on)?, "it")
        });

    let words = |number: i64| counted_in.write(number);
    let so_far = match target {
        Some(target) if counted_in == Unit::Minutes => format!("{} of {}", length(done), length(target)),
        Some(target) => format!("{} of {}", grouped(done), words(target)),
        None => words(done),
    };
    let by = day_name(plan.to, today);
    let text = match state {
        State::Reached => {
            let on = day_name(reached_on.unwrap_or(today), today);
            let early = reached_on.map_or(0, |day| (plan.to - day).num_days());
            match plan.kind {
                PlanKind::Title if early > 0 => {
                    format!("Finished on {on}, {} early.", amount(early, "day", "days"))
                }
                PlanKind::Title => format!("Finished on {on}."),
                _ => format!("Reached on {on}."),
            }
        }
        State::Ended => match dropped_on {
            Some(day) => format!("Put aside on {}, with {so_far}.", day_name(day, today)),
            None => format!("{so_far} by {by}."),
        },
        _ if target.is_none() => {
            "How long it is isn’t known. Set its length to see what that means for each day.".into()
        }
        _ if left == Some(0) && plan.kind == PlanKind::Title => match counted_in {
            Unit::Episodes => "All of its episodes are watched. Mark it as finished if that was all.".into(),
            Unit::Minutes => format!(
                "That is all of the {}. Mark it as finished if that was all.",
                words(target.unwrap_or(0))
            ),
            _ => "All of its characters are read. Mark it as finished if that was all.".into(),
        },
        _ => {
            let starts = match state {
                State::Coming => format!("Starts on {}. ", day_name(plan.from, today)),
                _ => String::new(),
            };
            let rest = match rest_days {
                0 => String::new(),
                days => format!(" That leaves out {}.", amount(days, "rest day", "rest days")),
            };
            let to_go = words(left.unwrap_or(0));
            match a_day {
                // On the last day, what is left says it all.
                _ if today == plan.to => format!("{to_go} to go. Today is its last day."),
                Some(a_day) if plan.kind == PlanKind::KnownWords => {
                    let more = amount(a_day, "more word", "more words");
                    format!("{starts}{more} a day gets there by {by}.{rest}")
                }
                Some(a_day) => {
                    let each = match every_days {
                        1 => "a day".to_owned(),
                        days => format!("every {days} days"),
                    };
                    format!("{starts}{} {each} gets there by {by}.{rest}", words(a_day))
                }
                // There is no point in counting down to what can't happen.
                None => format!("{starts}{so_far} so far."),
            }
        }
    };
    let percent = target.map(|target| {
        let share = all.min(target * unit) as f64 / (target * unit) as f64;
        (share * 100.0).floor() as i64
    });
    Standing {
        state,
        unit: counted_in,
        target,
        done,
        left,
        percent,
        reached_on,
        days_left,
        rest_days,
        a_day,
        every_days,
        today: of_today,
        heading,
        text,
    }
}

/// Notes that they know enough words now. That stays, as a milestone does, also
/// if they forget one tomorrow.
pub fn note_reached(
    conn: &Connection,
    plan: &mut Plan,
    known_words: i64,
    today: NaiveDate,
) -> rusqlite::Result<()> {
    let runs = (plan.from..=plan.to).contains(&today);
    let enough = plan.target.is_some_and(|target| known_words >= target);
    if plan.kind == PlanKind::KnownWords && plan.reached_on.is_none() && runs && enough {
        plan.reached_on = Some(today);
        // While an import is writing, only this answer has it. The next look notes it.
        if conn.is_autocommit() {
            conn.execute("UPDATE plans SET reached_on = ?2 WHERE id = ?1", params![plan.id, today])?;
        }
    }
    Ok(())
}
