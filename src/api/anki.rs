//! `/stats/anki`, `/anki/coming` and `/anki/cards`: what Anki's collection says
//! besides cards and known cards. docs/INGEST.md has the rules.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use axum::Json;
use axum::extract::State;
use chrono::{DateTime, Days, NaiveDate, Utc};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{Value, json};

use super::series::{Stretch, periods};
use super::speed::trend_days;
use super::titles::Shelf;
use super::{App, Params};
use crate::anki::Kind;
use crate::db;
use crate::entries::local_text;
use crate::error::Result;
use crate::ingest::amount;
use crate::model::Source;
use crate::totals::Log;

/// The least answers behind the retention of a day, of anything longer, and of
/// one point of the trend. With 20, one card more or less is 5 of 100.
const LEAST_DUE: i64 = 20;
const LEAST_DUE_LONGER: i64 = 50;
const LEAST_DUE_TREND: i64 = 100;

/// The least cards behind the time for a card.
const LEAST_CARDS: i64 = 20;

/// The least characters behind the cards mined for every 10,000: of a day, of
/// anything longer, and of one point of the trend.
const LEAST_READ: i64 = 5_000;
const LEAST_READ_LONGER: i64 = 10_000;
const LEAST_READ_TREND: i64 = 20_000;

/// How many days `/anki/coming` lists.
const COMING: u64 = 30;

/// What was done on some days.
#[derive(Clone, Copy, Default)]
struct Sum {
    answers: i64,
    cards: i64,
    seconds: f64,
    due: i64,
    remembered: i64,
    /// Read in an app that also counts the cards mined, and those cards.
    characters: i64,
    mined: i64,
}

impl Sum {
    /// Of 100 cards that came back, how many were remembered.
    fn retention(&self, least: i64) -> Option<i64> {
        (self.due >= least).then(|| (self.remembered as f64 * 100.0 / self.due as f64).round() as i64)
    }

    fn seconds_a_card(&self) -> Option<f64> {
        (self.cards >= LEAST_CARDS && self.seconds > 0.0).then(|| one_digit(self.seconds / self.cards as f64))
    }

    fn per_10000(&self, least: i64) -> Option<f64> {
        (self.characters >= least).then(|| one_digit(self.mined as f64 * 10_000.0 / self.characters as f64))
    }
}

fn one_digit(number: f64) -> f64 {
    (number * 10.0).round() / 10.0
}

/// Everything there is for each day.
struct Looks {
    days: BTreeMap<NaiveDate, Sum>,
    known: BTreeMap<NaiveDate, i64>,
    /// New, learning, young, mature.
    stages: BTreeMap<NaiveDate, [i64; 4]>,
    suspended: BTreeMap<NaiveDate, i64>,
}

impl Looks {
    fn read(conn: &Connection, log: &Log) -> Result<Self> {
        let mut days: BTreeMap<NaiveDate, Sum> = conn
            .prepare_cached(
                "SELECT day, d.reviews, d.cards, r.seconds, r.due, r.remembered
                 FROM anki_reviews r JOIN anki_days d USING (day)",
            )?
            .query_map([], |row| {
                let (answers, cards, seconds) = (row.get(1)?, row.get(2)?, row.get(3)?);
                let (due, remembered) = (row.get(4)?, row.get(5)?);
                Ok((row.get(0)?, Sum { answers, cards, seconds, due, remembered, ..Sum::default() }))
            })?
            .collect::<rusqlite::Result<_>>()?;
        // Of the apps, these know both. Telly's characters are heard, and
        // Gromit Reader doesn't make cards.
        for share in
            log.shares().filter(|share| matches!(share.entry.source, Source::Gsm | Source::Lfg | Source::Bsm))
        {
            let day = days.entry(share.day).or_default();
            day.characters += share.characters;
            day.mined += share.cards_mined;
        }
        let stages = conn
            .prepare_cached("SELECT day, new, learning, young, mature FROM anki_stages")?
            .query_map([], |row| Ok((row.get(0)?, [row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?])))?
            .collect::<rusqlite::Result<_>>()?;
        let suspended = conn
            .prepare_cached("SELECT day, suspended FROM anki_counts")?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Self { days, known: db::known_cards(conn)?, stages, suspended })
    }

    /// Both ends included.
    fn sum(&self, from: NaiveDate, to: NaiveDate) -> Sum {
        let mut sum = Sum::default();
        if from <= to {
            for day in self.days.range(from..=to).map(|(_, day)| day) {
                sum.answers += day.answers;
                sum.cards += day.cards;
                sum.seconds += day.seconds;
                sum.due += day.due;
                sum.remembered += day.remembered;
                sum.characters += day.characters;
                sum.mined += day.mined;
            }
        }
        sum
    }
}

