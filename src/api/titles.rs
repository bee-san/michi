//! `/titles`: every novel, game, book and show, and what they say about them.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use chrono::{NaiveDate, Utc};
use rusqlite::Connection;
use serde_json::{Value, json};

use super::anki::{self, Origin};
use super::series::{MOST_ROWS, periods};
use super::speed::trend_days;
use super::{App, Body, Params, Part, plans};
use crate::achievements::Sources;
use crate::db;
use crate::entries;
use crate::entries::local_text;
use crate::error::{Error, Result};
use crate::facts::Known;
use crate::fields::refuse;
use crate::kept::Store;
use crate::lookup::plain;
use crate::model::{Activity, Entry};
use crate::speed::{Kind, LEAST, LEAST_LONGER, of_entry};
use crate::titles::{self, Title};
use crate::totals::Log;

/// How many sessions an answer has if nothing was sent, and at most.
const FEW_SESSIONS: i64 = 30;
const MOST_SESSIONS: i64 = 1000;

/// The most titles `/today` has.
const MOST_ON_TODAY: usize = 8;

/// Every title with what is known about it, for the calls that name one.
pub struct Shelf<'a> {
    log: &'a Log,
    activities: &'a [Activity],
    titles: Arc<Vec<Title>>,
    known: Arc<Known>,
}

impl<'a> Shelf<'a> {
    pub fn read(conn: &Store, log: &'a Log, activities: &'a [Activity]) -> Result<Self> {
        let titles = conn.titles(log, activities)?;
        Ok(Self { log, activities, titles, known: conn.known()? })
    }

    /// Says which title something belongs to, and what that looks like.
    fn mark(&self, answer: &mut Value, title: Option<&Title>) {
        answer["title_id"] = json!(title.map(|title| &title.id));
        answer["cover"] = title.map_or(Value::Null, |title| self.known.cover_json(title));
    }

