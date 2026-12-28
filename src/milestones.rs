//! Milestones: reached once, kept for good (docs/GOALS.md).
//!
//! [`reached`] works them out from the log. [`update`] notes the new ones each
//! time a call shows them, so it doesn't matter who changed the log, or how.

use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{DateTime, Days, Duration, NaiveDate, Utc};
use rusqlite::{Connection, params};
use serde_json::{Value, json};

use crate::days::{Calendar, week_start};
use crate::entries::local_text;
use crate::error::{Error, Result};
use crate::ingest::amount;
use crate::model::{GoalKind, new_id, utc_text};
use crate::totals::Log;

/// Days in a row at the goal.
const STREAKS: &[i64] = &[3, 7, 14, 30, 50, 100, 200, 365];
const HOURS: &[i64] = &[10, 50, 100, 250, 500, 1_000, 2_000];
const CARDS: &[i64] = &[1_000, 5_000, 10_000, 25_000, 50_000, 100_000];
const CHARACTERS: &[i64] = &[100_000, 500_000, 1_000_000, 2_000_000, 5_000_000, 10_000_000];

const DAY_AT_GOAL: &str = "day_at_goal";
const WEEK_AT_GOAL: &str = "week_at_goal";
/// The start of the key of a finished title. The rest is the title's ID. These
/// come from what they say about a title, and not from the log.
const FINISHED: &str = "finished";
/// The start of the key of a best week. The rest is its Monday.
const BEST_WEEK: &str = "best_week";

/// One that is older than this when Michi first finds it isn't news: it came
/// with imported history.
const NEWS_DAYS: i64 = 7;

/// A milestone in the log, whether it has been noted or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reached {
    pub key: String,
    pub day: NaiveDate,
    /// How many seconds the day had by then. `None` for cards and characters,
    /// for which only the day is known.
    seconds: Option<i64>,
}

impl Reached {
    /// When it was reached. Always a moment of its day: time that runs up to
    /// 04:00 would otherwise date it to the next one.
    pub fn moment(&self, log: &Log) -> DateTime<Utc> {
        let moment = self.seconds.and_then(|seconds| log.moment_with(self.day, seconds));
        let end = log.calendar.day_start(self.day + Days::new(1)) - Duration::seconds(1);
        moment.unwrap_or_else(|| log.last_moment(self.day)).min(end)
    }
}

/// Every milestone the log has, each on the first day it was reached.
pub fn reached(log: &Log) -> Vec<Reached> {
    let mut found: Vec<Reached> = Vec::new();
    let Some(first) = log.first_day() else { return found };
    let mut add = |key: String, day, seconds| {
        if found.iter().all(|other| other.key != key) {
            found.push(Reached { key, day, seconds });
        }
    };
    let (mut streak, mut longest) = (0, 0);
    let (mut time, mut cards, mut characters) = (0, 0, 0);
    let (mut week_time, mut week_days) = (0, 0);
    for day in first.iter_days().take_while(|day| *day <= log.today) {
        let total = log.day(day);
        let goal = log.target(GoalKind::DailyMinutes, None, day);
        let goal_time = goal.unwrap_or(1) * 60;
        let at_goal = log.reached(day);

        if at_goal && goal.is_some() {
            add(DAY_AT_GOAL.into(), day, Some(goal_time));
        }
        streak = log.streak_after(day, streak);
        for step in passed(STREAKS, 1, longest, streak) {
            add(format!("streak:{step}"), day, Some(goal_time));
        }
        longest = longest.max(streak);

        for step in passed(HOURS, 3600, time, time + total.seconds) {
            add(format!("hours:{step}"), day, Some(step * 3600 - time));
        }
        for step in passed(CARDS, 1, cards, cards + total.cards) {
            add(format!("cards:{step}"), day, None);
        }
        for step in passed(CHARACTERS, 1, characters, characters + total.characters) {
            add(format!("characters:{step}"), day, None);
        }
        time += total.seconds;
        cards += total.cards;
        characters += total.characters;

        // A week is at goal once it has reached each goal for a week.
        if day == week_start(day) {
            (week_time, week_days) = (0, 0);
        }
        let by_time = log
            .target(GoalKind::WeeklyMinutes, None, day)
            .map(|target| (week_time + total.seconds >= target * 60, target * 60 - week_time));
        week_time += total.seconds;
        let by_days = log.target(GoalKind::WeeklyDays, None, day).map(|target| {
            (week_days + i64::from(at_goal) >= target, if week_days >= target { 0 } else { goal_time })
        });
        week_days += i64::from(at_goal);
        let goals = || [by_time, by_days].into_iter().flatten();
        if goals().all(|(reached, _)| reached)
            && let Some(seconds) = goals().map(|(_, seconds)| seconds).max()
        {
            add(WEEK_AT_GOAL.into(), day, Some(seconds.max(0)));
        }
    }

    // Only the best week of all. Otherwise a long history would bring one for
    // each of its first weeks.
    if let Some((monday, _)) = log.best_week()
        && let Some((_, before)) = log.best_week_before(monday)
    {
        let mut week = 0;
        for day in monday.iter_days().take(7) {
            let seconds = log.day(day).seconds;
            if week + seconds > before {
                add(format!("{BEST_WEEK}:{monday}"), day, Some(before - week + 1));
                break;
            }
            week += seconds;
        }
    }
    found
}

