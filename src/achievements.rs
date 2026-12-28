//! Achievements: what there is to earn, when each was reached, and keeping
//! them (docs/GOALS.md).
//!
//! [`GROUPS`] is the table of all of them. For another one, add a line there:
//! the page, the API and the bots have it then. [`look`] works out from the
//! whole log when each was reached, and [`update`] notes the new ones.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

use chrono::{DateTime, Datelike, Days, Duration, NaiveDate, Timelike, Utc};
use rusqlite::{Connection, params};

use crate::days::week_start;
use crate::error::{Error, Result};
use crate::facts::Known;
use crate::ingest::amount;
use crate::kept::Store;
use crate::model::{Activity, Entry, GoalKind, utc_text};
use crate::titles::{self, Notes, Title};
use crate::totals::Log;
use crate::{db, kanji, milestones};

/// What an activity is to an achievement. They can rename activities, so they
/// are found by their built-in key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Anki,
    Novels,
    Reading,
    Watching,
    Listening,
    /// Games that aren't visual novels. This one has no built-in key.
    Games,
}

impl Kind {
    fn is(self, activity: &Activity) -> bool {
        let builtin = match self {
            Self::Games => return titles::is_games(activity),
            Self::Anki => "anki",
            Self::Novels => "visual_novels",
            Self::Reading => "reading",
            Self::Watching => "watching",
            Self::Listening => "listening",
        };
        activity.builtin.as_deref() == Some(builtin)
    }
}

/// What an achievement counts. Each is the number that Charts, Goals or the
/// shelf shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Measure {
    Hours,
    HoursOf(Kind),
    Characters,
    /// Different words met in what they read.
    Words,
    /// Jōyō kanji they know.
    Kanji,
    /// Cards reviewed: the cards of all days added up.
    Cards,
    KnownCards,
    Streak,
    /// Days with time.
    Days,
    /// The same within one calendar year.
    DaysOfYear,
    /// Hours in one title.
    HoursInTitle,
    FirstTitle(Kind),
    FinishedTitle(Kind),
    /// Hours in one day.
    LongestDay,
    /// Different activities with a minute or more in one day.
    KindsInDay,
    /// Something that began between 4 and 6 in the morning.
    EarlyMorning,
    /// Time again after so many days without any.
    AfterBreak,
    /// A title again after so many days without it.
    TitleAgain,
    /// Time on a day of the calendar: the month and the day.
    On(u32, u32),
    /// Seasons with time within one calendar year.
    SeasonsOfYear,
    /// Time on the day of the year they began on.
    Anniversary,
    /// Cards made from what they read or watched.
    CardsMade,
    /// Days with one kind of activity.
    DaysOf(Kind),
    /// Titles with so many hours or more.
    TitlesWithHours(i64),
    /// Different titles with a minute or more in one day.
    TitlesInDay,
    /// Days in a row with one title.
    TitleInARow,
    /// Titles that were finished.
    FinishedTitles,
    /// A title that was finished within a week of its first day.
    FinishedInAWeek,
    /// A title that was finished a year or more after its first day.
    FinishedAfterAYear,
    /// A visual novel or a book between midnight and 4 in the morning.
    AfterMidnight,
    /// Days of one week with something between 12 and 1.
    Lunches,
    /// A day that ended on its goal, to the minute.
    OnTheGoal,
    /// 111, 222 or 333 cards in one day.
    SameDigits,
}

impl Measure {
    /// How much of what is counted makes one: hours are counted in seconds.
    fn unit(self) -> i64 {
        match self {
            Self::Hours | Self::HoursOf(_) | Self::HoursInTitle | Self::LongestDay => 3600,
            _ => 1,
        }
    }

    /// Whether it only ever grows, so that “nearest” means something. A streak
    /// or a year begins again, and nobody is reminded of that.
    fn adds_up(self) -> bool {
        matches!(
            self,
            Self::Hours
                | Self::HoursOf(_)
                | Self::Characters
                | Self::Words
                | Self::Cards
                | Self::Days
                | Self::CardsMade
                | Self::DaysOf(_)
                | Self::TitlesWithHours(_)
        )
    }

    /// Whether it is there to earn before the log has anything of it. Any log
    /// can have a day or an hour, and any title can be finished.
    fn is_open(self, log: &Log, titles: &[&Title]) -> bool {
        match self {
            Self::EarlyMorning | Self::On(..) | Self::Lunches => log.first_day().is_some(),
            Self::FinishedTitles | Self::FinishedInAWeek | Self::FinishedAfterAYear => !titles.is_empty(),
            _ => false,
        }
    }
}

/// One line of the table.
#[derive(Debug, PartialEq)]
pub struct Achievement {
    /// Stays the same for good: it is how an earned one is found again. One
    /// that is a milestone as well has the key of that.
    pub key: &'static str,
    pub name: &'static str,
    /// What it takes, if the name doesn't say it.
    pub what: Option<&'static str>,
    /// Which drawing it has (`src/web/badges.js`).
    pub badge: &'static str,
    /// The few signs on the badge.
    pub label: &'static str,
    /// Nobody hears of it before it is earned.
    pub secret: bool,
    measure: Measure,
    target: i64,
}

/// `name` says what it takes.
const fn count(
    key: &'static str,
    name: &'static str,
    (badge, label): (&'static str, &'static str),
    measure: Measure,
    target: i64,
) -> Achievement {
    Achievement { key, name, what: None, badge, label, secret: false, measure, target }
}