    pub fn mark_entries<'e>(&self, answers: impl IntoIterator<Item = (&'e mut Value, &'e Entry)>) {
        for (answer, entry) in answers {
            self.mark(answer, self.titles.iter().find(|title| title.has_session(entry)));
        }
    }

    /// For something with the title of its entries.
    pub fn mark_named(&self, answer: &mut Value, activity_id: &str, title: &str) {
        self.mark(answer, titles::named(&self.titles, activity_id, title));
    }

    /// Under what the name of a title in an app goes: one key for all names of
    /// a title, and the one it has here. A title without time in the log goes
    /// under its own name.
    pub fn place(&self, activity_id: &str, title: &str) -> (String, String) {
        match titles::named(&self.titles, activity_id, title) {
            Some(title) => (title.id.clone(), title.name.clone()),
            None => (titles::id_of(activity_id, title), title.to_owned()),
        }
    }

    pub fn mark_id(&self, answer: &mut Value, id: &str) {
        self.mark(answer, titles::find(&self.titles, id).ok());
    }

    /// The same with its name.
    pub fn mark_title(&self, answer: &mut Value, id: &str) {
        let title = titles::find(&self.titles, id).ok();
        answer["title"] = json!(title.map(|title| &title.name));
        self.mark(answer, title);
    }

    /// The log and its titles, to work achievements out.
    pub fn sources<'s>(&'s self) -> Sources<'s>
    where
        'a: 's,
    {
        Sources { log: self.log, activities: self.activities, titles: &self.titles, known: &self.known }
    }

    /// The titles with the most time in these rows, at most so many, and how
    /// many there are. The second list has the seconds of each one in each row.
    pub fn over(&self, rows: &[(NaiveDate, NaiveDate)], most: usize) -> (Vec<Value>, Vec<Vec<i64>>, usize) {
        let (Some(first), Some(last)) = (rows.first(), rows.last()) else { return Default::default() };
        let (from, to) = (first.0, last.1);
        let mut found: Vec<_> = self
            .titles
            .iter()
            .map(|title| (title, title.sum(from, to)))
            .filter(|(_, sum)| sum.has_any())
            .collect();
        found.sort_by_key(|(title, sum)| (Reverse((sum.seconds, sum.characters)), &title.id));
        let shown = found.iter().take(most);
        let json = |(title, sum): &(&Title, titles::Day)| {
            let activity = self.activities.iter().find(|activity| activity.id == title.activity_id);
            json!({
                "id": title.id,
                "title": title.name,
                "activity": activity.map(|activity| &activity.name),
                "activity_id": title.activity_id,
                "cover": self.known.cover_json(title),
                "seconds": sum.seconds,
                "characters": sum.characters,
                "cards_mined": sum.cards_mined,
            })
        };
        let seconds = rows
            .iter()
            .map(|&(from, to)| shown.clone().map(|(title, _)| title.sum(from, to).seconds).collect())
            .collect();
        (shown.clone().map(json).collect(), seconds, found.len())
    }

    /// The titles with the most time in these days, at most so many, and how many
    /// there are. Names such as “YouTube” aren't titles, and not in here.
    pub fn most(&self, from: NaiveDate, to: NaiveDate, most: usize) -> (Vec<Value>, usize) {
        let mut found: Vec<_> = self
            .titles
            .iter()
            .filter(|title| !self.known.is_general(title, self.activities))
            .map(|title| {
                let days = title.days.range(from..=to).filter(|(_, day)| day.has_any()).count();
                (title, title.sum(from, to), days)
            })
            .filter(|(_, sum, _)| sum.has_any())
            .collect();
        found.sort_by_key(|(title, sum, _)| (Reverse((sum.seconds, sum.characters)), &title.id));
        let shown = found.iter().take(most).map(|(title, sum, days)| {
            let mut answer = self.brief(title);
            answer["seconds"] = json!(sum.seconds);
            answer["characters"] = json!(sum.characters);
            answer["days"] = json!(days);
            answer
        });
        (shown.collect(), found.len())
    }

    /// What it is called and looks like, by the ID of any of its names.
    pub fn brief_of(&self, id: &str) -> Option<Value> {
        titles::find(&self.titles, id).ok().map(|title| self.brief(title))
    }

    fn brief(&self, title: &Title) -> Value {
        let activity = self.activities.iter().find(|activity| activity.id == title.activity_id);
        json!({
            "id": title.id,
            "title": title.name,
            "activity": activity.map(|activity| &activity.name),
            "activity_id": title.activity_id,
            "cover": self.known.cover_json(title),
            "colours": self.known.colours(title, self.activities),
        })
    }

    /// The titles in the tags of Anki's cards. Those in the log have their name,
    /// ID and cover from there, and names of the same title are added up.
    pub fn of_cards(&self, origins: &[Origin]) -> Vec<Value> {
        let mut found: Vec<(Option<&Title>, String, i64, i64)> = vec![];
        let tagged = Tagged::new(&self.titles, self.activities, &self.known);
        for origin in origins.iter().filter(|origin| origin.kind != "deck") {
            let title = tagged.title(origin);
            let same = |other: &&mut (Option<&Title>, String, i64, i64)| match (title, other.0) {
                (Some(title), Some(other)) => title.id == other.id,
                (None, None) => plain(&other.1) == plain(&origin.name),
                _ => false,
            };
            match found.iter_mut().find(same) {
                Some(row) => (row.2, row.3) = (row.2 + origin.cards, row.3 + origin.known),
                None => {
                    let name = match title {
                        Some(title) => title.name.clone(),
                        None => written(origin),
                    };
                    found.push((title, name, origin.cards, origin.known));
                }
            }
        }
        let json = |(title, name, cards, known): (Option<&Title>, String, i64, i64)| {
            let mut answer = json!({ "title": name });
            self.mark(&mut answer, title);
            answer["activity_id"] = json!(title.map(|title| &title.activity_id));
            answer["cards"] = json!(cards);
            answer["known"] = json!(known);
            answer
        };
        found.into_iter().map(json).collect()
    }

    /// What the goals with an end ask for today.
    pub fn plans_today(&self, conn: &Connection) -> Result<Vec<Value>> {
        plans::of_today(conn, self.log, self.activities, &self.titles, &self.known)
    }

    /// What Today opens with, each title with its last session.
    pub fn on_today(&self) -> Vec<Value> {
        let kinds = titles::kinds(self.log, self.activities);
        let shown = titles::on_today(&self.titles, self.log, self.activities);
        let json = |title: &Title| {
            let mut answer = whole_json(title, &kinds, self.activities, &self.known, self.log.today);
            answer["session"] = session_json(self.log, self.activities, title.last_session());
            answer
        };
        shown.into_iter().take(MOST_ON_TODAY).map(json).collect()
    }
}

