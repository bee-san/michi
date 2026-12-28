//! Where this is heading: around when something comes, at the pace of the last
//! 30 days. Always a span of time and never a day, and nothing at all from too
//! little. docs/GOALS.md says why the numbers here are what they are.

use chrono::{Datelike, Days, NaiveDate};
use serde::Serialize;
use serde_json::{Value, json};

use crate::ingest::amount;
use crate::milestones;
use crate::progress::length;
use crate::totals::{Day, Log};

/// The days a pace is from. They end with yesterday, since today isn't over.
const WINDOW: u64 = 30;
/// So many of them need to have something, or it isn't a pace.
const LEAST_DAYS: usize = 10;
/// Nothing is said about what is further away than this, in days.
const FURTHEST: f64 = 180.0;
/// The span, next to the days it would take at exactly this pace.
const SOONEST: f64 = 0.7;
const LATEST: f64 = 1.6;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Heading {
    pub from: NaiveDate,
    pub to: NaiveDate,
    /// “around March or April”.
    pub when: String,
    pub text: String,
}

/// What a day had on average. `None` if the first day with any of it is less
/// than 30 days ago, or if too few of the days had some.
pub fn pace(today: NaiveDate, first: Option<NaiveDate>, on: impl Fn(NaiveDate) -> i64) -> Option<f64> {
    let start = today - Days::new(WINDOW);
    first.filter(|first| *first <= start)?;
    let days: Vec<_> = start.iter_days().take(WINDOW as usize).map(on).collect();
    let enough = days.iter().filter(|amount| **amount > 0).count() >= LEAST_DAYS;
    enough.then(|| days.iter().sum::<i64>() as f64 / WINDOW as f64)
}

/// Around when something is done, of which `before` was there when today began,
/// and `left` is left now. `what` is what the sentence is about: “it”, or
/// “1,000 hours”.
pub fn heading(today: NaiveDate, before: i64, left: i64, pace: f64, what: &str) -> Option<Heading> {
    // A day that has already had more than usual brings it nearer.
    let days = (before as f64 / pace).min(left as f64 / pace + 1.0);
    if left <= 0 || !(0.0..=FURTHEST).contains(&days) {
        return None;
    }
    let after = |factor: f64| today + Days::new((days * factor).ceil() as u64 - 1);
    let (from, to) = (after(SOONEST), after(LATEST));
    let when = around(from, to, today);
    let text = format!("At the pace of the last 30 days, {what} comes {when}.");
    Some(Heading { from, to, when, text })
}

/// “around March”, “around March or April”, “between March and June”. Months
/// say how rough it is, which two dates wouldn't.
fn around(from: NaiveDate, to: NaiveDate, today: NaiveDate) -> String {
    if to < today + Days::new(14) {
        return "in the next two weeks".into();
    }
    let year = if to.year() == today.year() { String::new() } else { format!(" {}", to.year()) };
    // “December or January 2027” would put both in 2027.
    let first = from.format(if from.year() == to.year() { "%B" } else { "%B %Y" });
    let last = to.format("%B");
    match (to.year() - from.year()) * 12 + to.month() as i32 - from.month() as i32 {
        0 => format!("around {last}{year}"),
        1 => format!("around {first} or {last}{year}"),
        _ => format!("between {first} and {last}{year}"),
    }
}

/// The next number above this one that is worth a word: 2,500 after 2,140, and
/// 150,000 after 120,000.
fn round_after(number: i64) -> i64 {
    let mut unit = 1;
    while unit * 10 <= number {
        unit *= 10;
    }
    let step = (unit / 2).max(1);
    (number / step + 1) * step
}

