//! Titles: each novel, game, book and show, put together from the entries that
//! have its name (docs/API.md, `GET /titles`).
//!
//! Nothing here changes an entry. The table `titles` only has what they say
//! about a title: how it is going, how long it is, and what it is joined to.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use axum::http::StatusCode;
use chrono::{DateTime, Days, Duration, NaiveDate, Utc};
use rusqlite::{Connection, params};

use crate::devices::token_hash;
use crate::error::{Error, Result};
use crate::fields::{Fields, need, refuse};
use crate::ingest::amount;
use crate::kept::Store;
use crate::model::{Activity, Entry, Status, utc_text};
use crate::progress::length;
use crate::speed::{self, Amount, Kind, LEAST_LONGER, ReadOn, is_reading};
use crate::totals::{Log, round_together};
use crate::{achievements, db, entries, milestones};

/// The longest title there can be, in characters.
const LONGEST: i64 = 100_000_000;

/// A mark that is taken back this soon was a slip, and its milestone goes too.
const SLIP: Duration = Duration::hours(24);

/// How far back the speed goes that stands in for a title's own.
const RECENT_DAYS: u64 = 28;

/// On a day without any title, the last one stays on Today for so many days.
const STAYS: u64 = 14;

/// The name of the whole show, for “Yuru Camp, episode 5” (`apps/telly.rs`).
/// Other titles are names already.
fn whole_name(title: &str) -> &str {
    match title.rsplit_once(", episode ") {
        Some((show, number)) if !show.is_empty() && number.parse::<u32>().is_ok() => show,
        _ => title,
    }
}

/// Whether an entry says which episode it was.
fn is_episode(title: &str) -> bool {
    whole_name(title) != title
}

/// How long an episode is if nothing says which one it was.
pub const EPISODE: i64 = 24 * 60;

/// The same for the same activity and name, always. An address with it says
/// nothing about what they read.
pub fn id_of(activity_id: &str, name: &str) -> String {
    token_hash(&format!("{activity_id}\n{name}"))[..16].to_owned()
}

/// Names that say what kind of thing it was, or which site or app, but not
/// which title. They have no cover, no site is asked about them, and the shelf
/// has them last. Without spaces, signs and capitals.
const GENERAL: &[&str] = &[
    "anime",
    "subbedanime",
    "netflix",
    "youtube",
    "vtubers",
    "comedyshow",
    "comprehensiblejapanese",
    "manga",
    "mangadeep",
    "reading",
    "book",
    "books",
    "lightnovel",
    "lightnovels",
    "gradedreaders",
    "gradedreadersdeep",
    "tadoku",
    "satorireader",
    "nhk",
    "nhknews",
    "nhkeasynews",
    "game",
    "games",
    "gaming",
    "visualnovel",
    "visualnovels",
    "unknowngame",
    "vrchat",
    "music",
    "podcast",
    "podcasts",
    "passive",
    "passiveimmersion",
    "listening",
    "listeningpractice",
    // What LearnFromGames and GSM can see on a screen besides a game.
    "learnfromgames",
    "gsmhelper",
    "gsmhelperdonttouch",
    "telly",
    "discord",
    "firefox",
    "gallery",
    "files",
    "bitwarden",
    "packageinstaller",
    "permissioncontroller",
    "googleplaystore",
    "googleplayservices",
];

/// Whether a name says no more than that.
pub fn is_general(name: &str) -> bool {
    GENERAL.contains(&crate::lookup::plain(name).as_str())
}

/// The activity for games that aren't visual novels. Tidepool brought it, or
/// they added it, so it has no built-in key.
pub fn is_games(activity: &Activity) -> bool {
    activity.name.eq_ignore_ascii_case("games")
}

/// A row of the table.
#[derive(Debug, Clone, PartialEq)]
struct Row {
    activity_id: String,
    name: String,
    joined_to: Option<String>,
    mark: Option<Mark>,
    length: Option<i64>,
}

/// How a title is going, since which day, and when they said so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mark {
    pub status: Status,
    pub day: NaiveDate,
    at: DateTime<Utc>,
}

/// What they have said about titles.
#[derive(Default, PartialEq)]
pub struct Notes(HashMap<String, Row>, Wanted);