/// A name from a tag as it is shown. Telly's tags are all in small letters.
fn written(origin: &Origin) -> String {
    if origin.kind != "show" {
        return origin.name.clone();
    }
    let word = |word: &str| {
        let mut letters = word.chars();
        letters.next().map_or(String::new(), |first| first.to_uppercase().chain(letters).collect())
    };
    origin.name.split(' ').map(word).collect::<Vec<_>>().join(" ")
}

/// Finds the title of the log that a tag means. Tags have no spaces and few
/// signs, so only letters and digits are compared, first with the names in the
/// log and then with those that a site knows.
struct Tagged<'t> {
    /// By whether it is watched, and the name. `None` if several titles fit.
    by_name: [HashMap<(bool, String), Option<&'t Title>>; 2],
}

impl<'t> Tagged<'t> {
    fn new(titles: &'t [Title], activities: &[Activity], known: &Known) -> Self {
        let mut by_name = [HashMap::new(), HashMap::new()];
        for title in titles {
            let activity = activities.iter().find(|activity| activity.id == title.activity_id);
            let watched = activity.is_some_and(|activity| activity.builtin.as_deref() == Some("watching"));
            let own = title.names.iter().map(|name| plain(&name.name)).chain([plain(&title.name)]);
            let other = known.told_apart(title).1.into_iter().map(|name| plain(&name));
            for (map, names) in by_name.iter_mut().zip([own.collect::<Vec<_>>(), other.collect()]) {
                for name in names.into_iter().filter(|name| !name.is_empty()) {
                    let there = map.entry((watched, name)).or_insert(Some(title));
                    if there.is_some_and(|other: &Title| other.id != title.id) {
                        *there = None;
                    }
                }
            }
        }
        Self { by_name }
    }

    fn title(&self, origin: &Origin) -> Option<&'t Title> {
        // GSM takes the name of the window: “千恋＊万花(FullHD)”.
        let bare = origin.name.split(['(', '（']).next().unwrap_or_default();
        [origin.name.as_str(), bare]
            .into_iter()
            .find_map(|name| {
                let name = (origin.kind == "show", plain(name));
                self.by_name.iter().find_map(|map| map.get(&name))
            })
            .copied()?
    }
}

/// An entry of a title, with its day and its speed.
fn session_json(log: &Log, activities: &[Activity], entry: &Entry) -> Value {
    let mut answer = entries::json(entry, activities, log.now);
    answer["day"] = json!(log.day_of(entry));
    answer["counted"] = json!(log.counted_of(entry).round() as i64);
    answer["speed"] = json!(of_entry(entry, activities));
    answer
}

fn title_json(
    title: &Title,
    kinds: &[Kind],
    activities: &[Activity],
    known: &Known,
    today: NaiveDate,
) -> Value {
    let activity = |id: &str| activities.iter().find(|activity| activity.id == id);
    let name_of = |id: &str| activity(id).map(|activity| &activity.name);
    let names = title.names.iter().map(|name| {
        json!({
            "id": name.id,
            "title": name.name,
            "activity": name_of(&name.activity_id),
            "sources": name.sources,
            "seconds": name.seconds,
            "characters": name.characters,
        })
    });
    let (length, length_source) = known.length(title, activities).unzip();
    let (kind, other_names) = known.told_apart(title);
    let left = title.left(length, kinds, today).map(|left| {
        json!({
            "percent": left.percent,
            "characters": left.characters,
            "seconds": left.seconds,
            "speed": left.speed,
            "text": left.text,
        })
    });
    json!({
        "id": title.id,
        "title": title.name,
        "other_names": other_names,
        "type": kind,
        "activity": name_of(&title.activity_id),
        "activity_id": title.activity_id,
        "colour": activity(&title.activity_id).map(|activity| activity.colour),
        "seconds": title.seconds(),
        "characters": title.characters(),
        "cards_mined": title.cards_mined(),
        "speed": title.speed(),
        "days": title.days.len(),
        "sessions": title.sessions.len(),
        "first_day": title.first_day(),
        "last_day": title.last_day(),
        "general": known.is_general(title, activities),
        "status": title.mark.map(|mark| mark.status),
        "status_day": title.mark.map(|mark| mark.day),
        "length": length,
        "length_source": length_source,
        "left": left,
        "cover": known.cover_json(title),
        "names": names.collect::<Vec<_>>(),
    })
}