/// The last number up to a day.
fn last<T: Copy>(numbers: &BTreeMap<NaiveDate, T>, day: NaiveDate) -> Option<T> {
    numbers.range(..=day).next_back().map(|(_, number)| *number)
}

fn put(answer: &mut Value, sum: Sum, longer: bool) {
    answer["answers"] = json!(sum.answers);
    answer["cards"] = json!(sum.cards);
    answer["seconds"] = json!(sum.seconds.round() as i64);
    answer["seconds_a_card"] = json!(sum.seconds_a_card());
    answer["due"] = json!(sum.due);
    answer["remembered"] = json!(sum.remembered);
    answer["retention"] = json!(sum.retention(if longer { LEAST_DUE_LONGER } else { LEAST_DUE }));
    answer["characters"] = json!(sum.characters);
    answer["cards_mined"] = json!(sum.mined);
    answer["mined_per_10000"] = json!(sum.per_10000(if longer { LEAST_READ_LONGER } else { LEAST_READ }));
}

pub async fn stats(State(app): State<App>, params: Params) -> Result<Json<Value>> {
    let stretch = Stretch::take(params)?;
    app.run(move |conn, now| {
        let log = Log::read(conn, now)?;
        let (from, to, periods) = stretch.periods(&log)?;
        let looks = Looks::read(conn, &log)?;
        let trend = trend_days(&stretch.by);
        let rows = periods.into_iter().map(|(from, to)| {
            let mut row = json!({ "from": from, "to": to });
            put(&mut row, looks.sum(from, to), stretch.by != "day");
            // What stands at the end of a row, or now if it isn't over.
            let day = to.min(log.today);
            let come = from <= log.today;
            let before = looks.sum(day - Days::new(trend - 1), day);
            row["retention_trend"] = json!(before.retention(LEAST_DUE_TREND).filter(|_| come));
            row["mined_trend"] = json!(before.per_10000(LEAST_READ_TREND).filter(|_| come));
            row["known"] = json!(last(&looks.known, day).filter(|_| come));
            let stages = last(&looks.stages, day).filter(|_| come);
            for (i, name) in ["new", "learning", "young", "mature"].into_iter().enumerate() {
                row[name] = json!(stages.map(|stages| stages[i]));
            }
            row["suspended"] = json!(last(&looks.suspended, day).filter(|_| come));
            row
        });
        let rows: Vec<_> = rows.collect();
        let sum = looks.sum(from, to);
        let mut answer = json!({ "by": stretch.by, "from": from, "to": to, "trend_days": trend });
        put(&mut answer, sum, from < to);
        answer["text"] = json!(answer["retention"].as_i64().map(|retention| {
            format!(
                "Of 100 cards that came back after a day or more, {retention} were remembered right away."
            )
        }));
        answer["rows"] = json!(rows);
        Ok(Json(answer))
    })
    .await
}

/// When the collection was read last and had something new, where they were.
pub fn read_at(conn: &Connection) -> Result<Option<String>> {
    let at: Option<DateTime<Utc>> = conn
        .query_row("SELECT updated_at FROM anki_counts ORDER BY day DESC LIMIT 1", [], |row| row.get(0))
        .optional()?;
    let calendar = db::calendar(conn)?;
    Ok(at.map(|at| local_text(at, calendar.offset_at(at))))
}