/// One with a name of its own.
const fn named(
    key: &'static str,
    name: &'static str,
    what: &'static str,
    badge: &'static str,
    measure: Measure,
    target: i64,
) -> Achievement {
    Achievement { key, name, what: Some(what), badge, label: "", secret: false, measure, target }
}

const fn secret(achievement: Achievement) -> Achievement {
    Achievement { secret: true, ..achievement }
}

impl Achievement {
    /// Which step of its kind it is: 1 for the lowest. One with a drawing of
    /// its own is no step of the others, whatever it counts.
    pub fn step(&self) -> usize {
        let of_its_kind = |other: &&Achievement| other.measure == self.measure && other.badge == self.badge;
        1 + every().filter(of_its_kind).filter(|other| other.target < self.target).count()
    }
}

pub struct Group {
    pub key: &'static str,
    pub name: &'static str,
    pub all: &'static [Achievement],
}

/// All of the table, in its order.
fn every() -> impl Iterator<Item = &'static Achievement> {
    GROUPS.iter().flat_map(|group| group.all)
}

use Kind::{Anki, Games, Listening, Novels, Reading, Watching};
use Measure as M;

/// This one counts what they said is finished, so it isn't about one title.
const SEVEN: &str = "finished:seven";

/// Everything there is to earn.
#[rustfmt::skip]
pub static GROUPS: &[Group] = &[
    Group { key: "hours", name: "All Japanese", all: &[
        count("hours:100", "100 hours of Japanese", ("road", "100"), M::Hours, 100),
        count("hours:500", "500 hours of Japanese", ("road", "500"), M::Hours, 500),
        count("hours:1000", "1,000 hours of Japanese", ("road", "1,000"), M::Hours, 1_000),
        count("hours:2000", "2,000 hours of Japanese", ("road", "2,000"), M::Hours, 2_000),
        count("hours:3000", "3,000 hours of Japanese", ("road", "3,000"), M::Hours, 3_000),
        count("hours:4000", "4,000 hours of Japanese", ("road", "4,000"), M::Hours, 4_000),
        count("hours:5000", "5,000 hours of Japanese", ("road", "5,000"), M::Hours, 5_000),
    ] },
    Group { key: "kinds", name: "Time by Activity", all: &[
        count("visual_novels:100", "100 hours of visual novels", ("visual_novels", "100 h"), M::HoursOf(Novels), 100),
        count("visual_novels:1000", "1,000 hours of visual novels", ("visual_novels", "1,000 h"), M::HoursOf(Novels), 1_000),
        count("reading:100", "100 hours of reading", ("reading", "100 h"), M::HoursOf(Reading), 100),
        count("reading:500", "500 hours of reading", ("reading", "500 h"), M::HoursOf(Reading), 500),
        count("watching:100", "100 hours of watching", ("watching", "100 h"), M::HoursOf(Watching), 100),
        count("watching:1000", "1,000 hours of watching", ("watching", "1,000 h"), M::HoursOf(Watching), 1_000),
        count("anki:100", "100 hours of Anki", ("anki", "100 h"), M::HoursOf(Anki), 100),
        count("anki:1000", "1,000 hours of Anki", ("anki", "1,000 h"), M::HoursOf(Anki), 1_000),
        count("listening:50", "50 hours of listening", ("listening", "50 h"), M::HoursOf(Listening), 50),
        count("listening:200", "200 hours of listening", ("listening", "200 h"), M::HoursOf(Listening), 200),
        count("games:50", "50 hours of games", ("games", "50 h"), M::HoursOf(Games), 50),
        count("games:200", "200 hours of games", ("games", "200 h"), M::HoursOf(Games), 200),
    ] },
    Group { key: "reading", name: "Characters, Words, and Kanji", all: &[
        count("characters:1000000", "1 million characters read", ("characters", "1 M"), M::Characters, 1_000_000),
        count("characters:5000000", "5 million characters read", ("characters", "5 M"), M::Characters, 5_000_000),
        count("words:1000", "1,000 different words met", ("words", "1,000"), M::Words, 1_000),
        count("words:10000", "10,000 different words met", ("words", "10,000"), M::Words, 10_000),
        count("kanji:500", "500 jōyō kanji known", ("kanji", "500"), M::Kanji, 500),
        count("kanji:1000", "1,000 jōyō kanji known", ("kanji", "1,000"), M::Kanji, 1_000),
        count("kanji:2136", "All 2,136 jōyō kanji known", ("kanji", "2,136"), M::Kanji, 2_136),
    ] },
    Group { key: "cards", name: "Anki", all: &[
        count("cards:50000", "50,000 cards reviewed", ("cards", "50,000"), M::Cards, 50_000),
        count("cards:100000", "100,000 cards reviewed", ("cards", "100,000"), M::Cards, 100_000),
        count("cards:250000", "250,000 cards reviewed", ("cards", "250,000"), M::Cards, 250_000),
        count("known:1000", "1,000 cards known", ("known", "1,000"), M::KnownCards, 1_000),
        count("known:5000", "5,000 cards known", ("known", "5,000"), M::KnownCards, 5_000),
        count("known:10000", "10,000 cards known", ("known", "10,000"), M::KnownCards, 10_000),
    ] },
    Group { key: "days", name: "Days", all: &[
        count("streak:30", "30 days in a row", ("streak", "30"), M::Streak, 30),
        count("streak:100", "100 days in a row", ("streak", "100"), M::Streak, 100),
        count("streak:365", "365 days in a row", ("streak", "365"), M::Streak, 365),
        count("days:500", "500 days with Japanese", ("days", "500"), M::Days, 500),
        count("days:1000", "1,000 days with Japanese", ("days", "1,000"), M::Days, 1_000),
        count("days:2000", "2,000 days with Japanese", ("days", "2,000"), M::Days, 2_000),
        count("year:300", "300 days with Japanese in one year", ("year", "300"), M::DaysOfYear, 300),
    ] },
    Group { key: "titles", name: "Titles", all: &[
        count("first:visual_novels", "First visual novel", ("visual_novels", "First"), M::FirstTitle(Novels), 1),
        count("first:reading", "First book", ("reading", "First"), M::FirstTitle(Reading), 1),
        count("first:watching", "First show", ("watching", "First"), M::FirstTitle(Watching), 1),
        count("first:games", "First game", ("games", "First"), M::FirstTitle(Games), 1),
        count("finished:visual_novels", "First visual novel finished", ("finished", "Novel"), M::FinishedTitle(Novels), 1),
        count("finished:reading", "First book finished", ("finished", "Book"), M::FinishedTitle(Reading), 1),
        count("finished:watching", "First show finished", ("finished", "Show"), M::FinishedTitle(Watching), 1),
        count("finished:games", "First game finished", ("finished", "Game"), M::FinishedTitle(Games), 1),
        count("title:100", "100 hours in one title", ("hourglass", "100 h"), M::HoursInTitle, 100),
    ] },
    // The summit is 3,776 m high and Tokyo Skytree 634 m. The Tōkaidō had 53 stations between Edo and Kyoto.
    Group { key: "japan", name: "Japan by Numbers", all: &[
        named("japan:fuji", "To the top of Fuji", "3,776 hours of Japanese, one for each metre of the mountain", "fuji", M::Hours, 3_776),
        named("japan:tower", "Up the tallest tower", "634 days with a visual novel, one for each metre of the tallest tower in Japan", "tower", M::DaysOf(Novels), 634),
        named("japan:prefectures", "All 47 prefectures", "47 titles with two hours or more, one for each prefecture", "map", M::TitlesWithHours(2), 47),
        named("japan:kyoto", "The road to Kyoto", "53 days in a row, one for each stop on the old road from Edo", "bridge", M::Streak, 53),
        named("japan:temples", "The 88 temples", "88 days of listening, one for each temple on the pilgrimage around Shikoku", "pagoda", M::DaysOf(Listening), 88),
        named("japan:cranes", "A thousand cranes", "1,000 cards made from what you read and watched", "crane", M::CardsMade, 1_000),
        // With a key like this, it goes with the others when “finished” was a slip.
        named(SEVEN, "The seven lucky gods", "Seven titles finished, one for each god on the treasure ship", "ship", M::FinishedTitles, 7),
    ] },
    Group { key: "year", name: "Through the Year", all: &[
        named("on:seasons", "Four seasons", "Japanese in spring, summer, autumn, and winter of one year", "leaf", M::SeasonsOfYear, 4),
        named("on:cat_day", "Cat Day", "Japanese on 22 February, when 2/22 sounds like nyan nyan nyan", "cat", M::On(2, 22), 1),
        named("on:star_festival", "Star festival", "Japanese on 7 July, when two stars meet across the Milky Way", "stars", M::On(7, 7), 1),
        secret(named("on:noodle_day", "Noodle Day", "Japanese on 11 November, when 11/11 looks like noodles", "noodles", M::On(11, 11), 1)),
        secret(named("on:leap_day", "Leap day", "Japanese on 29 February", "frog", M::On(2, 29), 1)),
    ] },
    Group { key: "moments", name: "Moments", all: &[
        named("moment:long_day", "The long day", "8 hours of Japanese in one day", "clock", M::LongestDay, 8),
        named("moment:early", "Before the birds", "Japanese between 4 and 6 in the morning", "sunrise", M::EarlyMorning, 1),
        named("moment:five_kinds", "Five petals", "Five activities in one day", "blossom", M::KindsInDay, 5),
        secret(named("moment:back", "Welcome back", "Japanese again after 30 days without", "home", M::AfterBreak, 30)),
        secret(named("moment:old_friend", "An old friend", "Back to a title after a year", "heart", M::TitleAgain, 365)),
        secret(named("moment:new_year", "First of the year", "Japanese on 1 January", "torii", M::On(1, 1), 1)),
        named("moment:lunch", "Lunch break", "Japanese between 12 and 1 at midday on five days of one week", "lunch", M::Lunches, 5),
        named("moment:hooked", "Can’t put it down", "The same title seven days in a row", "magnet", M::TitleInARow, 7),
        named("finished:week", "Cover to cover", "A title begun and finished within a week", "covers", M::FinishedInAWeek, 1),
        named("finished:year", "Good things take time", "A title finished a year or more after you began it", "snail", M::FinishedAfterAYear, 1),
        secret(named("moment:one_more_line", "Just one more line", "A visual novel or a book after midnight", "moon", M::AfterMidnight, 1)),
        secret(named("moment:hopping", "Channel hopping", "Four titles in one day", "four", M::TitlesInDay, 4)),
        secret(named("moment:exactly", "Exactly enough", "A day that ended on its goal, to the minute", "target", M::OnTheGoal, 1)),
        secret(named("moment:same_digits", "Three of a kind", "Exactly 111, 222, or 333 cards in one day", "dice", M::SameDigits, 1)),
        secret(named("moment:anniversary", "Still on the road", "Japanese on the anniversary of your first day", "signpost", M::Anniversary, 1)),
    ] },
];

