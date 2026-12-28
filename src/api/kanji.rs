//! `/kanji`: every kanji of a list with how well they know it, `/kanji/{kanji}`:
//! one of them with their words, and `/stats/kanji`: how many they knew when.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};

use axum::Json;
use axum::extract::State;
use chrono::NaiveDate;
use rusqlite::Connection;
use serde_json::{Map, Value, json};

use super::anki::read_at;
use super::series::Stretch;
use super::titles::Shelf;
use super::{App, Params, Part};
use crate::anki::{self, Level};
use crate::db;
use crate::error::Result;
use crate::fields::refuse;
use crate::ingest::amount;
use crate::kanji::{self, By};
use crate::model::Activity;
use crate::totals::Log;
use crate::words;

/// A kanji that was read fewer times isn't in the list of those that aren't in
/// Anki: what is read off a screen has a wrong one now and then.
const LEAST_READ: i64 = 3;

const MOST_READ: usize = 100;
const MOST_WORDS: usize = 100;

/// What a kanji is that no card has.
const NOT_IN_ANKI: &str = "not_in_anki";

/// The words on their cards, the best known first.
fn card_words(conn: &Connection) -> rusqlite::Result<Vec<(String, Level)>> {
    let mut words: Vec<(String, Level)> = conn
        .prepare_cached("SELECT word, level FROM anki_card_words")?
        .query_map([], |row| Ok((row.get(0)?, Level::from_number(row.get(1)?).unwrap_or(Level::New))))?
        .collect::<rusqlite::Result<_>>()?;
    words.sort_by_cached_key(|(word, level)| (Reverse(*level), word.chars().count(), word.clone()));
    Ok(words)
}

/// How well they know each kanji: as well as the best word with it.
fn levels(words: &[(String, Level)]) -> BTreeMap<char, Level> {
    let mut found = BTreeMap::new();
    for (word, level) in words {
        for kanji in kanji::kanji_in(word) {
            found.entry(kanji).or_insert(*level);
        }
    }
    found
}

fn joyo_text(known: usize) -> String {
    let all = amount(kanji::joyo() as i64, "jōyō kanji", "jōyō kanji");
    format!("You know {} of the {all}.", amount(known as i64, "", "").trim())
}

fn group_json(key: &str, name: &str, all: &[char], levels: &BTreeMap<char, Level>) -> Value {
    let with = |level: Option<Level>| -> String {
        all.iter().filter(|kanji| levels.get(kanji).copied() == level).collect()
    };
    let mut by_level: Map<String, Value> =
        Level::ALL.into_iter().map(|level| (level.as_str().to_owned(), json!(with(Some(level))))).collect();
    by_level.insert(NOT_IN_ANKI.into(), json!(with(None)));
    let known =
        all.iter().filter(|kanji| levels.get(kanji).is_some_and(|level| *level >= Level::Known)).count();
    json!({
        "key": key,
        "name": name,
        "kanji": all.len(),
        "known": known,
        "all": all.iter().collect::<String>(),
        "levels": by_level,
    })
}

/// How often a kanji was read, and where.
#[derive(Default)]
struct Read {
    times: i64,
    first: Option<NaiveDate>,
    last: Option<NaiveDate>,
    /// By the key of a title.
    places: HashMap<String, i64>,
}

/// Every title with kanji in it. Works of two apps can be one title, and so can
/// those they joined.
struct Places {
    key_of: HashMap<i64, String>,
    /// The name and the activity.
    named: HashMap<String, (String, String)>,
}

impl Places {
    fn find(conn: &Connection, shelf: &Shelf, activities: &[Activity]) -> Result<Self> {
        let (mut key_of, mut named) = (HashMap::new(), HashMap::new());
        for (id, work) in words::works(conn)? {
            let activity =
                activities.iter().find(|one| one.builtin.as_deref() == Some(work.activity.as_str()));
            let activity = activity.map(|activity| activity.id.clone()).unwrap_or_default();
            let (key, title) = shelf.place(&activity, &work.title);
            key_of.insert(id, key.clone());
            named.entry(key).or_insert((title, activity));
        }
        Ok(Self { key_of, named })
    }

