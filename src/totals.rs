//! Adds up the log: which day each minute belongs to, minutes that are in two
//! entries at once, the goal, and the streak (docs/GOALS.md).
//!
//! Everything is worked out from the whole log each time. That is a few
//! thousand rows a year, and there is then no stored total that can be wrong.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use chrono::{DateTime, Days, Duration, NaiveDate, SubsecRound, Utc};
use rusqlite::Connection;
use serde::Serialize;

use crate::apps::telly;
use crate::days::{Calendar, day_at_offset, day_start_at_offset, week_start};
use crate::db;
use crate::goals::{self, Goal};
use crate::model::{Entry, GoalKind, Source};
use crate::rest;
use crate::titles::{Filed, Notes};

/// What happened on one day.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Day {
    pub seconds: i64,
    /// Seconds by activity ID. They add up to `seconds`.
    pub activities: BTreeMap<String, i64>,
    pub characters: i64,
    /// Different cards answered in Anki.
    pub cards: i64,
    /// Cards made from what they read or watched.
    pub cards_mined: i64,
    /// What the numbers came from.
    pub sources: BTreeSet<String>,
}

/// Several days together.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sum {
    pub seconds: i64,
    pub activities: BTreeMap<String, i64>,
    pub characters: i64,
    pub cards: i64,
    pub cards_mined: i64,
    pub days_with_time: i64,
    pub days_at_goal: i64,
    /// The day with the most time. The first one, if there are several.
    pub best: Option<(NaiveDate, i64)>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Streak {
    pub days: i64,
    pub includes_today: bool,
    pub longest: i64,
    /// Days at the goal out of the last 30, today included.
    pub at_goal_last_30: i64,
    /// Whether today is a rest day.
    pub rest_today: bool,
}

/// Days that had a daily goal, and those of them that reached it. A streak and
/// `days_at_goal` also count days without a goal, for which a minute is enough,
/// so only this can say “at goal” and be true.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct GoalDays {
    pub set: i64,
    pub reached: i64,
}

/// What went into one title: a novel, a show, a podcast.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Title {
    pub activity_id: String,
    /// Empty for entries without one, such as those of Anki.
    pub title: String,
    pub seconds: i64,
    pub characters: i64,
    pub cards_mined: i64,
    /// The last day with something of it, within the days that were asked for.
    pub last_day: NaiveDate,
}

/// Characters and cards mined, from one entry, on one day.
struct Amount {
    entry: usize,
    day: NaiveDate,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
    /// The entry's own time there, also if a surer entry covers it: that is
    /// how long the characters took.
    seconds: f64,
    characters: i64,
    cards_mined: i64,
}

/// The characters of an entry on one day, and how long they took.
pub struct Characters<'a> {
    pub entry: &'a Entry,
    pub day: NaiveDate,
    pub from: DateTime<Utc>,
    pub to: DateTime<Utc>,
    pub seconds: f64,
    pub characters: i64,
}

/// What one entry adds to one day.
pub struct Share<'a> {
    pub entry: &'a Entry,
    pub day: NaiveDate,
    /// The time that counts.
    pub seconds: f64,
    pub characters: i64,
    pub cards_mined: i64,
}

/// A stretch of time that counts, all of it on one day.
pub struct Part {
    pub day: NaiveDate,
    pub from: DateTime<Utc>,
    pub to: DateTime<Utc>,
    pub seconds: f64,
    /// Only if they were somewhere that the zones table doesn't say.
    pub offset_min: Option<i32>,
}

/// Time that counts, from one entry, on one day.
struct Piece {
    entry: usize,
    day: NaiveDate,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
    seconds: f64,
}

/// What a log is added up from.
#[derive(Debug, Clone)]
pub struct Facts {
    pub calendar: Calendar,
    pub goals: Vec<Goal>,
    /// The entries that count.
    pub entries: Vec<Entry>,
    /// Characters with no time of their own: day, source, characters.
    pub day_chars: Vec<(NaiveDate, String, i64)>,
    /// Different cards answered in Anki on each day.
    pub cards: Vec<(NaiveDate, i64)>,
    /// Days that don't end a streak.
    pub rest: BTreeSet<NaiveDate>,
}

