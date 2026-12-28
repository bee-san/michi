//! `/stats/words`: the words they meet, and `/words`: counting those of a file.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};

use axum::Json;
use axum::extract::{Request, State};
use chrono::NaiveDate;
use serde_json::{Value, json};

use super::series::Stretch;
use super::titles::Shelf;
use super::writes::payload;
use super::{App, Params};
use crate::db;
use crate::error::Result;
use crate::ingest::Batch;
use crate::lines;
use crate::totals::Log;
use crate::words::{self, Before, Met, Upload, Vocabulary};

/// The fewest characters to say how many new words there were in them: for a
/// day, and for a week, a month or all of it. The same as for mined cards.
const LEAST_READ: i64 = 5_000;
const LEAST_READ_LONGER: i64 = 10_000;

/// The fewest different words to say how many of them they know.
const LEAST_WORDS: usize = 100;

/// Worth learning is a word they met so often, in so many titles.
const OFTEN: i64 = 5;
const TITLES: usize = 2;

const MOST_TITLES: usize = 50;
const MOST_TO_LEARN: usize = 30;

/// Whether a word is written in a way that says which one it is. かける can be
/// 掛ける, which may well be on a card.
fn is_certain(word: &str) -> bool {
    word.chars().any(|sign| !('ぁ'..='ゖ').contains(&sign) && sign != 'ー')
}

/// What the words of one title come to. Joined titles are one.
struct Place {
    title: String,
    activity: String,
}

fn per_10000(words: i64, characters: i64, least: i64) -> Option<f64> {
    (characters >= least).then(|| (words as f64 * 100_000.0 / characters as f64).round() / 10.0)
}

/// So many of 100, as a whole number.
fn of_100(part: i64, whole: i64) -> i64 {
    if whole == 0 { 0 } else { (part as f64 * 100.0 / whole as f64).round() as i64 }
}

/// How many of the words are on a card, and on one they know: different words,
/// and of 100 words as they come, where a word counts each time.
fn met_json(words: &[Met]) -> Value {
    let (mut on_cards, mut known, mut times, mut times_on_cards, mut times_known) = (0, 0, 0, 0, 0);
    for word in words {
        let count = word.times();
        times += count;
        if let Some(is_known) = word.on_card {
            on_cards += 1;
            times_on_cards += count;
            if is_known {
                known += 1;
                times_known += count;
            }
        }
    }
    json!({
        "words": words.len(),
        "on_cards": on_cards,
        "known": known,
        "of_100": { "on_cards": of_100(times_on_cards, times), "known": of_100(times_known, times) },
    })
}