/// The keys of all of them, as [`LOOKED_FOR`] has them.
pub fn keys() -> String {
    every().map(|achievement| achievement.key).collect::<Vec<_>>().join(" ")
}

/// Off hides all of it. A missing row means on.
const SETTING: &str = "achievements";
/// The day Michi first looked, or looked again after they switched them on.
/// What was reached before it is no news.
pub const SINCE: &str = "achievements_since";
/// The keys Michi looked for the last time. One that a new Michi brings can
/// have been reached yesterday, and is no news all the same: it wasn't there.
pub const LOOKED_FOR: &str = "achievements_looked_for";
/// Neither is what is older than this when Michi finds it, as with milestones.
const NEWS_DAYS: i64 = 7;
/// A day that has to be exactly so much is looked at once it has been over for
/// a day. A phone that sends its last hour in the morning would change it.
const SETTLED: Days = Days::new(2);
/// So many are “nearest”.
const NEAREST: usize = 3;

/// What achievements are worked out from.
pub struct Sources<'a> {
    pub log: &'a Log,
    pub activities: &'a [Activity],
    pub titles: &'a [Title],
    pub known: &'a Known,
}

/// How a number went: its value on the days on which it changed, oldest first,
/// and the title it was for.
#[derive(Default)]
struct Course {
    steps: Vec<(NaiveDate, i64, Option<String>)>,
    /// What it is today.
    now: i64,
}

