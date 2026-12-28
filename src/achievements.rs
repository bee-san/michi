//! Achievements: what there is to earn, when each was reached, and keeping
//! them (docs/GOALS.md).
//!
//! [`GROUPS`] is the table of all of them. For another one, add a line there:
//! the page, the API and the bots have it then. [`look`] works out from the
//! whole log when each was reached, and [`update`] notes the new ones.

use std::collections::{BTreeMap, HashMap};

use chrono::{DateTime, Datelike, Duration, NaiveDate, Timelike, Utc};
use rusqlite::{Connection, params};

use crate::error::{Error, Result};
use crate::facts::Known;
use crate::ingest::amount;
use crate::model::{Activity, utc_text};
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
    NewYearsDay,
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
            Self::Hours | Self::HoursOf(_) | Self::Characters | Self::Words | Self::Cards | Self::Days
        )
    }
}

/// One line of the table.
#[derive(Debug)]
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
    /// Which step of its kind it is: 1 for the lowest.
    pub fn step(&self) -> usize {
        let all = GROUPS.iter().flat_map(|group| group.all);
        1 + all.filter(|other| other.measure == self.measure && other.target < self.target).count()
    }
}

pub struct Group {
    pub key: &'static str,
    pub name: &'static str,
    pub all: &'static [Achievement],
}

use Kind::{Anki, Games, Listening, Novels, Reading, Watching};
use Measure as M;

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
    Group { key: "moments", name: "Moments", all: &[
        named("moment:long_day", "The long day", "8 hours of Japanese in one day", "clock", M::LongestDay, 8),
        named("moment:early", "Before the birds", "Japanese between 4 and 6 in the morning", "sunrise", M::EarlyMorning, 1),
        named("moment:five_kinds", "Five petals", "Five activities in one day", "blossom", M::KindsInDay, 5),
        secret(named("moment:back", "Welcome back", "Japanese again after 30 days without", "home", M::AfterBreak, 30)),
        secret(named("moment:old_friend", "An old friend", "Back to a title after a year", "heart", M::TitleAgain, 365)),
        secret(named("moment:new_year", "First of the year", "Japanese on 1 January", "torii", M::NewYearsDay, 1)),
    ] },
];

/// Off hides all of it. A missing row means on.
const SETTING: &str = "achievements";
/// The day Michi first looked, or looked again after they switched them on.
/// What was reached before it is no news.
pub const SINCE: &str = "achievements_since";
/// Neither is what is older than this when Michi finds it, as with milestones.
const NEWS_DAYS: i64 = 7;
/// So many are “nearest”.
const NEAREST: usize = 3;

/// What achievements are worked out from.
pub struct Sources<'a> {
    pub log: &'a Log,
    pub activities: &'a [Activity],
    pub titles: &'a [Title<'a>],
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

    /// The first of several titles that got there.
    fn of_titles(mut steps: Vec<(NaiveDate, i64, Option<String>)>) -> Self {
        steps.sort();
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

/// `None` if there is nothing of the kind in the log: no words, no Anki.
fn course(conn: &Connection, from: &Sources, measure: Measure) -> anyhow::Result<Option<Course>> {
    let &Sources { log, activities, .. } = from;
    let days = || log.days().iter().filter(|(day, _)| **day <= log.today).map(|(day, total)| (*day, total));
    let with_time = || days().filter(|(_, total)| total.seconds > 0).map(|(day, _)| day);
    // “Netflix” or “Manga” is time, but no title.
    let titles =
        || from.titles.iter().filter(|title| title.listed && !from.known.is_general(title, activities));
    let of_kind = |kind: Kind| {
        titles().filter(move |title| {
            activities.iter().any(|activity| activity.id == title.activity_id && kind.is(activity))
        })
    };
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
            for title in titles() {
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
            let early = log.entries().iter().filter(|entry| {
                let clock = entry.start_at + Duration::minutes(entry.utc_offset_min.into());
                (4..6).contains(&clock.hour()) && entry.seconds.is_some_and(|seconds| seconds >= 60.0)
            });
            Course::best(early.map(|entry| (log.day_of(entry), 1)))
        }
        M::AfterBreak => Course::best(breaks(with_time())),
        M::TitleAgain => {
            let mut steps = Vec::new();
            for title in titles() {
                let again = breaks(title.days.keys().copied());
                steps.extend(again.map(|(day, without)| (day, without, Some(title.id.clone()))));
            }
            Course::of_titles(steps)
        }
        M::NewYearsDay => {
            Course::best(with_time().filter(|day| (day.month(), day.day()) == (1, 1)).map(|day| (day, 1)))
        }
    };
    Ok((!course.steps.is_empty()).then_some(course))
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
    let mut courses: HashMap<Measure, Option<Course>> = HashMap::new();
    let mut found = Vec::new();
    for achievement in GROUPS.iter().flat_map(|group| group.all) {
        let measure = achievement.measure;
        let course = match courses.entry(measure) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::hash_map::Entry::Vacant(entry) => entry.insert(course(conn, from, measure)?),
        };
        // Those about a day or an hour have no source of their own: any log has them.
        let nothing = Course::default();
        let open = matches!(measure, M::EarlyMorning) && from.log.first_day().is_some();
        let Some(course) = course.as_ref().or(open.then_some(&nothing)) else { continue };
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
        M::Cards | M::KnownCards => ("card", "cards"),
        M::Streak | M::Days => ("day", "days"),
        M::DaysOfYear => ("day this year", "days this year"),
        M::KindsInDay => ("activity", "activities"),
        M::FirstTitle(_) | M::FinishedTitle(_) | M::EarlyMorning => return None,
        M::AfterBreak | M::TitleAgain | M::NewYearsDay => return None,
    };
    let mut text = format!("{} of {}", crate::progress::grouped(done), amount(target, one, more));
    let longest = log.streak().longest;
    if measure == M::Streak && longest > done {
        text = format!("{text}. The longest so far: {}", crate::progress::grouped(longest));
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
        GROUPS.iter().flat_map(|group| group.all).find(|achievement| achievement.key == self.key)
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
pub fn update(conn: &Connection, from: &Sources) -> anyhow::Result<Vec<Standing>> {
    let standings = look(conn, from)?;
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
    let mut found = new(&standings);
    if found.is_empty() && since.is_some() {
        return Ok(standings);
    }
    // A timer that was forgotten can still be corrected, and an achievement
    // stays for good. So a running one doesn't count until it is stopped.
    if !found.is_empty() && log.timer().is_some() {
        let stopped = Log::read_without_timer(conn, log.now)?;
        let titles = titles::titles(&stopped, from.activities, &Notes::read(conn)?);
        found = new(&look(conn, &Sources { log: &stopped, titles: &titles, ..*from })?);
    }
    let tx = conn.unchecked_transaction()?;
    let now = utc_text(log.now);
    for (achievement, Reached { day, title }) in found {
        let is_news = since.is_some_and(|since| day >= since)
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
    use std::collections::HashSet;

    use super::*;

    fn every() -> impl Iterator<Item = &'static Achievement> {
        GROUPS.iter().flat_map(|group| group.all)
    }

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
        assert!((2..=5).contains(&every().filter(|one| one.secret).count()), "a few are secret");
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
    fn a_break_is_the_days_between_two_days() {
        let days = ["2026-01-01", "2026-01-02", "2026-02-02"].map(|day| day.parse().unwrap());
        assert_eq!(breaks(days.into_iter()).collect::<Vec<_>>(), [(days[1], 0), (days[2], 30)]);
    }
}
