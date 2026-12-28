//! `/achievements`: what they have earned, and how far the others are.

use axum::Json;
use axum::extract::State;
use chrono::{DateTime, Utc};
use rusqlite::Connection;
use serde_json::{Value, json};

use super::titles::Shelf;
use super::writes::keys;
use super::{App, Body};
use crate::achievements::{self, Achievement, Earned, GROUPS, Progress, Sources, Standing};
use crate::db;
use crate::error::Result;
use crate::totals::Log;

/// So many of the last ones are named first.
const LATEST: usize = 4;

/// What isn't so is left out: only an earned one has a day, and only another one
/// has a way to go.
fn one_json(
    achievement: &Achievement,
    earned: Option<&Earned>,
    progress: Option<&Progress>,
    shelf: &Shelf,
) -> Value {
    let mut answer = json!({
        "key": achievement.key,
        "name": achievement.name,
        "badge": achievement.badge,
        "label": achievement.label,
        "step": achievement.step(),
    });
    if let Some(what) = achievement.what {
        answer["what"] = json!(what);
    }
    if let Some(earned) = earned {
        answer["day"] = json!(earned.day);
        answer["new"] = json!(!earned.seen);
        if let Some(title) = &earned.title {
            shelf.mark_title(&mut answer, title);
        }
    } else if let Some(Progress { done, target, text }) = progress {
        answer["done"] = json!(done);
        answer["target"] = json!(target);
        answer["text"] = json!(text);
    }
    answer
}

/// Those no page has shown yet, for `/today`. Notes what was reached since the
/// last call.
pub fn new_json(conn: &Connection, shelf: &Shelf) -> Result<Vec<Value>> {
    if !achievements::shows(conn)? {
        return Ok(vec![]);
    }
    achievements::update(conn, &shelf.sources())?;
    let new = achievements::all(conn)?.into_iter().filter(|earned| !earned.seen);
    Ok(new.filter_map(|earned| Some(one_json(earned.achievement()?, Some(&earned), None, shelf))).collect())
}

pub fn achievements_json(conn: &Connection, now: DateTime<Utc>) -> Result<Value> {
    if !achievements::shows(conn)? {
        return Ok(
            json!({ "on": false, "earned": 0, "secrets": 0, "latest": [], "nearest": [], "groups": [] }),
        );
    }
    let log = Log::read(conn, now)?;
    let activities = db::activities(conn)?;
    let shelf = Shelf::read(conn, &log, &activities)?;
    let sources: Sources = shelf.sources();
    let standings = achievements::update(conn, &sources)?;
    let earned = achievements::all(conn)?;
    let of = |achievement: &Achievement| earned.iter().find(|earned| earned.key == achievement.key);
    let standing = |achievement: &Achievement| {
        standings.iter().find(|standing| standing.achievement.key == achievement.key)
    };
    let json = |achievement: &Achievement| {
        let progress = standing(achievement).and_then(|standing| standing.progress.as_ref());
        one_json(achievement, of(achievement), progress, &shelf)
    };
    let mut secrets = 0;
    let mut groups = Vec::new();
    for group in GROUPS {
        let mut shown = Vec::new();
        for achievement in group.all {
            match of(achievement) {
                Some(_) => shown.push(json(achievement)),
                None if achievement.secret => secrets += i64::from(log.first_day().is_some()),
                // One without a source in the log isn't there at all.
                None if standing(achievement).is_some() => shown.push(json(achievement)),
                None => {}
            }
        }
        if !shown.is_empty() {
            groups.push(json!({ "key": group.key, "name": group.name, "achievements": shown }));
        }
    }
    let known: Vec<_> = earned.iter().filter_map(Earned::achievement).collect();
    let nearest: Vec<&Standing> = achievements::nearest(&standings, &earned);
    Ok(json!({
        "on": true,
        "earned": known.len(),
        "secrets": secrets,
        "latest": known.iter().rev().take(LATEST).map(|achievement| json(achievement)).collect::<Vec<_>>(),
        "nearest": nearest.iter().map(|standing| json(standing.achievement)).collect::<Vec<_>>(),
        "groups": groups,
    }))
}

pub async fn achievements(State(app): State<App>) -> Result<Json<Value>> {
    app.run(|conn, now| Ok(Json(achievements_json(conn, now)?))).await
}

/// Notes achievements a page has shown, so that they are no longer new. Gives
/// back those that still are.
pub async fn seen(State(app): State<App>, Body(fields): Body) -> Result<Json<Value>> {
    let keys = keys(fields, "Send a list of keys, such as [\"title:100\"].")?;
    app.run(move |conn, now| {
        achievements::mark_seen(conn, now, &keys)?;
        let log = Log::read(conn, now)?;
        let activities = db::activities(conn)?;
        let shelf = Shelf::read(conn, &log, &activities)?;
        Ok(Json(json!({ "achievements_new": new_json(conn, &shelf)? })))
    })
    .await
}