pub async fn coming(State(app): State<App>, Params(params): Params) -> Result<Json<Value>> {
    params.finish()?;
    app.run(|conn, now| {
        let today = db::calendar(conn)?.day_of(now);
        let due: BTreeMap<NaiveDate, i64> = conn
            .prepare_cached("SELECT day, cards FROM anki_due")?
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let next = |days: u64| -> i64 {
            due.range(today + Days::new(1)..=today + Days::new(days)).map(|(_, cards)| cards).sum()
        };
        let days = (1..=COMING).map(|n| today + Days::new(n));
        let days = days.map(|day| json!({ "day": day, "cards": due.get(&day).copied().unwrap_or(0) }));
        Ok(Json(json!({
            "read_at": read_at(conn)?,
            "today": today,
            "ready": due.range(..=today).map(|(_, cards)| cards).sum::<i64>(),
            "next_7_days": next(7),
            "next_30_days": next(COMING),
            "days": days.collect::<Vec<_>>(),
        })))
    })
    .await
}

/// A deck or a title, and its cards.
pub struct Origin {
    pub kind: String,
    pub name: String,
    pub cards: i64,
    pub known: i64,
}

pub fn origins(conn: &Connection) -> rusqlite::Result<Vec<Origin>> {
    conn.prepare_cached("SELECT kind, name, cards, known FROM anki_origins ORDER BY cards DESC, kind, name")?
        .query_map([], |row| {
            Ok(Origin { kind: row.get(0)?, name: row.get(1)?, cards: row.get(2)?, known: row.get(3)? })
        })?
        .collect()
}

/// The months with cards made one at a time, oldest first.
fn mined(conn: &Connection) -> Result<Vec<Value>> {
    let days: BTreeMap<NaiveDate, [i64; 4]> = conn
        .prepare_cached("SELECT day, cards, known, new, suspended FROM anki_mined")?
        .query_map([], |row| Ok((row.get(0)?, [row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?])))?
        .collect::<rusqlite::Result<_>>()?;
    let (Some(first), Some(last)) = (days.keys().next(), days.keys().next_back()) else { return Ok(vec![]) };
    let months = periods("month", *first, *last).into_iter().map(|(from, to)| {
        let mut sum = [0; 4];
        for day in days.range(from..=to).map(|(_, day)| day) {
            sum.iter_mut().zip(day).for_each(|(sum, day)| *sum += day);
        }
        let [cards, known, new, suspended] = sum;
        json!({
            "month": from.format("%Y-%m").to_string(),
            "cards": cards,
            "known": known,
            "studied": cards - known - new - suspended,
            "new": new,
            "suspended": suspended,
        })
    });
    Ok(months.collect())
}

pub async fn cards(State(app): State<App>, Params(params): Params) -> Result<Json<Value>> {
    params.finish()?;
    app.run(|conn, now| {
        let log = Log::read(conn, now)?;
        let activities = db::activities(conn)?;
        let looks = Looks::read(conn, &log)?;
        let stages = last(&looks.stages, log.today);
        let suspended = last(&looks.suspended, log.today).unwrap_or(0);
        let origins = origins(conn)?;
        let decks = origins
            .iter()
            .filter(|origin| origin.kind == Kind::Deck.as_str())
            .map(|deck| json!({ "name": deck.name, "cards": deck.cards, "known": deck.known }));
        let mut titles = Shelf::read(conn, &log, &activities)?.of_cards(&origins);
        titles.sort_by_key(|title| Reverse(title["cards"].as_i64()));
        Ok(Json(json!({
            "read_at": read_at(conn)?,
            "cards": stages.map(|[new, learning, young, mature]| json!({
                "all": new + learning + young + mature + suspended,
                "new": new,
                "learning": learning,
                "young": young,
                "mature": mature,
                "suspended": suspended,
            })),
            "known": last(&looks.known, log.today),
            "decks": decks.collect::<Vec<_>>(),
            "titles": titles,
            "mined": mined(conn)?,
        })))
    })
    .await
}

/// What `/titles/{id}` says about the cards of a title. `null` without any.
pub fn of_title(cards: Option<(i64, i64)>) -> Value {
    json!(cards.map(|(cards, known)| {
        let text = format!("{} in Anki, {known} known.", amount(cards, "card", "cards"));
        json!({ "cards": cards, "known": known, "text": text })
    }))
}