/// The IDs of titles with a goal, or with a cover or facts that they chose.
type Wanted = HashSet<String>;

impl Notes {
    pub fn read(conn: &Connection) -> anyhow::Result<Self> {
        let rows = conn
            .prepare_cached(
                "SELECT id, activity_id, name, joined_to, status, status_day, status_at, length FROM titles",
            )?
            .query_map([], |row| {
                let status: Option<Status> = row.get(4)?;
                let mark = match status {
                    Some(status) => Some(Mark { status, day: row.get(5)?, at: row.get(6)? }),
                    None => None,
                };
                let (activity_id, name) = (row.get(1)?, row.get(2)?);
                let (joined_to, length) = (row.get(3)?, row.get(7)?);
                Ok((row.get(0)?, Row { activity_id, name, joined_to, mark, length }))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let wanted = conn
            .prepare_cached(
                "SELECT title FROM plans WHERE title IS NOT NULL
                 UNION SELECT title_id FROM title_facts WHERE chosen = 1 OR cover IN ('own', 'none') OR own IS NOT NULL",
            )?
            .query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Self(rows, wanted))
    }

    /// The title a name is a part of, or itself. Joining only ever puts one
    /// title that stands alone into another, so this comes to an end.
    fn main_of<'a>(&'a self, id: &'a str) -> &'a str {
        let mut id = id;
        while let Some(next) = self.0.get(id).and_then(|row| row.joined_to.as_deref()) {
            id = next;
        }
        id
    }

    /// What is known about a title from here alone, also before it has any
    /// time in the log.
    pub fn said(&self, id: &str) -> Option<Said<'_>> {
        let mut row = self.0.get(id)?;
        while let Some(next) = row.joined_to.as_ref().and_then(|next| self.0.get(next)) {
            row = next;
        }
        Some(Said { name: &row.name, activity_id: &row.activity_id, length: row.length })
    }

    /// Files entries under the activity of the title they are a part of, if
    /// that is another one than their app says. The database keeps that one.
    pub fn file(&self, entries: &mut [Arc<Entry>]) -> Filed {
        let joined: HashMap<(&str, &str), &Row> = self
            .0
            .iter()
            .filter(|(_, row)| row.joined_to.is_some())
            .filter_map(|(id, row)| {
                Some(((row.activity_id.as_str(), row.name.as_str()), self.0.get(self.main_of(id))?))
            })
            .collect();
        let mut filed = Filed::default();
        for entry in entries {
            let main = joined.get(&(entry.activity_id.as_str(), whole_name(&entry.title))).copied();
            let Some(main) = main else { continue };
            filed.titles.insert(entry.id.clone(), main.name.clone());
            if main.activity_id != entry.activity_id {
                filed.sent.insert(entry.id.clone(), entry.activity_id.clone());
                Arc::make_mut(entry).activity_id.clone_from(&main.activity_id);
            }
        }
        filed
    }
}

/// A title that may not have been started yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Said<'n> {
    pub name: &'n str,
    pub activity_id: &'n str,
    pub length: Option<i64>,
}

/// What joining changes about entries, by their ID.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Filed {
    /// The activity one came with, if it counts for another.
    pub sent: HashMap<String, String>,
    /// The name of the title it is a part of, if that isn't its own.
    pub titles: HashMap<String, String>,
}

/// One name of a title, with what went into it.
#[derive(Debug, Clone, PartialEq)]
pub struct Name {
    pub id: String,
    pub activity_id: String,
    pub name: String,
    pub seconds: i64,
    pub characters: i64,
    /// The apps that know it by this name.
    pub sources: BTreeSet<&'static str>,
}

/// One title on one day.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Day {
    pub seconds: i64,
    pub characters: i64,
    pub cards_mined: i64,
}

impl Day {
    /// Whether there was more than cards.
    pub fn has_any(&self) -> bool {
        self.seconds > 0 || self.characters > 0
    }
}