pub async fn stats(State(app): State<App>, params: Params) -> Result<Json<Value>> {
    let stretch = Stretch::take(params)?;
    let counts = app.words.is_some();
    app.run(move |conn, now| {
        let log = Log::read(conn, now)?;
        let activities = db::activities(conn)?;
        let (from, to, periods) = stretch.periods(&log)?;
        let shelf = Shelf::read(conn, &log, &activities)?;
        let vocabulary = Vocabulary::read(conn)?;

        // Works of two apps can be one title, and so can those they joined.
        let mut places: BTreeMap<String, Place> = BTreeMap::new();
        let mut place_of: HashMap<i64, String> = HashMap::new();
        for (id, work) in &vocabulary.works {
            let activity = activities.iter().find(|a| a.builtin.as_deref() == Some(work.activity.as_str()));
            let activity = activity.map(|activity| activity.id.clone()).unwrap_or_default();
            let (key, title) = shelf.place(&activity, &work.title);
            place_of.insert(*id, key.clone());
            places.entry(key).or_insert(Place { title, activity });
        }

        let row_of = |day: NaiveDate| {
            let row = periods.partition_point(|(_, to)| *to < day);
            (day >= from && day <= to).then_some(row)
        };
        let mut rows = vec![(0i64, 0i64); periods.len()];
        let mut by_place: HashMap<&str, (i64, i64)> = HashMap::new();
        for (work, day, characters) in &vocabulary.read {
            if let Some(row) = row_of(*day) {
                rows[row].1 += characters;
                by_place.entry(&place_of[work]).or_default().1 += characters;
            }
        }
        for word in &vocabulary.words {
            let (day, work) = word.first();
            if let Some(row) = row_of(day) {
                rows[row].0 += 1;
                by_place.entry(&place_of[&work]).or_default().0 += 1;
            }
        }
        let least = if stretch.by == "day" { LEAST_READ } else { LEAST_READ_LONGER };
        let all = rows.iter().fold((0, 0), |sum, row| (sum.0 + row.0, sum.1 + row.1));

        let mut found: Vec<_> = by_place.into_iter().filter(|(_, (words, _))| *words > 0).collect();
        found.sort_by_key(|(key, (words, characters))| (Reverse(*words), *characters, *key));
        let titles = found.iter().take(MOST_TITLES).map(|(key, (words, characters))| {
            let place = &places[*key];
            let mut answer = json!({ "title": place.title, "activity_id": place.activity });
            shelf.mark_named(&mut answer, &place.activity, &place.title);
            answer["new_words"] = json!(words);
            answer["characters"] = json!(characters);
            answer["per_10000"] = json!(per_10000(*words, *characters, LEAST_READ_LONGER));
            answer
        });
        let titles: Vec<_> = titles.collect();

        let enough = vocabulary.has_cards && vocabulary.words.len() >= LEAST_WORDS;
        let mut to_learn: Vec<_> = vocabulary
            .words
            .iter()
            .filter(|word| {
                enough && word.on_card.is_none() && word.times() >= OFTEN && is_certain(&word.word)
            })
            .map(|word| {
                let mut titles: BTreeMap<&str, i64> = BTreeMap::new();
                for (work, _, count) in &word.places {
                    *titles.entry(&place_of[work]).or_default() += count;
                }
                let mut titles: Vec<_> = titles.into_iter().collect();
                titles.sort_by_key(|(key, count)| (Reverse(*count), *key));
                (word, titles)
            })
            .filter(|(_, titles)| titles.len() >= TITLES)
            .collect();
        to_learn.sort_by_key(|(word, titles)| (Reverse(titles.len()), Reverse(word.times()), &word.word));
        let shown: Vec<_> = to_learn
            .iter()
            .take(MOST_TO_LEARN)
            .map(|(word, titles)| {
                Ok(json!({
                    "id": word.id,
                    "word": word.word,
                    "times": word.times(),
                    "titles": titles.iter().map(|(key, _)| &places[*key].title).collect::<Vec<_>>(),
                    "lines": lines::lines_with(conn, word.id)?,
                }))
            })
            .collect::<Result<_>>()?;

        let first_day = vocabulary.read.first().map(|(_, day, _)| *day);
        let rows: Vec<_> = periods
            .iter()
            .zip(&rows)
            .map(|((from, to), (words, characters))| {
                json!({
                    "from": from,
                    "to": to,
                    "new_words": words,
                    "characters": characters,
                    "per_10000": per_10000(*words, *characters, least),
                })
            })
            .collect();
        Ok(Json(json!({
            "by": stretch.by,
            "from": from,
            "to": to,
            "counting": counts,
            "since": words::since(conn)?,
            "keeps_lines": lines::keeps(conn)?,
            "lines_kept": lines::status(conn)?.lines,
            "first_day": first_day,
            "last_day": vocabulary.read.last().map(|(_, day, _)| *day),
            "new_words": all.0,
            "characters": all.1,
            "per_10000": per_10000(all.0, all.1, LEAST_READ_LONGER),
            "rows": rows,
            "titles": titles,
            "titles_in_all": found.len(),
            "met": enough.then(|| met_json(&vocabulary.words)),
            "to_learn": shown,
            "to_learn_in_all": to_learn.len(),
        })))
    })
    .await
}

/// Counts the words of a file. Splitting it takes seconds, so the database is
/// only taken before and after that.
pub async fn upload(State(app): State<App>, request: Request) -> Result<Json<Value>> {
    let dictionary = app.words.clone().ok_or_else(words::no_dictionary)?;
    let payload = payload(request).await?;
    let (before, now) = app.run(|conn, now| Ok((Before::read(conn)?, now))).await?;
    let batch = Batch { payload, device_id: None, now, words: None };
    let mut upload = tokio::task::spawn_blocking(move || Upload::read(&dictionary, &batch, before))
        .await
        .map_err(anyhow::Error::from)??;
    let source = upload.source;
    let problems = crate::ingest::few(std::mem::take(&mut upload.problems));
    let told = app.run(move |conn, _| upload.store(conn)).await?;
    Ok(Json(json!({
        "source": source.as_str(),
        "lines": told.lines,
        "characters": told.characters,
        "new_words": told.new_words,
        "text_kept": told.text_kept,
        "problems": problems,
        "note": told.text(),
    })))
}