impl Course {
    /// One that adds up day by day.
    fn sum(days: impl Iterator<Item = (NaiveDate, i64)>) -> Self {
        let mut now = 0;
        let steps = days.filter(|(_, more)| *more > 0).map(|(day, more)| {
            now += more;
            (day, now, None)
        });
        let steps = steps.collect();
        Self { steps, now }
    }

    /// One whose best day counts. Today it is as far as its best.
    fn best(days: impl Iterator<Item = (NaiveDate, i64)>) -> Self {
        let steps: Vec<_> =
            days.filter(|(_, value)| *value > 0).map(|(day, value)| (day, value, None)).collect();
        let now = steps.iter().map(|(_, value, _)| *value).max().unwrap_or(0);
        Self { steps, now }
    }

    /// The first of several titles that got there. Of two on the same day, the
    /// one they were at last, which comes first in the list of titles.
    fn of_titles(mut steps: Vec<(NaiveDate, i64, Option<String>)>) -> Self {
        steps.sort_by_key(|(day, value, _)| (*day, *value));
        let now = steps.iter().map(|(_, value, _)| *value).max().unwrap_or(0);
        Self { steps, now }
    }

    fn reached(&self, value: i64) -> Option<Reached> {
        let (day, _, title) = self.steps.iter().find(|step| step.1 >= value)?;
        Some(Reached { day: *day, title: title.clone() })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reached {
    pub day: NaiveDate,
    /// The ID of the title that earned it.
    pub title: Option<String>,
}

/// The seconds of each day that were between these hours on the clock, where
/// they were.
fn on_the_clock(log: &Log, hours: Range<u32>, wanted: impl Fn(&Entry) -> bool) -> BTreeMap<NaiveDate, f64> {
    let mut days = BTreeMap::new();
    for part in log.parts().filter(|part| part.day <= log.today && wanted(part.entry)) {
        // An entry knows how far ahead the clock was. Asking the time zone for
        // each of them would take longer than all the rest.
        let on_clock = log.calendar.clock_hours(part.from, part.to, Some(part.entry.utc_offset_min));
        for (_, share) in on_clock.filter(|(hour, _)| hours.contains(hour)) {
            *days.entry(part.day).or_default() += part.seconds * share;
        }
    }
    days
}

/// The titles that achievements are about: “Netflix” or “Manga” is time, but no
/// title.
fn real_titles<'t>(from: &Sources<'t>) -> Vec<&'t Title> {
    let is_one = |title: &&Title| title.listed && !from.known.is_general(title, from.activities);
    from.titles.iter().filter(is_one).collect()
}