/// The list leaves out the other facts, since descriptions are long.
fn whole_json(
    title: &Title,
    kinds: &[Kind],
    activities: &[Activity],
    known: &Known,
    today: NaiveDate,
) -> Value {
    let mut answer = title_json(title, kinds, activities, known, today);
    answer["facts"] = known.facts_json(title);
    answer["suggestions"] = json!(known.suggestions_of(title));
    answer["colours"] = json!(known.colours(title, activities));
    answer
}

pub async fn titles(State(app): State<App>, Params(params): Params) -> Result<Json<Value>> {
    params.finish()?;
    app.look(|conn, now| {
        let log = conn.log(now)?;
        let activities = db::activities(conn)?;
        let kinds = titles::kinds(&log, &activities);
        let all = conn.titles(&log, &activities)?;
        let known = conn.known()?;
        let json = |title| title_json(title, &kinds, &activities, &known, log.today);
        let (listed, others): (Vec<_>, Vec<_>) = all.iter().partition(|title| title.listed);
        let listed: Vec<_> = listed.into_iter().map(json).collect();
        let others: Vec<_> = others.into_iter().map(json).collect();
        Ok(Json(json!({ "titles": listed, "only_cards": others })))
    })
    .await
}

/// One title as `/titles` has it, with its facts.
pub fn one(conn: &Store, now: chrono::DateTime<Utc>, id: &str) -> Result<Json<Value>> {
    let log = conn.log(now)?;
    let activities = db::activities(conn)?;
    let all = conn.titles(&log, &activities)?;
    let title = titles::find(&all, id)?;
    let known = conn.known()?;
    Ok(Json(whole_json(title, &titles::kinds(&log, &activities), &activities, &known, log.today)))
}

/// Few enough rows to look at.
fn usual_rows(from: NaiveDate, to: NaiveDate) -> &'static str {
    match (to - from).num_days() + 1 {
        ..=93 => "day",
        94..=800 => "week",
        _ => "month",
    }
}

/// The first and last day that were sent, or else those of the title.
fn stretch(title: &Title, from: Option<NaiveDate>, to: Option<NaiveDate>) -> Result<(NaiveDate, NaiveDate)> {
    let (from, to) = (from.unwrap_or(title.first_day()), to.unwrap_or(title.last_day()));
    if to < from {
        return Err(Error::field("to", "“to” is before “from”. Swap them."));
    }
    Ok((from, to))
}