#[derive(Debug, PartialEq)]
pub struct Title {
    pub id: String,
    pub name: String,
    pub activity_id: String,
    /// Its own name first, then what is joined to it, the most time first.
    pub names: Vec<Name>,
    /// The IDs of what is joined to it and has no time of its own.
    pub empty: Vec<String>,
    /// The days with something of it. Their seconds add up to its time.
    pub days: BTreeMap<NaiveDate, Day>,
    /// Its seconds that belong to no numbered episode, by day.
    loose: BTreeMap<NaiveDate, f64>,
    /// What of it has a speed.
    pub read: ReadOn,
    /// Oldest first.
    pub sessions: Vec<Arc<Entry>>,
    pub mark: Option<Mark>,
    /// As they typed it in. `Known::length` also has what a source counts.
    pub length: Option<i64>,
    /// Whether it has time or characters, or they have said something about it.
    /// Else there are only cards from it, and no list or count has it.
    pub listed: bool,
}

/// What is left of a title.
#[derive(Debug, PartialEq, Eq)]
pub struct Left {
    /// Rounded down.
    pub percent: i64,
    pub characters: i64,
    /// `None` without a speed.
    pub seconds: Option<i64>,
    pub speed: Option<i64>,
    pub text: String,
}

/// What is collected for a title before anything is rounded.
#[derive(Default)]
struct Pile {
    /// By their IDs.
    names: BTreeMap<String, (f64, Name)>,
    days: BTreeMap<NaiveDate, (f64, Day)>,
    loose: BTreeMap<NaiveDate, f64>,
    read: ReadOn,
    sessions: Vec<Arc<Entry>>,
}

/// Every title in the log, the one they were at last first. Entries without a
/// title have none, and neither has Anki.
pub fn titles(log: &Log, activities: &[Activity], notes: &Notes) -> Vec<Title> {
    let is_anki = |id: &str| {
        activities.iter().any(|activity| activity.id == id && activity.builtin.as_deref() == Some("anki"))
    };
    let add_source = |names: &mut [(f64, Name)], number: usize, entry: &Entry| {
        names[number].1.sources.insert(entry.source.as_str());
    };
    // Every name there is, and which one each entry has.
    let mut names: Vec<(f64, Name)> = Vec::new();
    let mut numbers: HashMap<(&str, &str), Option<usize>> = HashMap::new();
    let mut name_of: Vec<Option<usize>> = Vec::with_capacity(log.entries().len());
    let mut last = None;
    for entry in log.entries() {
        // Most are the same as the one before.
        let same = (log.sent_as(entry), entry.title.as_str());
        if let Some((_, number)) = last.filter(|(before, _)| *before == same) {
            if let Some(number) = number {
                add_source(&mut names, number, entry);
            }
            name_of.push(number);
            continue;
        }
        let key = (same.0, whole_name(same.1));
        let number = *numbers.entry(key).or_insert_with(|| {
            if key.1.is_empty() || is_anki(key.0) {
                return None;
            }
            let name = Name {
                id: id_of(key.0, key.1),
                activity_id: entry.activity_id.clone(),
                name: key.1.to_owned(),
                seconds: 0,
                characters: 0,
                sources: BTreeSet::new(),
            };
            names.push((0.0, name));
            Some(names.len() - 1)
        });
        if let Some(number) = number {
            add_source(&mut names, number, entry);
        }
        last = Some((same, number));
        name_of.push(number);
    }

    // The title each name is a part of.
    let mut piles: Vec<(String, Pile)> = Vec::new();
    let mut numbers: HashMap<&str, usize> = HashMap::new();
    let pile_of: Vec<usize> = names
        .iter()
        .map(|(_, name)| {
            let main = notes.main_of(&name.id);
            *numbers.entry(main).or_insert_with(|| {
                piles.push((main.to_owned(), Pile::default()));
                piles.len() - 1
            })
        })
        .collect();
    for (entry, number) in log.entries().iter().zip(&name_of) {
        if let Some(number) = *number {
            piles[pile_of[number]].1.sessions.push(entry.clone());
        }
    }
    for share in log.shares() {
        let Some(number) = name_of[share.index] else { continue };
        let pile = &mut piles[pile_of[number]].1;
        let (seconds, name) = &mut names[number];
        *seconds += share.seconds;
        name.characters += share.characters;
        let (seconds, day) = pile.days.entry(share.day).or_default();
        *seconds += share.seconds;
        day.characters += share.characters;
        day.cards_mined += share.cards_mined;
        if !is_episode(&share.entry.title) {
            *pile.loose.entry(share.day).or_default() += share.seconds;
        }
    }
    for part in log.amounts().filter(|part| part.seconds > 0.0 && is_reading(part.entry, activities)) {
        let Some(number) = name_of[part.index] else { continue };
        let pile = &mut piles[pile_of[number]].1;
        pile.read.add(part.day, Amount { seconds: part.seconds, characters: part.characters as f64 });
    }
    for ((seconds, name), pile) in names.into_iter().zip(pile_of) {
        piles[pile].1.names.insert(name.id.clone(), (seconds, name));
    }

    for (_, pile) in &mut piles {
        if pile.sessions.iter().any(|entry| !log.is_old_note(entry)) {
            pile.sessions.retain(|entry| !log.is_old_note(entry));
        } else {
            // Its page still opens.
            pile.days = pile.sessions.iter().map(|entry| (log.day_of(entry), Default::default())).collect();
        }
    }

    // What is joined to each title.
    let mut parts: HashMap<&str, Vec<&str>> = HashMap::new();
    for id in notes.0.keys() {
        parts.entry(notes.main_of(id)).or_default().push(id);
    }
    let mut titles: Vec<_> = piles
        .into_iter()
        // Entries that a surer one covers add nothing to any day.
        .filter(|(_, pile)| !pile.days.is_empty())
        .map(|(id, pile)| title(&id, pile, notes, parts.get(id.as_str()).map_or(&[], Vec::as_slice)))
        .collect();
    titles.sort_by(|a, b| {
        b.last_day().cmp(&a.last_day()).then(b.seconds().cmp(&a.seconds())).then(a.id.cmp(&b.id))
    });
    titles
}

