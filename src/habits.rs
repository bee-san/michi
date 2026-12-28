//! When they study, the most there has been, and where the shades of a year
//! begin (docs/API.md, `GET /stats/habits`).
//!
//! Nothing here comes from too little: the limits are below. What is left out
//! says nothing, and never that there was too little of it.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{Datelike, NaiveDate};

use crate::days::week_start;
use crate::model::Entry;
use crate::spans::period;
use crate::totals::{Log, own_offset};

/// So many days with time make a habit.
const FEWEST_DAYS: usize = 14;
/// The most of a day is one of at least so many days that had some of it, and
/// the longest session one of so many sessions.
const FEWEST_TO_CHOOSE_FROM: usize = 7;
/// The same for a week or a month.
const FEWEST_PERIODS: usize = 3;

/// What a shade can begin at. The next two begin at twice and four times that.
const MINUTES_A_DAY: &[i64] = &[5, 10, 15, 20, 30, 45, 60, 90, 120, 180, 240];
const MINUTES_AN_HOUR: &[i64] = &[1, 2, 3, 4, 5, 10, 15];
const COUNTS: &[i64] = &[
    1, 2, 5, 10, 20, 25, 50, 100, 200, 250, 500, 1000, 2000, 2500, 5000, 10_000, 20_000, 25_000, 50_000,
    100_000,
];

/// Where the second, third and fourth of four shades begin: each at twice the
/// one before, and so that the four are used as evenly as these sizes allow.
/// Where several do that as well, a usual day is in the middle. `None` if there
/// is nothing to shade.
fn steps(values: impl Iterator<Item = f64>, sizes: impl Iterator<Item = i64>) -> Option<[i64; 3]> {
    let mut values: Vec<_> = values.filter(|value| *value > 0.0).collect();
    values.sort_by(f64::total_cmp);
    let usual = *values.get(values.len() / 2)?;
    let uneven = |steps: &[i64; 3]| {
        let mut used = [0_u64; 4];
        for value in &values {
            used[steps.iter().filter(|step| *value >= **step as f64).count()] += 1;
        }
        used.iter().map(|used| used * used).sum::<u64>()
    };
    let off = |steps: &[i64; 3]| (steps[1] as f64 / usual).ln().abs();
    let all = sizes.map(|size| [size, size * 2, size * 4]);
    all.min_by(|a, b| uneven(a).cmp(&uneven(b)).then(off(a).total_cmp(&off(b))))
}

/// Where the shades of a day begin, for each of the three numbers. They come
/// from the whole log, so a shade means the same in every year.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shades {
    pub seconds: Option<[i64; 3]>,
    pub characters: Option<[i64; 3]>,
    pub cards: Option<[i64; 3]>,
}

pub fn shades(log: &Log) -> Shades {
    let of = |what: fn(&crate::totals::Day) -> i64, sizes: &[i64], unit: i64| {
        steps(log.days().values().map(|day| what(day) as f64), sizes.iter().map(|size| size * unit))
    };
    Shades {
        seconds: of(|day| day.seconds, MINUTES_A_DAY, 60),
        characters: of(|day| day.characters, COUNTS, 1),
        cards: of(|day| day.cards, COUNTS, 1),
    }
}

/// One hour on the clock, on one day of the week.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Cell {
    /// All of the time it had.
    pub seconds: f64,
    /// On how many different days.
    pub days: usize,
}

/// The hours of the day against the days of the week.
#[derive(Debug, PartialEq)]
pub struct When {
    /// The hours on the clock where they were, from the one a day starts with,
    /// each with Monday to Sunday.
    pub hours: Vec<(u32, [Cell; 7])>,
    /// How many Mondays to Sundays there were, also those without any time.
    pub weekdays: [i64; 7],
    /// Where the shades begin, in seconds of an average day.
    pub steps: [i64; 3],
}

/// An hour after midnight belongs to the evening before, as everywhere: 01:00
/// in the night to Saturday is Friday's. Both ends included. `None` without
/// enough days for a habit.
pub fn when(log: &Log, from: NaiveDate, to: NaiveDate) -> Option<When> {
    let first = log.calendar.rollover();
    let mut cells: Vec<[(f64, BTreeSet<NaiveDate>); 7]> = vec![Default::default(); 24];
    let mut with_time = BTreeSet::new();
    for part in log.parts().filter(|part| (from..=to).contains(&part.day)) {
        with_time.insert(part.day);
        let weekday = part.day.weekday().num_days_from_monday() as usize;
        for (hour, share) in
            log.calendar.clock_hours(part.from, part.to, own_offset(&log.calendar, part.entry))
        {
            let cell = &mut cells[((hour + 24 - first) % 24) as usize][weekday];
            cell.0 += part.seconds * share;
            cell.1.insert(part.day);
        }
    }
    if with_time.len() < FEWEST_DAYS {
        return None;
    }
    // Days before the log began, and days to come, had no chance of any time.
    let mut weekdays = [0; 7];
    let began = log.first_day().unwrap_or(from).max(from);
    for day in began.iter_days().take_while(|day| *day <= to.min(log.today)) {
        weekdays[day.weekday().num_days_from_monday() as usize] += 1;
    }
    let hours: Vec<_> = (0..24)
        .zip(cells)
        .map(|(place, days)| {
            ((place + first) % 24, days.map(|(seconds, days)| Cell { seconds, days: days.len() }))
        })
        .collect();
    let averages = hours.iter().flat_map(|(_, days)| {
        days.iter().zip(weekdays).map(|(cell, days)| cell.seconds / days.max(1) as f64)
    });
    let steps = steps(averages, MINUTES_AN_HOUR.iter().map(|size| size * 60))?;
    Some(When { hours, weekdays, steps })
}

