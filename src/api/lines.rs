//! `/lines`: the text of what they read, if they have it kept. How much there is,
//! a search over it, the lines of a word, counting again, and deleting it all.

use std::collections::HashMap;

use axum::Json;
use axum::extract::State;
use chrono::{DateTime, Utc};
use rusqlite::Connection;
use serde_json::{Value, json};

use super::titles::Shelf;
use super::{App, Body, Params, Part};
use crate::db;
use crate::entries::local_text;
use crate::error::{Error, Result};
use crate::fields::{need, refuse};
use crate::ingest::amount;
use crate::lines::{self, Asked, Recount, Shown};
use crate::totals::Log;
use crate::words::{self, Splitter};

/// How many lines come at once if a call doesn't say, and at most.
const FEW: i64 = 20;
const MOST: i64 = 200;
/// Nobody turns further than this.
const LAST: i64 = 10_000_000;

const LONGEST_SEARCH: usize = 100;

fn status_json(conn: &Connection) -> Result<Value> {
    let calendar = db::calendar(conn)?;
    let status = lines::status(conn)?;
    let day = |at: Option<DateTime<Utc>>| at.map(|at| calendar.day_of(at));
    Ok(json!({
        "keep": lines::keeps(conn)?,
        "lines": status.lines,
        "first_day": day(status.first),
        "last_day": day(status.last),
    }))
}

pub async fn status(State(app): State<App>) -> Result<Json<Value>> {
    app.run(|conn, _| Ok(Json(status_json(conn)?))).await
}

/// Lines with the title each is from, under the name it has here.
fn lines_json(conn: &Connection, now: DateTime<Utc>, lines: &[Shown]) -> Result<Vec<Value>> {
    if lines.is_empty() {
        return Ok(vec![]);
    }
    let log = Log::read(conn, now)?;
    let activities = db::activities(conn)?;
    let shelf = Shelf::read(conn, &log, &activities)?;
    let calendar = db::calendar(conn)?;
    let works = words::works(conn)?;
    let mut titles: HashMap<i64, Value> = HashMap::new();
    let mut title_of = |id: i64| {
        let title = titles.entry(id).or_insert_with(|| {
            let work = works.get(&id);
            let builtin = work.map(|work| work.activity.as_str());
            let activity = activities.iter().find(|activity| activity.builtin.as_deref() == builtin);
            let activity = activity.map(|activity| activity.id.clone()).unwrap_or_default();
            let (_, title) = shelf.place(&activity, work.map_or("", |work| &work.title));
            let mut answer = json!({ "title": title, "activity_id": activity });
            shelf.mark_named(&mut answer, &activity, &title);
            answer
        });
        title.clone()
    };
    let json = |line: &Shown| {
        let mut answer = json!({
            "id": line.id,
            "at": local_text(line.at, calendar.offset_at(line.at)),
            "day": calendar.day_of(line.at),
            "source": line.source.as_str(),
            "text": line.text,
            "marks": line.marks,
        });
        if let (Value::Object(answer), Value::Object(title)) = (&mut answer, title_of(line.work)) {
            answer.extend(title);
        }
        answer
    };
    Ok(lines.iter().map(json).collect())
}

fn word_json(word: &Asked) -> Value {
    json!({
        "id": word.id,
        "word": word.word,
        "times": word.times,
        "times_in_lines": word.in_lines,
        "lines": word.lines,
    })
}

/// A whole number in the address, where everything is text.
fn number(params: &mut Params, name: &'static str, from: i64, to: i64) -> Result<Option<i64>> {
    let Some(text) = params.0.text(name, 20)? else { return Ok(None) };
    let number = text.parse().ok().filter(|number| (from..=to).contains(number));
    let what = format!("Send a whole number from {from} to {to}.");
    number.map(Some).ok_or_else(|| refuse(name, &text.into(), &what))
}