/// `parts` are the names in the notes that are joined to it, and its own.
fn title(id: &str, pile: Pile, notes: &Notes, parts: &[&str]) -> Title {
    let mut names: Vec<_> = round_together(pile.names.into_values().map(|(exact, name)| (name, exact)))
        .map(|(name, seconds)| Name { seconds, ..name })
        .collect();
    names.sort_by(|a, b| {
        (b.id == id).cmp(&(a.id == id)).then(b.seconds.cmp(&a.seconds)).then(a.id.cmp(&b.id))
    });
    let days: BTreeMap<_, _> =
        round_together(pile.days.into_iter().map(|(on, (exact, day))| ((on, day), exact)))
            .map(|((on, day), seconds)| (on, Day { seconds, ..day }))
            .collect();
    // The title itself can have no entries left, and only what is joined to it.
    let own = notes.0.get(id);
    let (name, activity_id) = match own {
        Some(row) => (row.name.clone(), row.activity_id.clone()),
        None => (names[0].name.clone(), names[0].activity_id.clone()),
    };
    let has_time = |other: &str| other == id || names.iter().any(|name| name.id == other);
    let mut empty: Vec<_> =
        parts.iter().filter(|other| !has_time(other)).map(|other| (*other).to_owned()).collect();
    empty.sort_unstable();
    // What they said about a part holds until they say something about it all.
    let parts = || names.iter().map(|name| &name.id).chain(&empty).filter_map(|id| notes.0.get(id));
    let said = || own.into_iter().chain(parts());
    let (mark, length) = (said().find_map(|row| row.mark), said().find_map(|row| row.length));
    let joined = !empty.is_empty() || names.iter().any(|name| name.id != id);
    let wanted = notes.1.contains(id) || names.iter().any(|name| notes.1.contains(&name.id));
    let running = pile.sessions.iter().any(|entry| entry.end_at.is_none());
    let has_any = days.values().any(Day::has_any);
    Title {
        id: id.to_owned(),
        name,
        activity_id,
        mark,
        length,
        listed: has_any || running || joined || wanted || mark.is_some() || length.is_some(),
        names,
        empty,
        days,
        loose: pile.loose,
        read: pile.read,
        sessions: pile.sessions,
    }
}

