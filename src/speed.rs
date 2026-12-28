//! How fast they read, in characters an hour (docs/API.md, `GET /stats/speed`).
//!
//! Every speed is all characters over all of their time, so an evening weighs
//! more than five minutes. Speeds are never averaged. There is none where too
//! little was read for one: the limits are below.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::AddAssign;

use chrono::{DateTime, Days, NaiveDate, Utc};

use crate::model::{Activity, Entry, Source};
use crate::totals::{Log, own_offset};

const MINUTE: f64 = 60.0;
const HOUR: f64 = 3600.0;

/// The least reading behind the speed of an entry or a day.
pub const LEAST: f64 = 10.0 * MINUTE;
/// The same for a week, a month, a title, or any longer stretch.
pub const LEAST_LONGER: f64 = 30.0 * MINUTE;
/// The same for one point of the trend.
const LEAST_TREND: f64 = HOUR;

/// An hour of the day needs this much reading, on this many days. With fewer
/// such hours than [`FEWEST_HOURS`], there is nothing to compare.
const LEAST_CLOCK_HOUR: f64 = HOUR;
const FEWEST_DAYS_AN_HOUR: usize = 3;
const FEWEST_HOURS: usize = 3;

/// “Three months ago” is the same four weeks, 13 weeks earlier. Both need this
/// much reading, on this many days, and a difference that isn't just noise.
const COMPARED_DAYS: u64 = 28;
const COMPARED_WITH: u64 = 91;
const LEAST_COMPARED: f64 = 5.0 * HOUR;
const FEWEST_DAYS_COMPARED: usize = 5;
const LEAST_PERCENT: f64 = 5.0;

/// Characters, and the time they took.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Amount {
    pub seconds: f64,
    pub characters: f64,
}

impl AddAssign for Amount {
    fn add_assign(&mut self, other: Self) {
        self.seconds += other.seconds;
        self.characters += other.characters;
    }
}

impl Amount {
    fn exact(self) -> f64 {
        self.characters * HOUR / self.seconds
    }

    /// Characters an hour, if there are at least so many seconds.
    pub fn speed(self, least: f64) -> Option<i64> {
        (self.seconds > 0.0 && self.seconds >= least).then(|| self.exact().round() as i64)
    }
}

/// Whether the speed of an entry is theirs. Subtitles come as fast as the show
/// does, so nothing they watched or listened to has one.
pub fn is_reading(entry: &Entry, activities: &[Activity]) -> bool {
    let kind = activities.iter().find(|activity| activity.id == entry.activity_id);
    let kind = kind.and_then(|activity| activity.builtin.as_deref());
    entry.chars > 0
        && entry.end_at.is_some()
        && entry.source != Source::Telly
        && !matches!(kind, Some("watching" | "listening" | "anki"))
}

/// The speed of one entry, over all of it.
pub fn of_entry(entry: &Entry, activities: &[Activity]) -> Option<i64> {
    let amount = Amount { seconds: entry.seconds?, characters: entry.chars as f64 };
    is_reading(entry, activities).then(|| amount.speed(LEAST))?
}

/// What was read on each day.
#[derive(Debug, Clone, Default)]
pub struct ReadOn(BTreeMap<NaiveDate, Amount>);

impl ReadOn {
    pub fn add(&mut self, day: NaiveDate, amount: Amount) {
        *self.0.entry(day).or_default() += amount;
    }

    /// Both ends included.
    pub fn sum(&self, from: NaiveDate, to: NaiveDate) -> Amount {
        let mut sum = Amount::default();
        if from <= to {
            self.0.range(from..=to).for_each(|(_, amount)| sum += *amount);
        }
        sum
    }

    /// The speed over the last `days` days up to one, which moves more calmly
    /// than that of each day.
    pub fn trend(&self, to: NaiveDate, days: u64) -> Option<i64> {
        self.sum(to - Days::new(days - 1), to).speed(LEAST_TREND)
    }
}

/// What was read of an entry on one day.
struct Part<'a> {
    title: &'a str,
    day: NaiveDate,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
    offset_min: Option<i32>,
    amount: Amount,
}

/// One kind of reading, such as visual novels. Kinds are never added up: a page
/// of a novel and a line of a game aren't read alike.
pub struct Kind<'a> {
    pub activity_id: &'a str,
    parts: Vec<Part<'a>>,
    days: ReadOn,
}

#[derive(Debug, PartialEq)]
pub struct Title {
    pub title: String,
    pub amount: Amount,
    pub last_day: NaiveDate,
}

/// The same four weeks, now and three months ago.
#[derive(Debug, PartialEq)]
pub struct Faster {
    pub percent: i64,
    pub now: (NaiveDate, NaiveDate, Amount),
    pub before: (NaiveDate, NaiveDate, Amount),
}