pub async fn of_word(State(app): State<App>, Part(id): Part, mut params: Params) -> Result<Json<Value>> {
    let skip = number(&mut params, "skip", 0, LAST)?.unwrap_or(0);
    let most = number(&mut params, "most", 1, MOST)?.unwrap_or(FEW);
    params.0.finish()?;
    app.run(move |conn, now| {
        let found = match id.parse() {
            Ok(id) => lines::of_word(conn, id, skip, most)?,
            Err(_) => None,
        };
        let (word, lines) = found.ok_or_else(|| {
            Error::not_found("There is no word with this ID. GET /api/v1/stats/words has the IDs, and so does POST /api/v1/lines/search.")
        })?;
        let mut answer = word_json(&word);
        answer["skip"] = json!(skip);
        answer["found"] = json!(lines_json(conn, now, &lines)?);
        Ok(Json(answer))
    })
    .await
}

/// What they look for is in the body and not in the address: a proxy may write
/// addresses down, and it can be a whole line.
pub async fn search(State(app): State<App>, Body(mut fields): Body) -> Result<Json<Value>> {
    let what = format!("Send at most {LONGEST_SEARCH} characters that are in the line.");
    let typed = fields.text("search", LONGEST_SEARCH)?;
    let skip = fields.whole("skip", 0..=LAST)?.unwrap_or(0);
    let most = fields.whole("most", 1..=MOST)?.unwrap_or(FEW);
    fields.finish()?;
    let typed = need(typed, "search", &what)?;
    let wanted = lines::wanted(&typed);
    if wanted.is_empty() {
        return Err(refuse("search", &"".into(), &what));
    }
    app.run(move |conn, now| {
        let (in_all, lines) = lines::search(conn, &wanted, skip as usize, most as usize)?;
        let words = if skip == 0 { lines::words_named(conn, &typed)? } else { vec![] };
        Ok(Json(json!({
            "lines": in_all,
            "skip": skip,
            "found": lines_json(conn, now, &lines)?,
            "words": words.iter().map(word_json).collect::<Vec<_>>(),
        })))
    })
    .await
}

/// Counts the words of the kept lines again. The splitting takes long and is
/// done without the database, so that other calls get their turn.
pub async fn recount(State(app): State<App>) -> Result<Json<Value>> {
    let dictionary = app.words.clone().ok_or_else(words::no_dictionary)?;
    let calendar = app.run(|conn, _| Ok(db::calendar(conn)?)).await?;
    let mut recount = tokio::task::spawn_blocking(move || Splitter::open(&dictionary))
        .await
        .map_err(anyhow::Error::from)?
        .map(|splitter| Recount::new(splitter, calendar))
        .map_err(|error| {
            tracing::error!("Words aren't counted: {error:#}");
            words::no_dictionary()
        })?;
    loop {
        let (more, back) = app
            .run(move |conn, _| {
                recount.store(conn)?;
                Ok((recount.next(conn)?, recount))
            })
            .await?;
        recount = back;
        if !more {
            break;
        }
        recount = tokio::task::spawn_blocking(move || recount.split().map(|()| recount))
            .await
            .map_err(anyhow::Error::from)?
            // What the dictionary says could have a part of a line in it.
            .map_err(|_| anyhow::anyhow!("the dictionary can't read a kept line"))?;
    }
    let told = app.run(move |conn, _| Ok(recount.finish(conn)?)).await?;
    Ok(Json(json!({
        "lines": told.lines,
        "changed": told.changed,
        "new_words": told.new_words,
        "note": told.text(),
    })))
}

pub async fn delete(State(app): State<App>) -> Result<Json<Value>> {
    app.run(|conn, _| {
        let (deleted, is_clean) = lines::delete_all(conn)?;
        Ok(Json(json!({
            "deleted": deleted,
            "clean": is_clean,
            "keep": lines::keeps(conn)?,
            "note": match deleted {
                _ if !is_clean => "The text is deleted, but parts of it can still be in unused places of the database file. The server’s log has the reason. Delete again to try once more.".to_owned(),
                0 => "There was no text to delete.".to_owned(),
                _ => format!("The text of {} is deleted. The counts of words stay.", amount(deleted, "line", "lines")),
            },
        })))
    })
    .await
}