/// The most of each. `None` where there wasn't enough to choose from.
#[derive(Debug, Default)]
pub struct Bests<'a> {
    /// The entry with the most time that counts, and the day it began.
    pub session: Option<(&'a Entry, NaiveDate, i64)>,
    pub seconds: Option<(NaiveDate, i64)>,
    pub characters: Option<(NaiveDate, i64)>,
    pub cards: Option<(NaiveDate, i64)>,
    /// By its Monday, and by its first day.
    pub week: Option<(NaiveDate, i64)>,
    pub month: Option<(NaiveDate, i64)>,
}

/// The one with the most. The first one, if there are several.
fn most<K>(all: impl Iterator<Item = (K, i64)>, fewest: usize) -> Option<(K, i64)> {
    let mut best: Option<(K, i64)> = None;
    let mut found = 0;
    for (key, value) in all.filter(|(_, value)| *value > 0) {
        found += 1;
        if best.as_ref().is_none_or(|(_, most)| value > *most) {
            best = Some((key, value));
        }
    }
    best.filter(|_| found >= fewest)
}

/// Both ends included. A week or a month belongs to the day it begins on, and
/// is always whole, so each is in one year only. A session belongs to the day
/// it began. A timer that is still running isn't one yet.
pub fn bests(log: &Log, from: Option<NaiveDate>, to: Option<NaiveDate>) -> Bests<'_> {
    let within = |day: NaiveDate| from.is_none_or(|from| from <= day) && to.is_none_or(|to| day <= to);
    let days = |what: fn(&crate::totals::Day) -> i64| {
        let days = log.days().iter().filter(|(day, _)| within(**day) && **day <= log.today);
        most(days.map(|(day, total)| (*day, what(total))), FEWEST_TO_CHOOSE_FROM)
    };
    let periods = |start: fn(NaiveDate) -> NaiveDate| {
        let mut periods: BTreeMap<NaiveDate, i64> = BTreeMap::new();
        for (day, total) in log.days().range(..=log.today) {
            *periods.entry(start(*day)).or_default() += total.seconds;
        }
        most(periods.into_iter().filter(|(start, _)| within(*start)), FEWEST_PERIODS)
    };
    let counted = log.counted();
    let sessions = log.entries().iter().filter(|entry| entry.end_at.is_some()).filter_map(|entry| {
        let seconds = counted.get(entry.id.as_str())?.round() as i64;
        let day = log.day_of(entry);
        within(day).then_some(((entry, day), seconds))
    });
    Bests {
        session: most(sessions, FEWEST_TO_CHOOSE_FROM).map(|((entry, day), seconds)| (entry, day, seconds)),
        seconds: days(|day| day.seconds),
        characters: days(|day| day.characters),
        cards: days(|day| day.cards),
        week: periods(week_start),
        month: periods(|day| period("month", day).map_or(day, |(first, _)| first)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shades_are_used_as_evenly_as_they_can_be() {
        let of = |values: &[i64]| steps(values.iter().map(|value| *value as f64), COUNTS.iter().copied());
        assert_eq!(of(&[]), None);
        assert_eq!(of(&[0, 0]), None);
        // One in each: up to 99, up to 199, up to 399, and more.
        assert_eq!(of(&[60, 0, 130, 260, 900]), Some([100, 200, 400]));
        assert_eq!(of(&[2400, 4500, 9000, 30_000]), Some([2500, 5000, 10_000]));
        // A single day is neither the palest nor the darkest.
        assert_eq!(of(&[1000]), Some([500, 1000, 2000]));
        // Each step is twice the one before, whatever is in it.
        assert!(
            [1, 7, 80, 5_000_000].iter().all(|n| of(&[*n]).is_some_and(|[a, b, c]| b == a * 2 && c == b * 2))
        );
    }

    #[test]
    fn the_first_of_several_is_the_best() {
        let days = [("a", 5), ("b", 9), ("c", 9), ("d", 0)];
        assert_eq!(most(days.into_iter(), 3), Some(("b", 9)));
        assert_eq!(most(days.into_iter(), 4), None, "a day without any isn't one to choose from");
    }
}