impl Title {
    pub fn seconds(&self) -> i64 {
        self.days.values().map(|day| day.seconds).sum()
    }

    pub fn characters(&self) -> i64 {
        self.days.values().map(|day| day.characters).sum()
    }

    pub fn cards_mined(&self) -> i64 {
        self.days.values().map(|day| day.cards_mined).sum()
    }

    pub fn first_day(&self) -> NaiveDate {
        *self.days.keys().next().expect("a title has a day")
    }

    pub fn last_day(&self) -> NaiveDate {
        *self.days.keys().next_back().expect("a title has a day")
    }

    /// The day they finished it, if they say so.
    pub fn finished(&self) -> Option<NaiveDate> {
        self.mark.filter(|mark| mark.status == Status::Finished).map(|mark| mark.day)
    }

    pub fn has_session(&self, entry: &Entry) -> bool {
        let first = self.sessions.partition_point(|other| other.start_at < entry.start_at);
        let mut same = self.sessions[first..].iter().take_while(|other| other.start_at == entry.start_at);
        same.any(|other| other.id == entry.id)
    }

    pub fn last_session(&self) -> &Entry {
        self.sessions.last().expect("a title has an entry")
    }

    /// What of its episodes was watched on each day, with [`EPISODE`] for a
    /// whole one. A numbered one belongs to the first day it was on, however
    /// long that was. Time without a number counts by its length.
    pub fn episodes(&self, log: &Log) -> BTreeMap<NaiveDate, i64> {
        let mut first: BTreeMap<&str, NaiveDate> = BTreeMap::new();
        // A card from an episode isn't watching it.
        let watched = |entry: &&Arc<Entry>| is_episode(&entry.title) && entry.end_at != Some(entry.start_at);
        for entry in self.sessions.iter().filter(watched) {
            let day = log.day_of(entry);
            first.entry(&entry.title).and_modify(|first| *first = day.min(*first)).or_insert(day);
        }
        let mut days: BTreeMap<_, _> =
            round_together(self.loose.iter().map(|(day, seconds)| (*day, *seconds))).collect();
        for day in first.into_values() {
            *days.entry(day).or_default() += EPISODE;
        }
        days
    }

    /// Both ends included.
    pub fn sum(&self, from: NaiveDate, to: NaiveDate) -> Day {
        let mut sum = Day::default();
        if from <= to {
            for (_, day) in self.days.range(from..=to) {
                sum.seconds += day.seconds;
                sum.characters += day.characters;
                sum.cards_mined += day.cards_mined;
            }
        }
        sum
    }

    /// Their speed in it, if they have read enough of it.
    pub fn speed(&self) -> Option<i64> {
        self.read.sum(self.first_day(), self.last_day()).speed(LEAST_LONGER)
    }

    /// The IDs of all names it has, its own first.
    pub fn ids(&self) -> Vec<&str> {
        let others = self.names.iter().map(|name| name.id.as_str()).filter(|id| *id != self.id);
        std::iter::once(self.id.as_str()).chain(others).chain(self.empty.iter().map(String::as_str)).collect()
    }

    /// How much is left at their own speed. Nothing without a length or without
    /// characters, and nothing once they have finished or dropped it.
    pub fn left(&self, length: Option<i64>, kinds: &[Kind], today: NaiveDate) -> Option<Left> {
        let (length, read) = (length?, self.characters());
        let over = matches!(self.mark, Some(Mark { status: Status::Finished | Status::Dropped, .. }));
        if over || read == 0 {
            return None;
        }
        let characters = (length - read).max(0);
        let percent = (read.min(length) as f64 / length as f64 * 100.0).floor() as i64;
        if characters == 0 {
            let text = "All of its characters are read.".to_owned();
            return Some(Left { percent, characters, seconds: Some(0), speed: None, text });
        }
        let to_go = amount(characters, "character to go", "characters to go");
        let recent = || {
            // A show has a length too, but its speed is its own.
            self.speed_of_kind(kinds, today)
        };
        let Some(speed) = self.speed().or_else(recent).filter(|speed| *speed > 0) else {
            return Some(Left { percent, characters, seconds: None, speed: None, text: format!("{to_go}.") });
        };
        let seconds = (characters as f64 * 3600.0 / speed as f64).round() as i64;
        let text = format!(
            "{to_go}: about {}, at {} an hour.",
            about(seconds),
            amount(speed, "character", "characters"),
        );
        Some(Left { percent, characters, seconds: Some(seconds), speed: Some(speed), text })
    }