pub async fn title(
    State(app): State<App>,
    Part(id): Part,
    Params(mut params): Params,
) -> Result<Json<Value>> {
    let by = params.text("by", 20)?;
    let (from, to) = (params.day("from")?, params.day("to")?);
    params.finish()?;
    if let Some(by) = &by
        && !["day", "week", "month"].contains(&by.as_str())
    {
        return Err(refuse("by", &by.clone().into(), "Send day, week or month."));
    }
    app.look(move |conn, now| {
        let log = conn.log(now)?;
        let activities = db::activities(conn)?;
        let all = conn.titles(&log, &activities)?;
        let title = titles::find(&all, &id)?;
        let (from, to) = stretch(title, from, to)?;
        let by = by.unwrap_or_else(|| usual_rows(from, to).to_owned());
        let periods = periods(&by, from, to);
        if periods.len() > MOST_ROWS {
            return Err(Error::field(
                "from",
                format!("That is more than {MOST_ROWS} rows. Ask for fewer days, or for weeks or months."),
            ));
        }
        let least = if by == "day" { LEAST } else { LEAST_LONGER };
        let days = trend_days(&by);
        let rows = periods.into_iter().map(|(from, to)| {
            let sum = title.sum(from, to);
            let come = from <= log.today;
            json!({
                "from": from,
                "to": to,
                "seconds": sum.seconds,
                "characters": sum.characters,
                "cards_mined": sum.cards_mined,
                "speed": title.read.sum(from, to).speed(least),
                "trend": come.then(|| title.read.trend(to.min(log.today), days)).flatten(),
            })
        });
        let rows: Vec<_> = rows.collect();
        let kinds = titles::kinds(&log, &activities);
        let known = conn.known()?;
        let mut answer = whole_json(title, &kinds, &activities, &known, log.today);
        let tagged = Tagged::new(&all, &activities, &known);
        let cards = anki::origins(conn)?
            .into_iter()
            .filter(|origin| origin.kind != "deck")
            .filter(|origin| tagged.title(origin).is_some_and(|of| of.id == title.id))
            .map(|origin| (origin.cards, origin.known))
            .reduce(|a, b| (a.0 + b.0, a.1 + b.1));
        answer["anki"] = anki::of_title(cards);
        answer["plan"] = plans::plan_of(conn, &log, &activities, title)?;
        answer["by"] = json!(by);
        answer["from"] = json!(from);
        answer["to"] = json!(to);
        answer["trend_days"] = json!(days);
        answer["rows"] = json!(rows);
        Ok(Json(answer))
    })
    .await
}

pub async fn sessions(
    State(app): State<App>,
    Part(id): Part,
    Params(mut params): Params,
) -> Result<Json<Value>> {
    let (from, to) = (params.day("from")?, params.day("to")?);
    let (most, whole) = (params.text("most", 10)?, params.text("whole", 10)?);
    params.finish()?;
    let number = |name: &str, sent: Option<String>, usual: i64| match sent {
        None => Ok(usual),
        Some(sent) => {
            let number = sent.parse().ok().filter(|number| (1..=MOST_SESSIONS).contains(number));
            let what = format!("Send a whole number from 1 to {MOST_SESSIONS}.");
            number.ok_or_else(|| refuse(name, &sent.into(), &what))
        }
    };
    let most = number("most", most, FEW_SESSIONS)?;
    let whole = number("whole", whole, MOST_SESSIONS)?;
    app.look(move |conn, now| {
        let log = conn.log(now)?;
        let activities = db::activities(conn)?;
        let all = conn.titles(&log, &activities)?;
        let title = titles::find(&all, &id)?;
        let (from, to) = stretch(title, from, to)?;
        let sessions: Vec<_> = title
            .sessions
            .iter()
            .rev()
            .map(|entry| (entry, log.day_of(entry)))
            .filter(|(_, day)| (from..=to).contains(day))
            .collect();
        let shown = sessions.iter().take(most as usize);
        let shown: Vec<_> = shown
            .enumerate()
            .map(|(i, (entry, day))| {
                if (i as i64) < whole {
                    return session_json(&log, &activities, entry);
                }
                json!({
                    "id": entry.id,
                    "day": day,
                    "start": local_text(entry.start_at, entry.utc_offset_min),
                    "counted": log.counted_of(entry).round() as i64,
                    "characters": entry.chars,
                })
            })
            .collect();
        Ok(Json(json!({
            "from": from,
            "to": to,
            "sessions_in_all": sessions.len(),
            "sessions": shown,
        })))
    })
    .await
}

pub async fn change(State(app): State<App>, Part(id): Part, Body(fields): Body) -> Result<Json<Value>> {
    app.run(move |conn, now| {
        titles::change(conn, now, &id, fields)?;
        one(conn, now, &id)
    })
    .await
}

pub async fn join(State(app): State<App>, Part(id): Part, Body(fields): Body) -> Result<Json<Value>> {
    app.run(move |conn, now| {
        titles::join(conn, now, &id, fields)?;
        one(conn, now, &id)
    })
    .await
}

/// Answers with the title that stands alone again.
pub async fn split(State(app): State<App>, Part(id): Part, Body(fields): Body) -> Result<Json<Value>> {
    app.run(move |conn, now| {
        titles::split(conn, now, &id, fields)?;
        one(conn, now, &id)
    })
    .await
}