    /// The titles with the most of it first.
    fn sorted<'p>(&'p self, read: &'p Read) -> Vec<(&'p (String, String), i64)> {
        let mut places: Vec<_> = read.places.iter().map(|(key, times)| (&self.named[key], *times)).collect();
        places.sort_by_key(|(named, times)| (Reverse(*times), *named));
        places
    }
}

/// What was read, by kanji. `only` is one of them.
fn read_kanji(
    conn: &Connection,
    places: &Places,
    only: Option<char>,
) -> rusqlite::Result<BTreeMap<char, Read>> {
    let mut found: BTreeMap<char, Read> = BTreeMap::new();
    let mut statement = conn.prepare_cached(
        "SELECT kanji, work, sum(count), min(day), max(day) FROM kanji_read WHERE ?1 IS NULL OR kanji = ?1
         GROUP BY kanji, work",
    )?;
    let mut rows = statement.query([only.map(String::from)])?;
    while let Some(row) = rows.next()? {
        let Some(kanji) = row.get_ref(0)?.as_str()?.chars().next() else { continue };
        let read = found.entry(kanji).or_default();
        let (work, times): (i64, i64) = (row.get(1)?, row.get(2)?);
        let (first, last): (NaiveDate, NaiveDate) = (row.get(3)?, row.get(4)?);
        read.times += times;
        read.first = Some(read.first.map_or(first, |day| day.min(first)));
        read.last = Some(read.last.map_or(last, |day| day.max(last)));
        *read.places.entry(places.key_of[&work].clone()).or_default() += times;
    }
    Ok(found)
}

pub async fn grid(State(app): State<App>, Params(mut params): Params) -> Result<Json<Value>> {
    let by = params.text("by", 20)?;
    params.finish()?;
    let by = match by {
        None => By::Grade,
        Some(text) => {
            By::parse(&text).ok_or_else(|| refuse("by", &text.into(), "Send grade, jlpt or common."))?
        }
    };
    app.run(move |conn, now| {
        let log = Log::read(conn, now)?;
        let activities = db::activities(conn)?;
        let shelf = Shelf::read(conn, &log, &activities)?;
        let levels = levels(&card_words(conn)?);
        let known: Vec<char> =
            levels.iter().filter(|(_, level)| **level >= Level::Known).map(|(kanji, _)| *kanji).collect();
        let joyo = known.iter().filter(|kanji| kanji::is_joyo(**kanji)).count();

        let mut groups: Vec<_> = by
            .groups()
            .iter()
            .map(|group| group_json(&group.key, &group.name, &group.kanji, &levels))
            .collect();
        let listed: HashSet<char> =
            by.groups().iter().flat_map(|group| group.kanji.iter().copied()).collect();
        let mut rest: Vec<(char, Level)> =
            levels.iter().filter(|(kanji, _)| !listed.contains(kanji)).map(|(k, l)| (*k, *l)).collect();
        if !rest.is_empty() {
            rest.sort_by_key(|(kanji, level)| (Reverse(*level), *kanji));
            let rest: Vec<char> = rest.into_iter().map(|(kanji, _)| kanji).collect();
            groups.push(group_json("rest", by.rest(), &rest, &levels));
        }

        let places = Places::find(conn, &shelf, &activities)?;
        let read = read_kanji(conn, &places, None)?;
        // Without their cards, every one would be missing there.
        let mut missing: Vec<_> = read
            .iter()
            .filter(|(kanji, read)| {
                !levels.is_empty() && read.times >= LEAST_READ && !levels.contains_key(kanji)
            })
            .collect();
        missing.sort_by_key(|(kanji, read)| (Reverse(read.times), **kanji));
        let shown = missing.iter().take(MOST_READ).map(|(kanji, read)| {
            let titles: Vec<_> = places.sorted(read).into_iter().map(|((title, _), _)| title).collect();
            json!({ "kanji": kanji, "times": read.times, "titles": titles })
        });
        Ok(Json(json!({
            "read_at": read_at(conn)?,
            "by": by.as_str(),
            "joyo": {
                "kanji": kanji::joyo(),
                "known": joyo,
                "text": (!levels.is_empty()).then(|| joyo_text(joyo)),
            },
            "in_anki": levels.len(),
            "known": known.len(),
            "groups": groups,
            "read": {
                "first_day": read.values().filter_map(|read| read.first).min(),
                "last_day": read.values().filter_map(|read| read.last).max(),
                "kanji": read.len(),
                "not_in_anki": shown.collect::<Vec<_>>(),
                "not_in_anki_in_all": missing.len(),
            },
        })))
    })
    .await
}