/// `None` if there is nothing of the kind in the log: no words, no Anki.
fn course(
    conn: &Connection,
    from: &Sources,
    titles: &[&Title],
    measure: Measure,
) -> anyhow::Result<Option<Course>> {
    let &Sources { log, activities, .. } = from;
    let days = || log.days().iter().filter(|(day, _)| **day <= log.today).map(|(day, total)| (*day, total));
    let with_time = || days().filter(|(_, total)| total.seconds > 0).map(|(day, _)| day);
    let is_of =
        move |kind: Kind, id: &str| activities.iter().any(|activity| activity.id == id && kind.is(activity));
    let of_kind = |kind: Kind| titles.iter().filter(move |title| is_of(kind, &title.activity_id));
    let is_book = |id: &str| is_of(Novels, id) || is_of(Reading, id);
    let settled = || days().filter(|(day, _)| *day + SETTLED <= log.today);
    let course = match measure {
        M::Hours => Course::sum(days().map(|(day, total)| (day, total.seconds))),
        M::HoursOf(kind) => {
            let ids: Vec<_> =
                activities.iter().filter(|activity| kind.is(activity)).map(|activity| &activity.id).collect();
            let of = |total: &crate::totals::Day| ids.iter().filter_map(|id| total.activities.get(*id)).sum();
            Course::sum(days().map(|(day, total)| (day, of(total))))
        }
        M::Characters => Course::sum(days().map(|(day, total)| (day, total.characters))),
        M::Cards => Course::sum(days().map(|(day, total)| (day, total.cards))),
        M::Days => Course::sum(with_time().map(|day| (day, 1))),
        M::Words => {
            let first_days: Vec<(NaiveDate, i64)> = conn
                .prepare_cached(
                    "SELECT first, count(*) FROM (SELECT min(first_day) AS first FROM word_counts GROUP BY word)
                     GROUP BY first ORDER BY first",
                )?
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?;
            Course::sum(first_days.into_iter())
        }
        // These two can become fewer, so today isn't their best.
        M::Kanji => {
            let days = kanji::known_on(conn)?;
            let now = days.values().next_back().map_or(0, |(_, joyo)| *joyo);
            Course { now, ..Course::best(days.into_iter().map(|(day, (_, joyo))| (day, joyo))) }
        }
        M::KnownCards => {
            let days = db::known_cards(conn)?;
            let now = days.values().next_back().copied().unwrap_or(0);
            Course { now, ..Course::best(days.into_iter()) }
        }
        M::Streak => {
            let mut streak = 0;
            let first = log.first_day().unwrap_or(log.today);
            let all = first.iter_days().take_while(|day| *day <= log.today).map(|day| {
                streak = log.streak_after(day, streak);
                (day, streak)
            });
            Course { steps: Course::best(all).steps, now: log.streak().days }
        }
        M::DaysOfYear => {
            let mut years: BTreeMap<i32, i64> = BTreeMap::new();
            let all = with_time().map(|day| {
                let year = years.entry(day.year()).or_default();
                *year += 1;
                (day, *year)
            });
            let steps = Course::best(all).steps;
            Course { steps, now: years.get(&log.today.year()).copied().unwrap_or(0) }
        }
        M::LongestDay => Course::best(days().map(|(day, total)| (day, total.seconds))),
        M::KindsInDay => {
            Course::best(days().map(|(day, total)| {
                (day, total.activities.values().filter(|time| **time >= 60).count() as i64)
            }))
        }
        M::HoursInTitle => {
            let mut steps = Vec::new();
            for title in titles {
                let mut all = 0;
                for (day, had) in title.days.iter().filter(|(_, had)| had.seconds > 0) {
                    all += had.seconds;
                    steps.push((*day, all, Some(title.id.clone())));
                }
            }
            Course::of_titles(steps)
        }
        M::FirstTitle(kind) => Course::of_titles(
            of_kind(kind).map(|title| (title.first_day(), 1, Some(title.id.clone()))).collect(),
        ),
        M::FinishedTitle(kind) => Course::of_titles(
            of_kind(kind).filter_map(|title| Some((title.finished()?, 1, Some(title.id.clone())))).collect(),
        ),
        M::EarlyMorning => {
            let early = log.entries().iter().zip(log.began()).filter(|(entry, _)| {
                let clock = entry.start_at + Duration::minutes(entry.utc_offset_min.into());
                (4..6).contains(&clock.hour()) && entry.seconds.is_some_and(|seconds| seconds >= 60.0)
            });
            Course::best(early.map(|(_, day)| (*day, 1)))
        }
        M::AfterBreak => Course::best(breaks(with_time())),
        M::TitleAgain => {
            let mut steps = Vec::new();
            for title in titles {
                let again = breaks(title.days.keys().copied());
                steps.extend(again.map(|(day, without)| (day, without, Some(title.id.clone()))));
            }
            Course::of_titles(steps)
        }
        M::On(month, on) => Course::best(
            with_time().filter(|day| (day.month(), day.day()) == (month, on)).map(|day| (day, 1)),
        ),
        M::SeasonsOfYear => {
            let mut years: BTreeMap<i32, BTreeSet<u32>> = BTreeMap::new();
            let all = with_time().map(|day| {
                let seasons = years.entry(day.year()).or_default();
                // December to February is winter.
                seasons.insert(day.month() % 12 / 3);
                (day, seasons.len() as i64)
            });
            let steps = Course::best(all).steps;
            Course { steps, now: years.get(&log.today.year()).map_or(0, |seasons| seasons.len() as i64) }
        }
        M::Anniversary => {
            let first = with_time().next();
            let again = with_time().filter(|day| {
                first.is_some_and(|first| {
                    day.year() > first.year() && (day.month(), day.day()) == (first.month(), first.day())
                })
            });
            Course::best(again.map(|day| (day, 1)))
        }
        M::CardsMade => Course::sum(days().map(|(day, total)| (day, total.cards_mined))),
        M::DaysOf(kind) => {
            let ids: Vec<_> =
                activities.iter().filter(|activity| kind.is(activity)).map(|activity| &activity.id).collect();
            let had = days().filter(|(_, total)| ids.iter().any(|id| total.activities.get(*id) > Some(&0)));
            Course::sum(had.map(|(day, _)| (day, 1)))
        }
        M::TitlesWithHours(hours) => {
            let mut reached: Vec<_> = titles
                .iter()
                .filter_map(|title| {
                    let mut all = 0;
                    let mut days = title.days.iter();
                    days.find(|(_, had)| {
                        all += had.seconds;
                        all >= hours * 3600
                    })
                })
                .map(|(day, _)| (*day, 1))
                .collect();
            reached.sort_unstable();
            Course::sum(reached.into_iter())
        }
        M::TitlesInDay => {
            let mut found: BTreeMap<NaiveDate, i64> = BTreeMap::new();
            for (day, _) in titles.iter().flat_map(|title| &title.days).filter(|(_, had)| had.seconds >= 60) {
                *found.entry(*day).or_default() += 1;
            }
            Course::best(found.into_iter())
        }
        M::TitleInARow => {
            let mut steps = Vec::new();
            for title in titles {
                let (mut last, mut row, mut most) = (None, 0, 0);
                for (&day, _) in title.days.iter().filter(|(_, had)| had.seconds > 0) {
                    let goes_on = last.replace(day).is_some_and(|before| before + Days::new(1) == day);
                    row = if goes_on { row + 1 } else { 1 };
                    if row > most {
                        most = row;
                        steps.push((day, row, Some(title.id.clone())));
                    }
                }
            }
            Course::of_titles(steps)
        }
        M::FinishedTitles => {
            let mut finished: Vec<_> = titles.iter().filter_map(|title| title.finished()).collect();
            finished.sort_unstable();
            Course::sum(finished.into_iter().map(|day| (day, 1)))
        }
        M::FinishedInAWeek | M::FinishedAfterAYear => {
            let wanted = if measure == M::FinishedInAWeek { 0..=7 } else { 365..=i64::MAX };
            let found = titles.iter().filter_map(|title| {
                let (first, _) = title.days.iter().find(|(_, had)| had.has_any())?;
                let finished = title.finished()?;
                let took = (finished - *first).num_days();
                wanted.contains(&took).then(|| (finished, 1, Some(title.id.clone())))
            });
            Course::of_titles(found.collect())
        }
        M::AfterMidnight => {
            let late = on_the_clock(log, 0..4, |entry| is_book(&entry.activity_id));
            Course::best(late.into_iter().filter(|(_, seconds)| *seconds >= 60.0).map(|(day, _)| (day, 1)))
        }
        M::Lunches => {
            let mut weeks: BTreeMap<NaiveDate, i64> = BTreeMap::new();
            let days = on_the_clock(log, 12..13, |_| true);
            Course::best(days.into_iter().filter(|(_, seconds)| *seconds >= 60.0).map(|(day, _)| {
                let week = weeks.entry(week_start(day)).or_default();
                *week += 1;
                (day, *week)
            }))
        }
        M::OnTheGoal => {
            let exact = settled().filter(|(day, total)| {
                let goal = log.target(GoalKind::DailyMinutes, None, *day);
                goal.is_some_and(|minutes| total.seconds / 60 == minutes)
            });
            Course::best(exact.map(|(day, _)| (day, 1)))
        }
        M::SameDigits => Course::best(
            settled().filter(|(_, total)| [111, 222, 333].contains(&total.cards)).map(|(day, _)| (day, 1)),
        ),
    };
    let is_there = !course.steps.is_empty() || measure.is_open(log, titles);
    Ok(is_there.then_some(course))
}