    fn speed_of_kind(&self, kinds: &[Kind], today: NaiveDate) -> Option<i64> {
        kinds.iter().find(|kind| kind.activity_id == self.activity_id)?.trend(today, RECENT_DAYS)
    }
}

/// A guess doesn't have minutes: whole hours from three on, else five minutes.
fn about(seconds: i64) -> String {
    let step = if seconds >= 3 * 3600 { 60 } else { 5 };
    length(((seconds as f64 / 60.0 / step as f64).round() as i64 * step).max(5))
}

/// What Today opens with: the titles of today, the one they are on now first, or
/// else the last one before today that isn't put aside.
pub fn on_today<'t>(titles: &'t [Title], log: &Log, activities: &[Activity]) -> Vec<&'t Title> {
    // A podcast on the way home isn't what they are reading at the moment.
    let beside = |title: &Title| {
        let activity = activities.iter().find(|activity| activity.id == title.activity_id);
        matches!(activity.and_then(|activity| activity.builtin.as_deref()), Some("listening" | "study"))
    };
    let mut found: Vec<_> = titles.iter().filter(|title| title.days.contains_key(&log.today)).collect();
    found.sort_by_key(|title| {
        let last = title.last_session();
        let running = last.end_at.is_none();
        (!running, !running && beside(title), Reverse(last.end_or(log.now)))
    });
    if found.is_empty() {
        let recent = log.today - Days::new(STAYS)..log.today;
        let goes_on = |title: &&Title| {
            let open = matches!(title.mark, None | Some(Mark { status: Status::Reading, .. }));
            open && !beside(title) && recent.contains(&title.last_day())
        };
        found.extend(titles.iter().filter(goes_on).max_by_key(|title| title.last_session().start_at));
    }
    found
}

/// The title that entries with this activity and title are a part of.
pub fn named<'t>(titles: &'t [Title], activity_id: &str, title: &str) -> Option<&'t Title> {
    let name = whole_name(title);
    let is_it = |title: &&Title| {
        (title.activity_id == activity_id && title.name == name)
            || title.names.iter().any(|one| one.activity_id == activity_id && one.name == name)
    };
    titles.iter().find(is_it)
}

/// The title with an ID, which can also be that of a name joined to it.
pub fn find<'t>(titles: &'t [Title], id: &str) -> Result<&'t Title> {
    titles
        .iter()
        .find(|title| title.ids().contains(&id))
        .ok_or_else(|| Error::not_found("There is no title with this ID. GET /api/v1/titles lists the IDs."))
}

/// A row for something that is about to be said about a title.
pub fn note(conn: &Connection, now: DateTime<Utc>, id: &str, activity_id: &str, name: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO titles (id, activity_id, name, updated_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (id) DO UPDATE SET updated_at = excluded.updated_at",
        params![id, activity_id, name, utc_text(now)],
    )?;
    Ok(())
}

/// A title to come: gives its ID, and keeps its name for as long as no entry
/// has it.
pub fn expect(conn: &Connection, now: DateTime<Utc>, activity: &Activity, name: &str) -> Result<String> {
    let name = whole_name(name);
    let id = id_of(&activity.id, name);
    note(conn, now, &id, &activity.id, name)?;
    Ok(id)
}

/// Sets how many characters a title has that is in the table.
pub fn set_length(conn: &Connection, now: DateTime<Utc>, id: &str, length: i64) -> Result<()> {
    conn.execute(
        "UPDATE titles SET length = ?2, updated_at = ?3 WHERE id = ?1",
        params![id, length, utc_text(now)],
    )?;
    Ok(())
}