pub async fn one(State(app): State<App>, Part(text): Part, Params(params): Params) -> Result<Json<Value>> {
    params.finish()?;
    let kanji = kanji::only_kanji(&text)
        .ok_or_else(|| refuse("kanji", &text.into(), "Send one kanji and nothing else, such as 海."))?;
    app.run(move |conn, now| {
        let log = Log::read(conn, now)?;
        let activities = db::activities(conn)?;
        let shelf = Shelf::read(conn, &log, &activities)?;
        let mut words = card_words(conn)?;
        words.retain(|(word, _)| kanji::kanji_in(word).any(|one| one == kanji));
        let level = words.first().map(|(_, level)| *level);

        let changes: Vec<(NaiveDate, bool)> = conn
            .prepare_cached("SELECT day, known FROM anki_kanji_known WHERE kanji = ?1 ORDER BY day")?
            .query_map([kanji.to_string()], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let first = changes.first().map(|(day, _)| *day);
        let since = changes.last().filter(|(_, known)| *known).map(|(day, _)| *day);

        let places = Places::find(conn, &shelf, &activities)?;
        let read = read_kanji(conn, &places, Some(kanji))?.remove(&kanji).map(|read| {
            let titles = places.sorted(&read).into_iter().map(|((title, activity), times)| {
                let mut answer = json!({ "title": title, "activity_id": activity });
                shelf.mark_named(&mut answer, activity, title);
                answer["times"] = json!(times);
                answer
            });
            let titles: Vec<_> = titles.collect();
            json!({ "times": read.times, "first_day": read.first, "last_day": read.last, "titles": titles })
        });
        let place = kanji::place(kanji);
        let shown = words.iter().take(MOST_WORDS);
        Ok(Json(json!({
            "kanji": kanji,
            "level": level.map_or(NOT_IN_ANKI, Level::as_str),
            "known_since": since,
            "first_known": first,
            "grade": place.grade,
            "jlpt": place.jlpt,
            "common": place.common,
            "words": shown.map(|(word, level)| json!({ "word": word, "level": level.as_str() })).collect::<Vec<_>>(),
            "words_in_all": words.len(),
            "read": read,
        })))
    })
    .await
}

pub async fn stats(State(app): State<App>, params: Params) -> Result<Json<Value>> {
    let stretch = Stretch::take(params)?;
    app.run(move |conn, now| {
        let log = Log::read(conn, now)?;
        let (from, to, periods) = stretch.periods(&log)?;
        let days = kanji::known_on(conn)?;
        let resets = anki::reset_days(conn)?;
        let rows = periods.into_iter().map(|(from, to)| {
            let last = days.range(..=to).next_back().filter(|_| from <= log.today).map(|(_, known)| known);
            json!({ "from": from, "to": to, "known": last.map(|(all, _)| all), "joyo": last.map(|(_, joyo)| joyo), "cards_reset": resets.range(from..=to).next().is_some() })
        });
        Ok(Json(json!({
            "by": stretch.by,
            "from": from,
            "to": to,
            "joyo_in_all": kanji::joyo(),
            "rows": rows.collect::<Vec<_>>(),
        })))
    })
    .await
}