/// Each day after the first, with the days without anything before it.
fn breaks(days: impl Iterator<Item = NaiveDate>) -> impl Iterator<Item = (NaiveDate, i64)> {
    let mut last = None;
    days.filter_map(move |day| {
        let before: NaiveDate = last.replace(day)?;
        Some((day, (day - before).num_days() - 1))
    })
}

/// How far one is that isn't earned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    pub done: i64,
    pub target: i64,
    /// “2,140 of 3,000 hours”.
    pub text: String,
}

/// An achievement and what the log says about it.
#[derive(PartialEq)]
pub struct Standing {
    pub achievement: &'static Achievement,
    /// When the log says that it was reached.
    pub reached: Option<Reached>,
    /// `None` if it can't be told by a number.
    pub progress: Option<Progress>,
    /// The part of the way there is, for the nearest ones.
    share: f64,
}

/// Every achievement that the log has something for.
pub fn look(conn: &Connection, from: &Sources) -> anyhow::Result<Vec<Standing>> {
    let titles = real_titles(from);
    let mut courses: HashMap<Measure, Option<Course>> = HashMap::new();
    let mut found = Vec::new();
    for achievement in every() {
        let measure = achievement.measure;
        let course = match courses.entry(measure) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::hash_map::Entry::Vacant(entry) => {
                entry.insert(course(conn, from, &titles, measure)?)
            }
        };
        let Some(course) = course else { continue };
        let target = achievement.target * measure.unit();
        found.push(Standing {
            achievement,
            reached: course.reached(target),
            // With a timer that is still running, it can be there already.
            progress: progress(
                from.log,
                measure,
                (course.now / measure.unit()).min(achievement.target),
                achievement.target,
            ),
            share: course.now as f64 / target as f64,
        });
    }
    Ok(found)
}