/// Around when the next numbers come: all hours, characters and cards so far.
/// The next milestone if it is near enough, or else the next round number.
pub fn next_numbers(log: &Log) -> Vec<Value> {
    type Of = fn(&Day) -> i64;
    // The name, how much of what is stored makes one, and where that is.
    let kinds: [(&str, i64, Of); 3] = [
        ("hours", 3600, |day| day.seconds),
        ("characters", 1, |day| day.characters),
        ("cards", 1, |day| day.cards),
    ];
    let mut found = Vec::new();
    for (kind, unit, of) in kinds {
        let on = |day: NaiveDate| log.days().get(&day).map_or(0, of);
        let first = log.days().iter().find(|(_, day)| of(day) > 0).map(|(day, _)| *day);
        let Some(pace) = pace(log.today, first, on) else { continue };
        let before: i64 = log.days().range(..log.today).map(|(_, day)| of(day)).sum();
        let now = before + on(log.today);
        let steps = milestones::step_after(kind, now / unit).into_iter().chain([round_after(now / unit)]);
        let next = steps.into_iter().find_map(|step| {
            let name = match kind {
                "hours" => amount(step, "hour", "hours"),
                "characters" => amount(step, "character", "characters"),
                _ => amount(step, "card", "cards"),
            };
            Some((step, heading(log.today, step * unit - before, step * unit - now, pace, &name)?, name))
        });
        let Some((step, heading, name)) = next else { continue };
        // Time is in minutes, as in goals.
        let a_day = if kind == "hours" { pace / 60.0 } else { pace }.round() as i64;
        let each = match kind {
            "hours" => length(a_day),
            "characters" => amount(a_day, "character", "characters"),
            _ => amount(a_day, "card", "cards"),
        };
        found.push(json!({
            "kind": kind,
            "name": name,
            "target": step,
            "done": now / unit,
            "a_day": a_day,
            "a_day_text": format!("{each} a day"),
            "from": heading.from,
            "to": heading.to,
            "when": heading.when,
            "text": heading.text,
        }));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    #[test]
    fn a_pace_needs_thirty_days_and_ten_with_something() {
        let today = day("2026-12-18");
        let of = |first: &str, every: i64| {
            pace(today, Some(day(first)), |date| if (today - date).num_days() % every == 0 { 60 } else { 0 })
        };
        assert_eq!(of("2026-11-18", 1), Some(60.0));
        assert_eq!(of("2026-11-19", 1), None, "29 days");
        assert_eq!(of("2026-01-01", 3), Some(20.0), "10 of 30");
        assert_eq!(of("2026-01-01", 4), None, "7 of 30");
        assert_eq!(pace(today, None, |_| 60), None);
        // Today isn't over, so it doesn't count yet.
        assert_eq!(pace(today, Some(day("2026-01-01")), |date| i64::from(date == today) * 900), None);
    }

    #[test]
    fn it_is_always_a_span_and_never_far_away() {
        let today = day("2026-12-18");
        let of = |left, pace| {
            heading(today, left, left, pace, "it")
                .map(|found| (found.from.to_string(), found.to.to_string(), found.text))
        };
        let expected = |from: &str, to: &str, when: &str| {
            Some((
                from.to_owned(),
                to.to_owned(),
                format!("At the pace of the last 30 days, it comes {when}."),
            ))
        };
        assert_eq!(of(100, 1.0), expected("2027-02-25", "2027-05-26", "between February and May 2027"));
        assert_eq!(of(30, 1.0), expected("2027-01-07", "2027-02-03", "around January or February 2027"));
        assert_eq!(of(8, 1.0), expected("2026-12-23", "2026-12-30", "in the next two weeks"));
        assert_eq!(of(1, 5.0), expected("2026-12-18", "2026-12-18", "in the next two weeks"));
        assert!(of(180, 1.0).is_some());
        assert_eq!(of(181, 1.0), None);
        assert_eq!((of(0, 1.0), of(50, 0.0)), (None, None));
        // Twenty were left this morning, and two are now.
        let near = heading(today, 20, 2, 1.0, "it").unwrap();
        assert_eq!(near.text, "At the pace of the last 30 days, it comes in the next two weeks.");
    }

    #[test]
    fn months_have_a_year_if_it_is_another_one_or_they_are_in_two() {
        let say = |from: &str, to: &str| around(day(from), day(to), day("2026-03-01"));
        assert_eq!(say("2026-04-02", "2026-04-28"), "around April");
        assert_eq!(say("2026-04-20", "2026-05-28"), "around April or May");
        assert_eq!(say("2026-04-20", "2026-08-01"), "between April and August");
        assert_eq!(say("2026-11-20", "2027-02-01"), "between November 2026 and February 2027");
        assert_eq!(say("2026-12-20", "2027-01-15"), "around December 2026 or January 2027");
        assert_eq!(say("2027-01-20", "2027-02-15"), "around January or February 2027");
    }

    #[test]
    fn round_numbers_are_half_steps_of_the_first_digit() {
        let numbers = [0, 9, 10, 87, 100, 3_196, 3_500, 127_170, 4_120_000];
        assert_eq!(numbers.map(round_after), [1, 10, 15, 90, 150, 3_500, 4_000, 150_000, 4_500_000]);
    }
}