impl Facts {
    pub fn read(conn: &Connection) -> anyhow::Result<Self> {
        Ok(Self {
            calendar: db::calendar(conn)?,
            goals: goals::all(conn)?,
            entries: db::entries_that_count(conn)?,
            day_chars: db::day_chars(conn)?,
            cards: db::cards_by_day(conn)?,
            rest: rest::days(conn)?.into_iter().map(|(day, _)| day).collect(),
        })
    }
}

/// The whole log, added up.
pub struct Log {
    pub calendar: Calendar,
    pub now: DateTime<Utc>,
    pub today: NaiveDate,
    pub goals: Vec<Goal>,
    rest: BTreeSet<NaiveDate>,
    entries: Vec<Entry>,
    filed: Filed,
    /// The IDs of entries that were only cards on notes they had already.
    old_notes: HashSet<String>,
    pieces: Vec<Piece>,
    amounts: Vec<Amount>,
    days: BTreeMap<NaiveDate, Day>,
}

/// Which source is believed when two entries cover the same minute: the lowest.
fn rank(source: Source) -> u8 {
    match source {
        Source::Timer | Source::Added => 0,
        Source::Gsm | Source::Gromit | Source::Telly | Source::Lfg => 1,
        Source::Anki => 2,
        Source::Auto | Source::Toggl => 3,
    }
}

fn seconds_between(from: DateTime<Utc>, to: DateTime<Utc>) -> f64 {
    (to - from).num_milliseconds() as f64 / 1000.0
}

/// Rounds numbers so that they still add up to their rounded sum.
pub fn round_together<K>(parts: impl IntoIterator<Item = (K, f64)>) -> impl Iterator<Item = (K, i64)> {
    let (mut exact, mut given) = (0.0, 0);
    parts.into_iter().map(move |(key, part)| {
        exact += part;
        let rounded = exact.round() as i64 - given;
        given += rounded;
        (key, rounded)
    })
}

/// The offset of an entry from another place than the one the zones table says.
/// That table knows when the clocks change, which a fixed offset doesn't.
pub fn own_offset(calendar: &Calendar, entry: &Entry) -> Option<i32> {
    Some(entry.utc_offset_min).filter(|&offset| offset != calendar.offset_at(entry.start_at))
}