impl Faster {
    pub fn text(&self) -> String {
        format!("You read {}% faster than three months ago.", self.percent)
    }
}

/// All reading in the log, by kind.
pub fn kinds<'a>(log: &'a Log, activities: &[Activity]) -> Vec<Kind<'a>> {
    let mut kinds: BTreeMap<&str, Kind> = BTreeMap::new();
    for part in log.amounts() {
        let entry = part.entry;
        let amount = Amount { seconds: part.seconds, characters: part.characters as f64 };
        if amount.seconds <= 0.0 || !is_reading(entry, activities) {
            continue;
        }
        let kind = kinds.entry(&entry.activity_id).or_insert_with(|| Kind {
            activity_id: &entry.activity_id,
            parts: Vec::new(),
            days: ReadOn::default(),
        });
        kind.days.add(part.day, amount);
        kind.parts.push(Part {
            title: log.title_of(entry),
            day: part.day,
            from: part.from,
            to: part.to,
            offset_min: own_offset(&log.calendar, entry),
            amount,
        });
    }
    kinds.into_values().collect()
}

impl Kind<'_> {
    /// Both ends included.
    pub fn sum(&self, from: NaiveDate, to: NaiveDate) -> Amount {
        self.days.sum(from, to)
    }

    pub fn trend(&self, to: NaiveDate, days: u64) -> Option<i64> {
        self.days.trend(to, days)
    }

    /// Titles with enough reading for a speed, the one read last first. That is
    /// no ranking: a hard book is slow.
    pub fn titles(&self, from: NaiveDate, to: NaiveDate) -> Vec<Title> {
        let mut found: BTreeMap<&str, (Amount, NaiveDate)> = BTreeMap::new();
        for part in self.parts.iter().filter(|part| (from..=to).contains(&part.day)) {
            let title = found.entry(part.title).or_default();
            title.0 += part.amount;
            title.1 = title.1.max(part.day);
        }
        let mut titles: Vec<_> = found
            .into_iter()
            .filter(|(title, (amount, _))| !title.is_empty() && amount.speed(LEAST_LONGER).is_some())
            .map(|(title, (amount, last_day))| Title { title: title.to_owned(), amount, last_day })
            .collect();
        titles
            .sort_by(|a, b| b.last_day.cmp(&a.last_day).then(b.amount.seconds.total_cmp(&a.amount.seconds)));
        titles
    }

    /// The hours on the clock where they were, from the one a day starts with.
    /// The characters of an entry are spread evenly over it. Empty if there
    /// are too few hours to compare.
    pub fn hours(&self, log: &Log, from: NaiveDate, to: NaiveDate) -> Vec<(u32, Amount)> {
        let mut found: BTreeMap<u32, (Amount, BTreeSet<NaiveDate>)> = BTreeMap::new();
        let first = log.calendar.rollover();
        for part in self.parts.iter().filter(|part| (from..=to).contains(&part.day)) {
            for (hour, share) in log.calendar.clock_hours(part.from, part.to, part.offset_min) {
                let hour = found.entry((hour + 24 - first) % 24).or_default();
                hour.0 += Amount {
                    seconds: part.amount.seconds * share,
                    characters: part.amount.characters * share,
                };
                hour.1.insert(part.day);
            }
        }
        let hours: Vec<_> = found
            .into_iter()
            .filter(|(_, (amount, days))| {
                amount.speed(LEAST_CLOCK_HOUR).is_some() && days.len() >= FEWEST_DAYS_AN_HOUR
            })
            .map(|(hour, (amount, _))| ((hour + first) % 24, amount))
            .collect();
        if hours.len() < FEWEST_HOURS { Vec::new() } else { hours }
    }

    /// Only good news, and only if it rests on enough reading. A harder book
    /// makes anyone slower, so there is nothing to say about that.
    pub fn faster(&self, today: NaiveDate) -> Option<Faster> {
        let weeks = |to: NaiveDate| {
            let from = to - Days::new(COMPARED_DAYS - 1);
            let amount = self.sum(from, to);
            let enough = amount.seconds >= LEAST_COMPARED
                && self.days.0.range(from..=to).count() >= FEWEST_DAYS_COMPARED;
            enough.then_some((from, to, amount))
        };
        let (now, before) = (weeks(today)?, weeks(today - Days::new(COMPARED_WITH))?);
        let percent = (now.2.exact() / before.2.exact() - 1.0) * 100.0;
        // A hair of room, because 10,500 over 10,000 isn't exactly 1.05 here.
        (percent > LEAST_PERCENT - 1e-9).then_some(Faster { percent: percent.round() as i64, now, before })
    }
}
