//! `/stats/habits`: when they study, the most there has been, and each day of
//! a year. One call for all three, so that a page adds the log up once.

use axum::Json;
use axum::extract::State;
use chrono::{Datelike, NaiveDate};
use serde_json::{Value, json};

use super::titles::Shelf;
use super::{App, Params};
use crate::db;
use crate::entries;
use crate::error::{Error, Result};
use crate::fields::refuse;
use crate::habits::{self, Bests, When};
use crate::model::{Activity, GoalKind};
use crate::spans::period;
use crate::totals::Log;

fn when_json(when: &When) -> Value {
    let hours = when.hours.iter().map(|(hour, days)| {
        json!({
            "hour": hour,
            "seconds": days.map(|cell| cell.seconds.round() as i64),
            "days": days.map(|cell| cell.days),
        })
    });
    json!({ "weekdays": when.weekdays, "steps": when.steps, "hours": hours.collect::<Vec<_>>() })
}

fn bests_json(log: &Log, bests: &Bests, activities: &[Activity], shelf: &Shelf) -> Value {
    let day = |best: Option<(NaiveDate, i64)>, what: &str| {
        best.map(|(day, most)| {
            let mut answer = json!({ "day": day });
            answer[what] = json!(most);
            answer
        })
    };
    let stretch = |best: Option<(NaiveDate, i64)>, range: &str| {
        let (first, seconds) = best?;
        let (from, to) = period(range, first)?;
        Some(json!({ "from": from, "to": to, "seconds": seconds }))
    };
    let session = bests.session.map(|(entry, day, counted)| {
        let mut answer = entries::json(entry, activities, log.now);
        answer["day"] = json!(day);
        answer["counted"] = json!(counted);
        shelf.mark_entries([(&mut answer, entry)]);
        answer
    });
    json!({
        "session": session,
        "time": day(bests.seconds, "seconds"),
        "characters": day(bests.characters, "characters"),
        "cards": day(bests.cards, "cards"),
        "week": stretch(bests.week, "week"),
        "month": stretch(bests.month, "month"),
    })
}

/// Every day of a year, up to today.
fn year_json(log: &Log, year: i32) -> Option<Value> {
    let (first, last) = period("year", NaiveDate::from_yo_opt(year, 1)?)?;
    let shades = habits::shades(log);
    let days = first.iter_days().take_while(|day| *day <= last.min(log.today)).map(|day| {
        let total = log.day(day);
        let at_goal = [
            ("seconds", GoalKind::DailyMinutes, total.seconds / 60),
            ("characters", GoalKind::DailyCharacters, total.characters),
            ("cards", GoalKind::DailyCards, total.cards),
        ]
        .into_iter()
        .filter(|(_, kind, done)| log.target(*kind, None, day).is_some_and(|target| *done >= target))
        .map(|(what, ..)| what);
        json!({
            "day": day,
            "seconds": total.seconds,
            "characters": total.characters,
            "cards": total.cards,
            "at_goal": at_goal.collect::<Vec<_>>(),
        })
    });
    Some(json!({
        "year": year,
        "first_year": log.first_day().map_or(log.today.year(), |day| day.year()).min(log.today.year()),
        "last_year": log.today.year(),
        "steps": { "seconds": shades.seconds, "characters": shades.characters, "cards": shades.cards },
        "days": days.collect::<Vec<_>>(),
    }))
}

pub async fn habits(State(app): State<App>, Params(mut params): Params) -> Result<Json<Value>> {
    let (from, to) = (params.day("from")?, params.day("to")?);
    let year = params.text("year", 10)?;
    params.finish()?;
    if let (Some(from), Some(to)) = (from, to)
        && to < from
    {
        return Err(Error::field("to", "“to” is before “from”. Swap them."));
    }
    let year = match year {
        None => None,
        Some(year) => {
            let number = year.parse().ok().filter(|number| (1970..=9998).contains(number));
            Some(number.ok_or_else(|| refuse("year", &year.into(), "Send a year, such as year=2026."))?)
        }
    };
    app.run(move |conn, now| {
        let log = Log::read(conn, now)?;
        let activities = db::activities(conn)?;
        let shelf = Shelf::read(conn, &log, &activities)?;
        let last = to.unwrap_or(log.today);
        let first = from.unwrap_or_else(|| log.first_day().unwrap_or(last).min(last));
        let when = habits::when(&log, first, last);
        let bests = habits::bests(&log, from, to);
        let mut answer = json!({
            "from": first,
            "to": last,
            "when": when.as_ref().map(when_json),
            "bests": bests_json(&log, &bests, &activities, &shelf),
        });
        if let Some(year) = year {
            answer["year"] = json!(year_json(&log, year));
        }
        Ok(Json(answer))
    })
    .await
}