/// The days a stretch of an entry is in, with the part in each.
fn split_by_day(
    calendar: &Calendar,
    entry: &Entry,
    mut from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Vec<(NaiveDate, DateTime<Utc>, DateTime<Utc>)> {
    let offset = own_offset(calendar, entry);
    let mut parts = Vec::new();
    loop {
        let (day, next) = match offset {
            Some(offset) => {
                let day = day_at_offset(from, offset, calendar.rollover());
                (day, day_start_at_offset(day + Days::new(1), offset, calendar.rollover()))
            }
            None => {
                let day = calendar.day_of(from);
                (day, calendar.day_start(day + Days::new(1)))
            }
        };
        parts.push((day, from, next.min(to)));
        if next >= to {
            return parts;
        }
        from = next;
    }
}

/// Gives every moment to the entry with the surest source. Entries that are
/// equally sure share it. `entries` have to be in the order they start.
fn share_out(calendar: &Calendar, entries: &[Entry], now: DateTime<Utc>) -> Vec<Piece> {
    let ends: Vec<_> = entries.iter().map(|entry| entry.end_or(now)).collect();
    let mut cuts: Vec<_> = entries.iter().map(|entry| entry.start_at).chain(ends.iter().copied()).collect();
    cuts.sort_unstable();
    cuts.dedup();

    let mut pieces = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    let mut next = 0;
    for cut in cuts.windows(2) {
        let (from, to) = (cut[0], cut[1]);
        while entries.get(next).is_some_and(|entry| entry.start_at <= from) {
            open.push(next);
            next += 1;
        }
        open.retain(|&index| ends[index] > from);
        let Some(surest) = open.iter().map(|&index| rank(entries[index].source)).min() else { continue };
        let sharing: Vec<_> =
            open.iter().copied().filter(|&index| rank(entries[index].source) == surest).collect();
        for &index in &sharing {
            let entry = &entries[index];
            // Time a source left out is spread evenly over the entry.
            let length = seconds_between(entry.start_at, ends[index]);
            let counted = entry.seconds.map_or(1.0, |seconds| (seconds / length).min(1.0));
            for (day, from, to) in split_by_day(calendar, entry, from, to) {
                let seconds = seconds_between(from, to) * counted / sharing.len() as f64;
                pieces.push(Piece { entry: index, day, from, to, seconds });
            }
        }
    }
    pieces
}

impl Log {
    pub fn read(conn: &Connection, now: DateTime<Utc>) -> anyhow::Result<Self> {
        Self::of(conn, Facts::read(conn)?, now)
    }

    /// The log as it would be if the running timer had never been started.
    pub fn read_without_timer(conn: &Connection, now: DateTime<Utc>) -> anyhow::Result<Self> {
        let mut facts = Facts::read(conn)?;
        facts.entries.retain(|entry| entry.end_at.is_some());
        Self::of(conn, facts, now)
    }

    fn of(conn: &Connection, mut facts: Facts, now: DateTime<Utc>) -> anyhow::Result<Self> {
        let old_notes = telly::leave_out_old_notes(conn, &mut facts.entries)?;
        let filed = Notes::read(conn)?.file(&mut facts.entries);
        Ok(Self { filed, old_notes, ..Self::new(facts, now) })
    }

    /// Whether an entry was only a card on a note they had already. It adds
    /// nothing to its day, and is no part of it.
    pub fn is_old_note(&self, entry: &Entry) -> bool {
        self.old_notes.contains(&entry.id)
    }

    /// The activity an entry came with. It counts for `activity_id`.
    pub fn sent_as<'a>(&'a self, entry: &'a Entry) -> &'a str {
        self.filed.sent.get(&entry.id).unwrap_or(&entry.activity_id)
    }

    /// The name of the title an entry is a part of.
    pub fn title_of<'a>(&'a self, entry: &'a Entry) -> &'a str {
        self.filed.titles.get(&entry.id).unwrap_or(&entry.title)
    }

    /// Adds everything up. Needs no database.
    pub fn new(facts: Facts, now: DateTime<Utc>) -> Self {
        let Facts { calendar, goals, mut entries, day_chars, cards, rest } = facts;
        entries.sort_by_key(|entry| entry.start_at);
        let pieces = share_out(&calendar, &entries, now);
        let mut days: BTreeMap<NaiveDate, Day> = BTreeMap::new();

        let mut time: BTreeMap<NaiveDate, BTreeMap<&str, f64>> = BTreeMap::new();
        for piece in pieces.iter().filter(|piece| piece.seconds > 0.0) {
            let entry = &entries[piece.entry];
            *time.entry(piece.day).or_default().entry(&entry.activity_id).or_default() += piece.seconds;
            days.entry(piece.day).or_default().sources.insert(entry.source.as_str().to_owned());
        }
        for (day, activities) in time {
            let day = days.entry(day).or_default();
            for (activity, seconds) in round_together(activities) {
                day.seconds += seconds;
                day.activities.insert(activity.to_owned(), seconds);
            }
        }

        // Characters and cards belong to the days an entry is in, by its
        // minutes there.
        let mut amounts = Vec::new();
        let read = |entry: &Entry| entry.chars > 0 || entry.cards_mined > 0;
        for (index, entry) in entries.iter().enumerate().filter(|(_, entry)| read(entry)) {
            let end = entry.end_or(now);
            let length = seconds_between(entry.start_at, end);
            let shares: Vec<_> = split_by_day(&calendar, entry, entry.start_at, end)
                .into_iter()
                .map(|(day, from, to)| {
                    ((day, from, to), if length > 0.0 { seconds_between(from, to) / length } else { 1.0 })
                })
                .collect();
            let of = |total: i64| {
                round_together(
                    shares.iter().map(move |(part, share)| ((*part, *share), total as f64 * share)),
                )
            };
            let took = entry.seconds.unwrap_or(length).min(length);
            for ((((day, from, to), share), characters), (_, cards)) in
                of(entry.chars).zip(of(entry.cards_mined))
            {
                let seconds = took * share;
                amounts.push(Amount { entry: index, day, from, to, seconds, characters, cards_mined: cards });
                let day = days.entry(day).or_default();
                day.characters += characters;
                day.cards_mined += cards;
                day.sources.insert(entry.source.as_str().to_owned());
            }
        }
        for (day, source, characters) in day_chars {
            let day = days.entry(day).or_default();
            day.characters += characters;
            day.sources.insert(source);
        }
        for (day, cards) in cards {
            let day = days.entry(day).or_default();
            day.cards = cards;
            day.sources.insert(Source::Anki.as_str().to_owned());
        }

        let today = calendar.day_of(now);
        Self {
            today,
            goals,
            rest,
            calendar,
            now,
            entries,
            filed: Filed::default(),
            old_notes: HashSet::new(),
            pieces,
            amounts,
            days,
        }
    }

    pub fn day(&self, day: NaiveDate) -> Day {
        self.days.get(&day).cloned().unwrap_or_default()
    }

    /// The time of a day by the hour it was in, counted from the start of the
    /// day, and by activity ID. It adds up to the seconds of the day.
    pub fn hours(&self, day: NaiveDate) -> BTreeMap<i64, BTreeMap<String, i64>> {
        let start = self.calendar.day_start(day);
        let mut exact: BTreeMap<(i64, &str), f64> = BTreeMap::new();
        for piece in self.pieces.iter().filter(|piece| piece.day == day && piece.seconds > 0.0) {
            let activity = self.entries[piece.entry].activity_id.as_str();
            let length = seconds_between(piece.from, piece.to);
            let mut from = piece.from;
            while from < piece.to {
                // Time from another country can lie outside the day here.
                let hour = (from - start).num_milliseconds().div_euclid(3_600_000);
                let to = (start + Duration::hours(hour + 1)).min(piece.to);
                let share = seconds_between(from, to) / length;
                *exact.entry((hour.max(0), activity)).or_default() += piece.seconds * share;
                from = to;
            }
        }
        let mut hours: BTreeMap<i64, BTreeMap<String, i64>> = BTreeMap::new();
        for ((hour, activity), seconds) in round_together(exact).filter(|(_, seconds)| *seconds > 0) {
            hours.entry(hour).or_default().insert(activity.to_owned(), seconds);
        }
        hours
    }

    /// Every day with anything on it.
    pub fn days(&self) -> &BTreeMap<NaiveDate, Day> {
        &self.days
    }

    /// All of the time that counts, in order. It adds up to that of the days.
    pub fn parts(&self) -> impl Iterator<Item = Part> {
        self.pieces.iter().filter(|piece| piece.seconds > 0.0).map(|piece| Part {
            day: piece.day,
            from: piece.from,
            to: piece.to,
            seconds: piece.seconds,
            offset_min: own_offset(&self.calendar, &self.entries[piece.entry]),
        })
    }

    /// Every entry with characters, on each day it is in.
    pub fn amounts(&self) -> impl Iterator<Item = Characters<'_>> {
        self.amounts.iter().filter(|amount| amount.characters > 0).map(|amount| Characters {
            entry: &self.entries[amount.entry],
            day: amount.day,
            from: amount.from,
            to: amount.to,
            seconds: amount.seconds,
            characters: amount.characters,
        })
    }

    /// Every entry that counts, in the order they start.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// What the entries add to each day. An entry can be in there several
    /// times for one day, and one that adds nothing isn't in there.
    pub fn shares(&self) -> impl Iterator<Item = Share<'_>> {
        let time = self.pieces.iter().filter(|piece| piece.seconds > 0.0).map(|piece| Share {
            entry: &self.entries[piece.entry],
            day: piece.day,
            seconds: piece.seconds,
            characters: 0,
            cards_mined: 0,
        });
        time.chain(self.amounts.iter().map(|amount| Share {
            entry: &self.entries[amount.entry],
            day: amount.day,
            seconds: 0.0,
            characters: amount.characters,
            cards_mined: amount.cards_mined,
        }))
    }

    /// The seconds each entry adds to the log, by its ID. Those that add none
    /// aren't in there.
    pub fn counted(&self) -> HashMap<&str, f64> {
        let mut counted = HashMap::new();
        for piece in &self.pieces {
            *counted.entry(self.entries[piece.entry].id.as_str()).or_default() += piece.seconds;
        }
        counted
    }

    /// The day an entry began.
    pub fn day_of(&self, entry: &Entry) -> NaiveDate {
        split_by_day(&self.calendar, entry, entry.start_at, entry.start_at)[0].0
    }

    /// The first day with anything on it.
    pub fn first_day(&self) -> Option<NaiveDate> {
        self.days.keys().next().copied()
    }

    /// The timer that is running.
    pub fn timer(&self) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.end_at.is_none())
    }

    /// The entries of a day, with the seconds each one adds to it.
    pub fn entries_on(&self, day: NaiveDate) -> Vec<(&Entry, i64)> {
        let mut found: BTreeMap<usize, f64> = BTreeMap::new();
        for piece in self.pieces.iter().filter(|piece| piece.day == day) {
            *found.entry(piece.entry).or_default() += piece.seconds;
        }
        // One that adds no time, because a surer one covers it, is still
        // something they did that day.
        for (index, entry) in self.entries.iter().enumerate().filter(|(_, entry)| !self.is_old_note(entry)) {
            let within = split_by_day(&self.calendar, entry, entry.start_at, entry.end_or(self.now));
            if within.iter().any(|part| part.0 == day) {
                found.entry(index).or_default();
            }
        }
        round_together(found).map(|(index, seconds)| (&self.entries[index], seconds)).collect()
    }

    /// The target of a goal on a day. No activity means all Japanese.
    pub fn target(&self, kind: GoalKind, activity_id: Option<&str>, day: NaiveDate) -> Option<i64> {
        self.goals
            .iter()
            .find(|goal| {
                goal.kind == kind && goal.activity_id.as_deref() == activity_id && goal.applies_on(day)
            })
            .map(|goal| goal.target)
    }

    /// Whether a day reached the daily goal. Without one, a minute is enough.
    pub fn reached(&self, day: NaiveDate) -> bool {
        let minutes = self.target(GoalKind::DailyMinutes, None, day).unwrap_or(1);
        self.days.get(&day).is_some_and(|total| total.seconds >= minutes * 60)
    }

    /// Whether they chose to rest on a day. What they do then still counts.
    pub fn is_rest(&self, day: NaiveDate) -> bool {
        self.rest.contains(&day)
    }

    /// The rest days of a span, both ends included.
    pub fn rest_days(&self, from: NaiveDate, to: NaiveDate) -> i64 {
        if from > to { 0 } else { self.rest.range(from..=to).count() as i64 }
    }

    /// A streak after one more day. A rest day neither ends it nor adds to it,
    /// unless it reached the goal.
    pub fn streak_after(&self, day: NaiveDate, streak: i64) -> i64 {
        match self.reached(day) {
            true => streak + 1,
            false if self.is_rest(day) => streak,
            false => 0,
        }
    }

    /// When a day got to this many minutes.
    pub fn reached_at(&self, day: NaiveDate, minutes: i64) -> Option<DateTime<Utc>> {
        self.moment_with(day, minutes * 60)
    }

    /// When a day got to this many seconds.
    pub fn moment_with(&self, day: NaiveDate, seconds: i64) -> Option<DateTime<Utc>> {
        if self.days.get(&day)?.seconds < seconds {
            return None;
        }
        let pieces: Vec<_> = self.pieces.iter().filter(|piece| piece.day == day).collect();
        let mut before = pieces.iter().map(|piece| piece.from).min()?;
        let mut after = pieces.iter().map(|piece| piece.to).max()?;
        while after - before > Duration::milliseconds(1) {
            let middle = before + (after - before) / 2;
            let enough = seconds_until(pieces.iter().copied(), middle) >= seconds as f64 - 0.01;
            if enough { after = middle } else { before = middle }
        }
        Some(after.round_subsecs(0))
    }

    /// The end of the last entry on a day. If nothing on it has a time, the
    /// end of the day, or now.
    pub fn last_moment(&self, day: NaiveDate) -> DateTime<Utc> {
        let last = self.pieces.iter().filter(|piece| piece.day == day).map(|piece| piece.to).max();
        let end = self.calendar.day_start(day + Days::new(1)) - Duration::seconds(1);
        last.unwrap_or(end).min(self.now)
    }

    /// The seconds of each week with time in it, by its Monday.
    fn weeks(&self) -> BTreeMap<NaiveDate, i64> {
        let mut weeks = BTreeMap::new();
        for (&day, total) in self.days.range(..=self.today).filter(|(_, total)| total.seconds > 0) {
            *weeks.entry(week_start(day)).or_default() += total.seconds;
        }
        weeks
    }

    /// The week with the most time, this one included. The first one, if there
    /// are several.
    pub fn best_week(&self) -> Option<(NaiveDate, i64)> {
        most(self.weeks())
    }

    /// The best of the weeks before one. `None` until there has been a whole
    /// week, from Monday to Sunday: two hours on a first Sunday are no record.
    pub fn best_week_before(&self, monday: NaiveDate) -> Option<(NaiveDate, i64)> {
        if self.first_day()? > monday - Days::new(7) {
            return None;
        }
        most(self.weeks().into_iter().filter(|(week, _)| *week < monday))
    }

    pub fn streak(&self) -> Streak {
        let rest_today = self.is_rest(self.today);
        let Some(first) = self.first_day() else { return Streak { rest_today, ..Streak::default() } };
        let yesterday = self.today - Days::new(1);
        let includes_today = self.reached(self.today);
        let mut streak = Streak { includes_today, rest_today, ..Streak::default() };
        // Today joins once it is reached, and breaks nothing before that.
        let last = if includes_today { self.today } else { yesterday };
        for day in first.iter_days().take_while(|day| *day <= last) {
            streak.days = self.streak_after(day, streak.days);
            streak.longest = streak.longest.max(streak.days);
        }
        streak.at_goal_last_30 = self.sum(self.today - Days::new(29), self.today).days_at_goal;
        streak
    }

    /// Both ends included. A day to come isn't counted, and neither is a rest
    /// day that didn't reach the goal.
    pub fn goal_days(&self, from: NaiveDate, to: NaiveDate) -> GoalDays {
        let mut days = GoalDays::default();
        for day in from.iter_days().take_while(|day| *day <= to.min(self.today)) {
            let reached = self.reached(day);
            if self.target(GoalKind::DailyMinutes, None, day).is_some() && (reached || !self.is_rest(day)) {
                days.set += 1;
                days.reached += i64::from(reached);
            }
        }
        days
    }

    /// Several days together, both ends included.
    pub fn sum(&self, from: NaiveDate, to: NaiveDate) -> Sum {
        let mut sum = Sum::default();
        if from > to {
            return sum;
        }
        for (&day, total) in self.days.range(from..=to) {
            sum.seconds += total.seconds;
            sum.characters += total.characters;
            sum.cards += total.cards;
            sum.cards_mined += total.cards_mined;
            sum.days_with_time += i64::from(total.seconds > 0);
            sum.days_at_goal += i64::from(self.reached(day));
            for (activity, seconds) in &total.activities {
                *sum.activities.entry(activity.clone()).or_default() += seconds;
            }
            if total.seconds > sum.best.map_or(0, |(_, most)| most) {
                sum.best = Some((day, total.seconds));
            }
        }
        sum
    }

    /// What the time and the characters of these days went into, the most time
    /// first. The seconds add up to those of [`Self::sum`]. Characters that have
    /// no entry, such as subtitles from Tidepool, have no title either. A title
    /// of which there were only cards isn't in here.
    pub fn titles(&self, from: NaiveDate, to: NaiveDate) -> Vec<Title> {
        self.titles_and(from, to, false)
    }

    /// The same with those too, for a search.
    pub fn titles_and_cards(&self, from: NaiveDate, to: NaiveDate) -> Vec<Title> {
        self.titles_and(from, to, true)
    }

    fn titles_and(&self, from: NaiveDate, to: NaiveDate, only_cards: bool) -> Vec<Title> {
        #[derive(Default)]
        struct Parts {
            seconds: f64,
            characters: i64,
            cards_mined: i64,
            last_day: NaiveDate,
        }
        let mut found: BTreeMap<(&str, &str), Parts> = BTreeMap::new();
        let mut add = |entry: usize, day: NaiveDate, seconds, characters, cards_mined| {
            if !(from..=to).contains(&day) {
                return;
            }
            let entry = &self.entries[entry];
            let parts = found.entry((&entry.activity_id, self.title_of(entry))).or_default();
            parts.seconds += seconds;
            parts.characters += characters;
            parts.cards_mined += cards_mined;
            parts.last_day = parts.last_day.max(day);
        };
        for piece in self.pieces.iter().filter(|piece| piece.seconds > 0.0) {
            add(piece.entry, piece.day, piece.seconds, 0, 0);
        }
        for amount in &self.amounts {
            add(amount.entry, amount.day, 0.0, amount.characters, amount.cards_mined);
        }
        if only_cards {
            for (index, entry) in self.entries.iter().enumerate().filter(|(_, entry)| self.is_old_note(entry))
            {
                add(index, self.day_of(entry), 0.0, 0, 0);
            }
        } else {
            found.retain(|_, parts| parts.seconds > 0.0 || parts.characters > 0);
        }
        let seconds: Vec<_> = round_together(found.values().map(|parts| ((), parts.seconds)))
            .map(|(_, seconds)| seconds)
            .collect();
        let mut titles: Vec<_> = found
            .into_iter()
            .zip(seconds)
            .map(|(((activity_id, title), parts), seconds)| Title {
                activity_id: activity_id.to_owned(),
                title: title.to_owned(),
                seconds,
                characters: parts.characters,
                cards_mined: parts.cards_mined,
                last_day: parts.last_day,
            })
            .collect();
        titles.sort_by_key(|title| Reverse((title.seconds, title.characters)));
        titles
    }

    /// The seconds an earlier period (`from` to `to`) had when it was as old
    /// as the one that started on `started` is now.
    pub fn seconds_at_same_point(&self, from: NaiveDate, to: NaiveDate, started: NaiveDate) -> i64 {
        let day = from + (self.today - started);
        if day > to {
            return self.sum(from, to).seconds;
        }
        let since_start = self.now - self.calendar.day_start(self.today);
        let point = self.calendar.day_start(day) + since_start;
        let pieces = self.pieces.iter().filter(|piece| piece.day == day);
        self.sum(from, day - Days::new(1)).seconds + seconds_until(pieces, point).round() as i64
    }
}

/// The week with the most seconds. The first one, if there are several.
fn most(weeks: impl IntoIterator<Item = (NaiveDate, i64)>) -> Option<(NaiveDate, i64)> {
    weeks.into_iter().max_by_key(|&(monday, seconds)| (seconds, Reverse(monday)))
}

/// How much of the pieces lies before a moment.
fn seconds_until<'a>(pieces: impl Iterator<Item = &'a Piece>, at: DateTime<Utc>) -> f64 {
    pieces
        .filter(|piece| piece.from < at)
        .map(|piece| {
            let share = seconds_between(piece.from, at) / seconds_between(piece.from, piece.to);
            piece.seconds * share.min(1.0)
        })
        .sum()
}