/// Sets how a title is going, or how long it is. Only what was sent changes,
/// and `null` takes it away.
pub fn change(conn: &Store, now: DateTime<Utc>, id: &str, mut fields: Fields) -> Result<()> {
    let nothing = fields.is_empty();
    let name = fields.text("name", 300)?;
    let activity = fields.text("activity", 200)?;
    if name.is_some() || activity.is_some() {
        if name.as_deref() == Some("") {
            return Err(Error::field(
                "name",
                "“name” is empty. Send the name it should have, or leave it out.",
            ));
        }
        // They make it another title, so the rest is said about that one.
        fields.finish()?;
        let activity = activity.map(|sent| entries::find_activity(conn, &sent)).transpose()?;
        if activity.as_ref().is_some_and(|activity| activity.builtin.as_deref() == Some("anki")) {
            return Err(Error::field("activity", "Time from Anki has no titles. Send another activity."));
        }
        return file_as(conn, now, id, activity.as_ref(), name.as_deref());
    }
    let (no_status, no_length) = (fields.is_null("status"), fields.is_null("length"));
    let words = "Send reading, finished, paused or dropped, or null for none of them.";
    let status = fields
        .text("status", 20)?
        .map(|sent| Status::parse(&sent).ok_or_else(|| refuse("status", &sent.into(), words)))
        .transpose()?;
    let on_last = fields.says("day", "last");
    let day = fields.day("day")?;
    let length = fields.whole("length", 1..=LONGEST)?;
    fields.finish()?;
    if nothing {
        return Err(Error::new(
            StatusCode::BAD_REQUEST,
            "Nothing was sent to change. Send “status”, “day” or “length”, or “name” or “activity”.",
        ));
    }

    let log = conn.log(now)?;
    let titles = conn.titles(&log, &db::activities(conn)?)?;
    let title = find(&titles, id)?;
    let day = day.or(on_last.then(|| title.last_day()));
    if day.is_some_and(|day| day > log.today) {
        return Err(Error::field("day", "“day” hasn’t come yet. Send today or an earlier day."));
    }
    let tx = conn.unchecked_transaction()?;
    note(&tx, now, &title.id, &title.activity_id, &title.name)?;
    let ids = title.ids();
    if no_length {
        for id in &ids {
            tx.execute("UPDATE titles SET length = NULL WHERE id = ?1", [id])?;
        }
    } else if length.is_some() {
        tx.execute("UPDATE titles SET length = ?2 WHERE id = ?1", params![title.id, length])?;
    }

    let old = title.mark;
    let new = match (status, day) {
        (Some(status), day) => {
            // The same word again without a day changes nothing.
            let same = old.filter(|old| old.status == status);
            let day = day.or(same.map(|old| old.day)).unwrap_or(log.today);
            Some(Mark { status, day, at: same.map_or(now, |old| old.at) })
        }
        (None, Some(_)) if no_status => {
            return Err(Error::field("day", "“day” is for a status, and “status” is null. Leave one out."));
        }
        (None, Some(day)) => {
            let old = need(old, "status", "“day” says since when, so send a status with it.")?;
            Some(Mark { day, ..old })
        }
        (None, None) => old.filter(|_| !no_status),
    };
    if new != old {
        match new {
            Some(Mark { status, day, at }) => {
                tx.execute(
                    "UPDATE titles SET status = ?2, status_day = ?3, status_at = ?4 WHERE id = ?1",
                    params![title.id, status, day, utc_text(at)],
                )?;
            }
            None => {
                for id in &ids {
                    tx.execute(
                        "UPDATE titles SET status = NULL, status_day = NULL, status_at = NULL WHERE id = ?1",
                        [id],
                    )?;
                }
            }
        }
        let done = |mark: &Mark| mark.status == Status::Finished;
        let was = old.filter(done);
        match new.filter(done) {
            Some(mark) => {
                milestones::finish(&tx, &log, &ids, mark.day, was.map(|was| was.day))?;
                // With another day, it is noted again for that one.
                if let Some(was) = was.filter(|was| was.day != mark.day) {
                    achievements::unfinish(&tx, &ids, was.day)?;
                }
            }
            None => {
                if let Some(was) = was.filter(|was| now - was.at < SLIP) {
                    milestones::unfinish(&tx, &log, &ids, was.day)?;
                    achievements::unfinish(&tx, &ids, was.day)?;
                    achievements::unfinish_count(&tx, was.at)?;
                }
            }
        }
    }
    tx.commit()?;
    Ok(())
}