fn progress(log: &Log, measure: Measure, done: i64, target: i64) -> Option<Progress> {
    let (one, more) = match measure {
        M::Hours | M::HoursOf(_) | M::HoursInTitle | M::LongestDay => ("hour", "hours"),
        M::Characters => ("character", "characters"),
        M::Words => ("word", "words"),
        M::Kanji => ("kanji", "kanji"),
        M::Cards | M::KnownCards | M::CardsMade => ("card", "cards"),
        M::Streak | M::Days | M::DaysOf(_) | M::TitleInARow | M::Lunches => ("day", "days"),
        M::DaysOfYear => ("day this year", "days this year"),
        M::SeasonsOfYear => ("season this year", "seasons this year"),
        M::KindsInDay => ("activity", "activities"),
        M::TitlesWithHours(_) | M::TitlesInDay | M::FinishedTitles => ("title", "titles"),
        M::FirstTitle(_) | M::FinishedTitle(_) | M::EarlyMorning => return None,
        M::AfterBreak | M::TitleAgain | M::On(..) | M::Anniversary => return None,
        M::FinishedInAWeek | M::FinishedAfterAYear | M::AfterMidnight | M::OnTheGoal | M::SameDigits => {
            return None;
        }
    };
    let mut text = format!("{} of {}", crate::progress::grouped(done), amount(target, one, more));
    if measure == M::Streak {
        let longest = log.streak().longest;
        if longest > done {
            text = format!("{text}. The longest so far: {}", crate::progress::grouped(longest));
        }
    }
    Some(Progress { done, target, text })
}

/// The few that are nearest, the nearest first.
pub fn nearest<'s>(standings: &'s [Standing], earned: &[Earned]) -> Vec<&'s Standing> {
    let mut open: Vec<_> = standings
        .iter()
        .filter(|standing| {
            let is_open = earned.iter().all(|earned| earned.key != standing.achievement.key);
            is_open && standing.achievement.measure.adds_up() && !standing.achievement.secret
        })
        .collect();
    open.sort_by(|a, b| b.share.total_cmp(&a.share));
    open.truncate(NEAREST);
    open
}

/// One that is in the database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Earned {
    pub key: String,
    pub day: NaiveDate,
    /// The ID of the title that earned it.
    pub title: Option<String>,
    /// Whether a page has shown it, or it was no news when Michi found it.
    pub seen: bool,
}

impl Earned {
    /// `None` if a later Michi no longer has it in its table.
    pub fn achievement(&self) -> Option<&'static Achievement> {
        every().find(|achievement| achievement.key == self.key)
    }
}

/// Every one that was earned, the first one first. For those of a week or a
/// month, look at `day`.
pub fn all(conn: &Connection) -> rusqlite::Result<Vec<Earned>> {
    conn.prepare_cached(
        "SELECT key, day, title, seen_at IS NOT NULL FROM achievements ORDER BY day, noted_at, key",
    )?
    .query_map([], |row| {
        Ok(Earned { key: row.get(0)?, day: row.get(1)?, title: row.get(2)?, seen: row.get(3)? })
    })?
    .collect()
}

/// Whether achievements are shown at all.
pub fn shows(conn: &Connection) -> rusqlite::Result<bool> {
    Ok(db::setting(conn, SETTING)?.as_deref() != Some("no"))
}

/// Shows or hides all of them. What was earned stays. What is reached while
/// they are hidden is there afterwards, and is no news.
pub fn set_shows(conn: &Connection, on: bool, now: DateTime<Utc>) -> rusqlite::Result<()> {
    if on && !shows(conn)? {
        conn.execute("DELETE FROM settings WHERE key = ?1", [SINCE])?;
        conn.execute("UPDATE achievements SET seen_at = ?1 WHERE seen_at IS NULL", [utc_text(now)])?;
    }
    db::set_setting(conn, SETTING, if on { "yes" } else { "no" })
}

/// Notes those that aren't in the database yet. One that is there stays,
/// whatever happens to the log. Only its day can still change, to an earlier
/// one, when older history is imported. Gives back how things stand.
pub fn update(conn: &Store, from: &Sources) -> anyhow::Result<Arc<Vec<Standing>>> {
    let standings = conn.standings(from)?;
    let noted: HashMap<String, NaiveDate> =
        all(conn)?.into_iter().map(|earned| (earned.key, earned.day)).collect();
    let new = |standings: &[Standing]| -> Vec<(&'static Achievement, Reached)> {
        let new = standings.iter().filter_map(|standing| {
            let reached = standing.reached.clone()?;
            let is_new = noted.get(standing.achievement.key).is_none_or(|noted| reached.day < *noted);
            is_new.then_some((standing.achievement, reached))
        });
        new.collect()
    };
    let log = from.log;
    let since: Option<NaiveDate> = db::setting(conn, SINCE)?.and_then(|day| day.parse().ok());
    let looked_for = db::setting(conn, LOOKED_FOR)?.unwrap_or_default();
    let all_keys = keys();
    let mut found = new(&standings);
    let nothing_new = found.is_empty() && since.is_some() && looked_for == all_keys;
    // While an import is writing, they wait for the next look.
    if nothing_new || !conn.is_autocommit() {
        return Ok(standings);
    }
    // A timer that was forgotten can still be corrected, and an achievement
    // stays for good. So a running one doesn't count until it is stopped.
    if !found.is_empty() && log.timer().is_some() {
        let stopped = log.without_timer();
        let titles = titles::titles(&stopped, from.activities, &Notes::read(conn)?);
        found = new(&look(conn, &Sources { log: &stopped, titles: &titles, ..*from })?);
    }
    let tx = conn.unchecked_transaction()?;
    let now = utc_text(log.now);
    let looked_for: HashSet<&str> = looked_for.split(' ').collect();
    for (achievement, Reached { day, title }) in found {
        let is_news = since.is_some_and(|since| day >= since)
            && looked_for.contains(achievement.key)
            && (log.today - day).num_days() <= NEWS_DAYS
            // The milestone says it already.
            && !milestones::is_one(achievement.key)
            && !matches!(achievement.measure, M::FinishedTitle(_));
        tx.prepare_cached(
            "INSERT INTO achievements (key, day, title, noted_at, seen_at) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (key) DO UPDATE SET day = excluded.day, title = excluded.title
             WHERE excluded.day < day",
        )?
        .execute(params![achievement.key, day, title, now, (!is_news).then_some(&now)])?;
    }
    if since.is_none() {
        db::set_setting(&tx, SINCE, &log.today.to_string())?;
    }
    db::set_setting(&tx, LOOKED_FOR, &all_keys)?;
    tx.commit()?;
    Ok(standings)
}