/// The steps that lie above `before` and not above `after`.
fn passed(steps: &[i64], unit: i64, before: i64, after: i64) -> impl Iterator<Item = i64> {
    steps.iter().copied().filter(move |step| (before + 1..=after).contains(&(step * unit)))
}

/// The first step of a milestone above a number: hours, characters or cards.
pub fn step_after(kind: &str, number: i64) -> Option<i64> {
    let steps = match kind {
        "hours" => HOURS,
        "characters" => CHARACTERS,
        "cards" => CARDS,
        _ => return None,
    };
    steps.iter().copied().find(|step| *step > number)
}

/// Whether a key is one of the steps above.
pub fn is_one(key: &str) -> bool {
    let steps = |kind: &str| match kind {
        "streak" => STREAKS,
        "hours" => HOURS,
        "cards" => CARDS,
        "characters" => CHARACTERS,
        _ => &[],
    };
    key.split_once(':')
        .is_some_and(|(kind, step)| step.parse().is_ok_and(|step: i64| steps(kind).contains(&step)))
}

/// Notes milestones that aren't in the database yet. One that is there stays,
/// whatever happens to the log. Only its date can still change, to an earlier
/// day, when older history is imported.
pub fn update(conn: &Connection, log: &Log) -> anyhow::Result<()> {
    let known: HashMap<String, DateTime<Utc>> = conn
        .prepare_cached("SELECT key, reached_at FROM milestones")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let new = |log: &Log| -> Vec<Reached> {
        let is_new = |found: &Reached| {
            known.get(&found.key).is_none_or(|noted| found.day < log.calendar.day_of(*noted))
        };
        reached(log).into_iter().filter(is_new).collect()
    };
    let mut found = new(log);
    // While an import is writing, they wait for the next look.
    if found.is_empty() || !conn.is_autocommit() {
        return Ok(());
    }
    // A timer that was forgotten can still be corrected, and a milestone stays
    // for good. So a running one doesn't count here until it is stopped.
    let stopped;
    let mut log = log;
    if log.timer().is_some() {
        stopped = log.without_timer();
        log = &stopped;
        found = new(log);
    }
    let tx = conn.unchecked_transaction()?;
    for milestone in found {
        let old = (log.today - milestone.day).num_days() > NEWS_DAYS;
        tx.prepare_cached(
            "INSERT INTO milestones (id, key, reached_at, seen_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (key) DO UPDATE SET reached_at = excluded.reached_at
             WHERE excluded.reached_at < reached_at",
        )?
        .execute(params![
            new_id(),
            milestone.key,
            utc_text(milestone.moment(log)),
            old.then(|| utc_text(log.now)),
        ])?;
    }
    tx.commit()?;
    Ok(())
}

/// Takes back what was noted since a moment and isn't in the log any more,
/// because days were taken back. A finished title isn't from the log.
pub fn take_back(conn: &Connection, log: &Log, since: DateTime<Utc>) -> anyhow::Result<()> {
    let there: HashSet<String> = reached(log).into_iter().map(|found| found.key).collect();
    for noted in all(conn)? {
        if noted.reached_at >= since && !there.contains(&noted.key) && finished_title(&noted.key).is_none() {
            conn.execute("DELETE FROM milestones WHERE key = ?1", [noted.key])?;
        }
    }
    Ok(())
}

/// Notes that a title was finished. `ids` are those of all its names, the main
/// one first: under whichever name it was finished before, it is one milestone.
/// One that is there keeps its day, unless `was` is that day: then the day is
/// being corrected.
pub fn finish(
    conn: &Connection,
    log: &Log,
    ids: &[&str],
    day: NaiveDate,
    was: Option<NaiveDate>,
) -> anyhow::Result<()> {
    // Today it is this moment. For another day only the day is known.
    let at = if day == log.today {
        log.now
    } else {
        Reached { key: String::new(), day, seconds: None }.moment(log)
    };
    match finished(conn, log, ids)? {
        Some((key, noted)) if was == Some(noted) => {
            conn.execute("UPDATE milestones SET reached_at = ?2 WHERE key = ?1", params![key, utc_text(at)])?;
        }
        Some(_) => {}
        None => {
            let old = (log.today - day).num_days() > NEWS_DAYS;
            conn.execute(
                "INSERT INTO milestones (id, key, reached_at, seen_at) VALUES (?1, ?2, ?3, ?4)",
                params![
                    new_id(),
                    format!("{FINISHED}:{}", ids[0]),
                    utc_text(at),
                    old.then(|| utc_text(log.now))
                ],
            )?;
        }
    }
    Ok(())
}