/// Files a title under another name or activity. That is a title of its own,
/// and this one becomes a part of it: no entry changes, what its app sends later
/// follows, and [`split`] undoes it. If there is such a title already, the two
/// are one then.
pub fn file_as(
    conn: &Store,
    now: DateTime<Utc>,
    id: &str,
    activity: Option<&Activity>,
    name: Option<&str>,
) -> Result<()> {
    let log = conn.log(now)?;
    let notes = Notes::read(conn)?;
    let titles = conn.titles(&log, &db::activities(conn)?)?;
    let title = find(&titles, id)?;
    let activity_id = activity.map_or(title.activity_id.as_str(), |activity| &activity.id);
    let name = name.unwrap_or(&title.name);
    let new = id_of(activity_id, name);
    let main = notes.main_of(&new);
    if new == title.id {
        return Ok(());
    }
    let tx = conn.unchecked_transaction()?;
    note(&tx, now, &title.id, &title.activity_id, &title.name)?;
    note(&tx, now, &new, activity_id, name)?;
    // It was a part of this one: they change places.
    let main = if main == title.id { &new } else { main };
    tx.execute("UPDATE titles SET joined_to = NULL WHERE id = ?1", [main])?;
    tx.execute("UPDATE titles SET joined_to = ?2 WHERE id = ?1", [&title.id, main])?;
    tx.commit()?;
    Ok(())
}

/// Makes another title a part of this one.
pub fn join(conn: &Store, now: DateTime<Utc>, id: &str, mut fields: Fields) -> Result<()> {
    let other = fields.text("title", 100)?;
    fields.finish()?;
    let other = need(other, "title", "Send the ID of the title that becomes a part of this one.")?;
    let log = conn.log(now)?;
    let titles = conn.titles(&log, &db::activities(conn)?)?;
    let title = find(&titles, id)?;
    let other = find(&titles, &other).map_err(|error| Error { field: Some("title".into()), ..error })?;
    if title.id == other.id {
        return Err(Error {
            field: Some("title".into()),
            ..Error::conflict("These are one title already. Send the ID of another one.")
        });
    }
    let tx = conn.unchecked_transaction()?;
    for title in [title, other] {
        note(&tx, now, &title.id, &title.activity_id, &title.name)?;
    }
    tx.execute("UPDATE titles SET joined_to = ?2 WHERE id = ?1", [&other.id, &title.id])?;
    tx.commit()?;
    Ok(())
}

/// Undoes [`join`]: the name stands alone again, with all that was joined to
/// it before, and with what they had said about it.
pub fn split(conn: &Store, now: DateTime<Utc>, id: &str, fields: Fields) -> Result<()> {
    fields.finish()?;
    let changed = conn.execute(
        "UPDATE titles SET joined_to = NULL, updated_at = ?2 WHERE id = ?1 AND joined_to IS NOT NULL",
        params![id, utc_text(now)],
    )?;
    if changed == 0 {
        let log = conn.log(now)?;
        find(&conn.titles(&log, &db::activities(conn)?)?, id)?;
        return Err(Error::conflict(
            "This title isn’t joined to another one. To split off one of its “names”, send the ID of that name.",
        ));
    }
    Ok(())
}

/// All reading by kind, for [`Title::left`].
pub fn kinds<'a>(log: &'a Log, activities: &[Activity]) -> Vec<Kind<'a>> {
    speed::kinds(log, activities)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn episodes_belong_to_their_show() {
        for (title, name) in [
            ("Yuru Camp, episode 5", "Yuru Camp"),
            ("Yuru Camp", "Yuru Camp"),
            ("Yuru Camp, episode five", "Yuru Camp, episode five"),
            (", episode 5", ", episode 5"),
            ("", ""),
        ] {
            assert_eq!(whole_name(title), name);
        }
    }

    #[test]
    fn a_guess_is_a_round_number() {
        for (minutes, text) in [(1, "5 min"), (52, "50 min"), (179, "3 h"), (200, "3 h"), (2910, "49 h")] {
            assert_eq!(about(minutes * 60), text);
        }
    }
}