/// Takes back what was noted since a moment and isn't in the log any more,
/// because days were taken back. What is on another day now moves there.
pub fn take_back(conn: &Connection, from: &Sources, since: DateTime<Utc>) -> anyhow::Result<()> {
    for Standing { achievement, reached, .. } in look(conn, from)? {
        let day = reached.map(|reached| reached.day);
        let (key, since) = (achievement.key, utc_text(since));
        match day {
            Some(day) => conn.execute(
                "UPDATE achievements SET day = ?3 WHERE key = ?1 AND noted_at >= ?2",
                params![key, since, day],
            )?,
            None => conn
                .execute("DELETE FROM achievements WHERE key = ?1 AND noted_at >= ?2", params![key, since])?,
        };
    }
    Ok(())
}

/// Notes that a page has shown these. All of them or, if one isn't there, none.
pub fn mark_seen(conn: &Connection, now: DateTime<Utc>, keys: &[String]) -> Result<()> {
    let tx = conn.unchecked_transaction()?;
    for key in keys {
        let found = tx.execute(
            "UPDATE achievements SET seen_at = coalesce(seen_at, ?2) WHERE key = ?1",
            params![key, utc_text(now)],
        )?;
        if found == 0 {
            return Err(Error::field(
                "keys",
                format!("“{key}” isn’t an achievement that was earned. Send keys from “achievements_new”."),
            ));
        }
    }
    tx.commit()?;
    Ok(())
}

/// Takes back what only a slip counted as finished brought, `since` when they
/// said it. If there are enough without it, it is noted again.
pub fn unfinish_count(conn: &Connection, since: DateTime<Utc>) -> rusqlite::Result<()> {
    let sql = "DELETE FROM achievements WHERE key = ?1 AND noted_at >= ?2";
    conn.execute(sql, params![SEVEN, utc_text(since)])?;
    Ok(())
}

/// Takes back what finishing a title brought, because that was a slip.
/// `ids` are those of all its names.
pub fn unfinish(conn: &Connection, ids: &[&str], day: NaiveDate) -> rusqlite::Result<()> {
    for id in ids {
        conn.execute(
            "DELETE FROM achievements WHERE key LIKE 'finished:%' AND title = ?1 AND day = ?2",
            params![id, day],
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_makes_sense() {
        let keys: HashSet<_> = every().map(|one| one.key).collect();
        assert_eq!(keys.len(), every().count(), "a key is there twice");
        let names: HashSet<_> = every().map(|one| one.name).collect();
        assert_eq!(names.len(), every().count(), "a name is there twice");
        let drawings = include_str!("web/badges.js").to_owned() + include_str!("web/kit.js");
        for one in every() {
            assert!(one.target > 0, "{}", one.key);
            assert!(drawings.contains(&format!("  {}: ", one.badge)), "{} has no drawing", one.badge);
            // As much as fits on a badge.
            assert!(one.label.chars().count() <= 7, "{}", one.label);
            for text in [Some(one.name), one.what].into_iter().flatten() {
                assert!(!text.ends_with('.') && !text.contains(['\'', '…']), "{text}");
            }
        }
        assert!((5..=12).contains(&every().filter(|one| one.secret).count()), "a few are secret");
    }

    #[test]
    fn the_document_lists_every_one_of_them() {
        let document = include_str!("../docs/GOALS.md");
        for one in every() {
            let (kind, _) = one.key.split_once(':').expect("a key has two parts");
            let mut rows = document.lines().filter(|line| line.starts_with(&format!("| `{kind}:`")));
            let target = one.key.rsplit(':').next().unwrap_or_default();
            assert!(
                rows.any(|row| row.contains(&format!("`{target}`"))),
                "docs/GOALS.md doesn't have {}",
                one.key
            );
        }
    }

    #[test]
    fn one_with_a_drawing_of_its_own_is_no_step_of_the_others() {
        let step = |key: &str| every().find(|one| one.key == key).expect("it is in the table").step();
        assert_eq!(["hours:3000", "hours:4000", "visual_novels:1000", "streak:100"].map(step), [5, 6, 2, 2]);
        assert_eq!(["japan:fuji", "japan:kyoto"].map(step), [1, 1]);
    }

    #[test]
    fn a_break_is_the_days_between_two_days() {
        let days = ["2026-01-01", "2026-01-02", "2026-02-02"].map(|day| day.parse().unwrap());
        assert_eq!(breaks(days.into_iter()).collect::<Vec<_>>(), [(days[1], 0), (days[2], 30)]);
    }
}