/// Takes back that a title was finished on a day, because it was a slip.
pub fn unfinish(conn: &Connection, log: &Log, ids: &[&str], day: NaiveDate) -> anyhow::Result<()> {
    if let Some((key, noted)) = finished(conn, log, ids)?
        && noted == day
    {
        conn.execute("DELETE FROM milestones WHERE key = ?1", [key])?;
    }
    Ok(())
}

/// The ID of the title that was finished, from the key of its milestone.
pub fn finished_title(key: &str) -> Option<&str> {
    key.strip_prefix(FINISHED)?.strip_prefix(':')
}

/// The key and the day of the milestone of a title.
fn finished(conn: &Connection, log: &Log, ids: &[&str]) -> rusqlite::Result<Option<(String, NaiveDate)>> {
    let all = all(conn)?;
    let of = |id: &&str| {
        let key = format!("{FINISHED}:{id}");
        let found = all.iter().find(|milestone| milestone.key == key)?;
        Some((key, log.calendar.day_of(found.reached_at)))
    };
    Ok(ids.iter().find_map(of))
}

/// A milestone in the database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Milestone {
    pub key: String,
    pub reached_at: DateTime<Utc>,
    /// Whether a page has shown it, or it was old when Michi found it.
    pub seen: bool,
    /// What was finished, if that is what it is for.
    title: Option<String>,
}

/// Every milestone reached, the first one first.
pub fn all(conn: &Connection) -> rusqlite::Result<Vec<Milestone>> {
    conn.prepare_cached(
        "SELECT key, reached_at, seen_at IS NOT NULL, titles.name
         FROM milestones LEFT JOIN titles ON key = 'finished:' || titles.id ORDER BY reached_at, milestones.id",
    )?
    .query_map([], |row| {
        Ok(Milestone { key: row.get(0)?, reached_at: row.get(1)?, seen: row.get(2)?, title: row.get(3)? })
    })?
    .collect()
}

/// Notes that a page has shown these. All of them or, if one isn't there, none.
pub fn mark_seen(conn: &Connection, now: DateTime<Utc>, keys: &[String]) -> Result<()> {
    let tx = conn.unchecked_transaction()?;
    for key in keys {
        let found = tx.execute(
            "UPDATE milestones SET seen_at = coalesce(seen_at, ?2) WHERE key = ?1",
            params![key, utc_text(now)],
        )?;
        if found == 0 {
            return Err(Error::field(
                "keys",
                format!("“{key}” isn’t a milestone that was reached. Send keys from “milestones_new”."),
            ));
        }
    }
    tx.commit()?;
    Ok(())
}

/// What a milestone that comes from the log is called.
fn name(key: &str) -> String {
    let (kind, rest) = key.split_once(':').unwrap_or((key, ""));
    match (kind, rest.parse::<i64>()) {
        ("streak", Ok(number)) => amount(number, "day in a row", "days in a row"),
        ("hours", Ok(number)) => amount(number, "hour of Japanese", "hours of Japanese"),
        ("cards", Ok(number)) => amount(number, "card reviewed", "cards reviewed"),
        ("characters", Ok(number)) => amount(number, "character read", "characters read"),
        (DAY_AT_GOAL, _) => "First day at goal".into(),
        (WEEK_AT_GOAL, _) => "First week at goal".into(),
        (BEST_WEEK, _) => "Best week so far".into(),
        _ => key.to_owned(),
    }
}

impl Milestone {
    pub fn name(&self) -> String {
        self.title.as_ref().map_or_else(|| name(&self.key), |title| format!("Finished {title}"))
    }

    /// A milestone as the API writes it.
    pub fn json(&self, calendar: &Calendar) -> Value {
        json!({
            "key": self.key,
            "name": self.name(),
            "day": calendar.day_of(self.reached_at),
            "reached_at": local_text(self.reached_at, calendar.offset_at(self.reached_at)),
        })
    }
}

/// The next milestone of each kind that has numbers, with how far it is.
pub fn next(log: &Log, reached: &[Milestone]) -> Vec<Value> {
    let all = log.sum(log.first_day().unwrap_or(log.today), log.today);
    let done = BTreeMap::from([
        ("streak", log.streak().days),
        ("hours", all.seconds / 3600),
        ("cards", all.cards),
        ("characters", all.characters),
    ]);
    [("streak", STREAKS), ("hours", HOURS), ("cards", CARDS), ("characters", CHARACTERS)]
        .into_iter()
        .filter_map(|(kind, steps)| {
            let key = |step: &i64| format!("{kind}:{step}");
            let step = steps.iter().find(|step| reached.iter().all(|other| other.key != key(step)))?;
            Some(json!({
                "key": key(step),
                "name": name(&key(step)),
                "target": step,
                "done": done[kind],
                "left": (step - done[kind]).max(0),
            }))
        })
        .collect()
}
