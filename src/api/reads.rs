//! The calls that only read.

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::State;
use chrono::{DateTime, Days, Duration, NaiveDate, Utc};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{Value, json};

use super::series::Period;
use super::titles::Shelf;
use super::{App, Params, Part, achievements, plans, speed};
use crate::days::{Calendar, week_start};
use crate::entries::{self, local_text};
use crate::error::{Error, Result};
use crate::fields::{day_in_address, need};
use crate::goals::Goal;
use crate::model::{Activity, Entry, GoalKind};
use crate::progress::{pace, progress, streak_text};
use crate::speed::of_entry;
use crate::totals::Log;
use crate::{colours, db, heading, milestones, model, rest};

/// The most days `/history` answers with.
const MOST_DAYS: i64 = 400;

fn moment(calendar: &Calendar, at: DateTime<Utc>) -> String {
    local_text(at, calendar.offset_at(at))
}

/// Time by activity, in the order pages show them.
pub fn by_activity(seconds: &BTreeMap<String, i64>, activities: &[Activity]) -> Vec<Value> {
    activities
        .iter()
        .filter_map(|activity| {
            let seconds = seconds.get(&activity.id).filter(|seconds| **seconds > 0)?;
            Some(json!({
                "id": activity.id,
                "name": activity.name,
                "colour": activity.colour,
                "seconds": seconds,
            }))
        })
        .collect()
}

/// The entries of a day. `counted` is what each one adds to it.
fn entries_of(log: &Log, activities: &[Activity], shelf: &Shelf, day: NaiveDate) -> Vec<Value> {
    let entries = log.entries_on(day);
    let answer = |(entry, counted): &(&Entry, i64)| {
        let mut answer = entries::json(entry, activities, log.now);
        answer["counted"] = json!(counted);
        answer
    };
    let mut answers: Vec<_> = entries.iter().map(answer).collect();
    shelf.mark_entries(answers.iter_mut().zip(entries.iter().map(|(entry, _)| *entry)));
    answers
}

pub async fn today(State(app): State<App>) -> Result<Json<Value>> {
    app.run(|conn, now| {
        let log = Log::read(conn, now)?;
        let activities = db::activities(conn)?;
        let shelf = Shelf::read(conn, &log, &activities)?;
        let timer = log.timer().map(|timer| {
            let mut answer = entries::json(timer, &activities, now);
            shelf.mark_entries([(&mut answer, timer)]);
            answer
        });
        let today = log.today;
        let total = log.day(today);
        let goal = log.target(GoalKind::DailyMinutes, None, today).map(|target| {
            let progress = progress(&log, GoalKind::DailyMinutes, None, target);
            json!({
                "kind": GoalKind::DailyMinutes,
                "target": target,
                "reached": progress.reached,
                "reached_at": log.reached_at(today, target).map(|at| moment(&log.calendar, at)),
                "left": progress.left,
                "text": progress.text,
            })
        });
        let titles = shelf.on_today();
        let colours = match titles.first() {
            Some(title) => title["colours"].clone(),
            None => json!(colours::own()),
        };
        Ok(Json(json!({
            "day": today,
            "now": moment(&log.calendar, now),
            "ends_at": moment(&log.calendar, log.calendar.day_start(today + Days::new(1))),
            "first_day": log.first_day(),
            "seconds": total.seconds,
            "goal": goal,
            "plans": shelf.plans_today(conn)?,
            "week": week_json(&log),
            "streak": streak_json(&log),
            "steps": crate::habits::shades(&log).seconds,
            "cards": total.cards,
            "characters": total.characters,
            "cards_mined": total.cards_mined,
            "activities": by_activity(&total.activities, &activities),
            "colours": colours,
            "titles": titles,
            "entries": entries_of(&log, &activities, &shelf, today),
            "timer": timer,
            "milestones_new": new_milestones(conn, &log)?,
            "achievements_new": achievements::new_json(conn, &shelf)?,
        })))
    })
    .await
}

/// This week, against its goal and against earlier weeks.
fn week_json(log: &Log) -> Value {
    let monday = week_start(log.today);
    let week = log.sum(monday, log.today);
    let target = log.target(GoalKind::WeeklyMinutes, None, log.today);
    let progress = target.map(|target| progress(log, GoalKind::WeeklyMinutes, None, target));
    json!({
        "from": monday,
        "seconds": week.seconds,
        "target": target,
        "percent": target.map(|target| week.seconds * 100 / (target * 60)),
        "left": progress.as_ref().map(|progress| progress.left),
        "a_day": progress.as_ref().and_then(|progress| progress.a_day),
        "text": progress.map(|progress| progress.text),
        "days_at_goal": week.days_at_goal,
        "same_point_last_week":
            log.seconds_at_same_point(monday - Days::new(7), monday - Days::new(1), monday),
        "pace": pace(log),
    })
}

fn streak_json(log: &Log) -> Value {
    let streak = log.streak();
    json!({
        "days": streak.days,
        "includes_today": streak.includes_today,
        "longest": streak.longest,
        "at_goal_last_30": streak.at_goal_last_30,
        "goal_days_last_30": log.goal_days(log.today - Days::new(29), log.today),
        "rest_today": streak.rest_today,
        "text": streak_text(&streak),
    })
}

/// Milestones no page has shown yet. Notes those that were reached since the
/// last call.
fn new_milestones(conn: &Connection, log: &Log) -> Result<Vec<Value>> {
    milestones::update(conn, log)?;
    let new = milestones::all(conn)?.into_iter().filter(|milestone| !milestone.seen);
    let mut new: Vec<_> = new.map(|milestone| milestone.json(&log.calendar)).collect();
    mark_finished(conn, log, &mut new)?;
    Ok(new)
}

/// Milestones for a finished title get the ID and the cover of that title.
fn mark_finished(conn: &Connection, log: &Log, milestones: &mut [Value]) -> Result<()> {
    let id =
        |milestone: &Value| milestone["key"].as_str().and_then(milestones::finished_title).map(str::to_owned);
    if !milestones.iter().any(|milestone| id(milestone).is_some()) {
        return Ok(());
    }
    let activities = db::activities(conn)?;
    let shelf = Shelf::read(conn, log, &activities)?;
    for milestone in milestones {
        if let Some(id) = id(milestone) {
            shelf.mark_id(milestone, &id);
        }
    }
    Ok(())
}

pub async fn milestones(State(app): State<App>) -> Result<Json<Value>> {
    app.run(|conn, now| Ok(Json(milestones_json(conn, now)?))).await
}

/// Every milestone reached, and the next ones.
pub fn milestones_json(conn: &Connection, now: DateTime<Utc>) -> Result<Value> {
    let log = Log::read(conn, now)?;
    milestones::update(conn, &log)?;
    let all = milestones::all(conn)?;
    let mut reached: Vec<_> = all
        .iter()
        .rev()
        .map(|milestone| {
            let mut answer = milestone.json(&log.calendar);
            answer["new"] = (!milestone.seen).into();
            answer
        })
        .collect();
    mark_finished(conn, &log, &mut reached)?;
    Ok(json!({ "reached": reached, "next": milestones::next(&log, &all) }))
}

fn day_total(log: &Log, activities: &[Activity], day: NaiveDate) -> Value {
    let total = log.day(day);
    let goal = log
        .target(GoalKind::DailyMinutes, None, day)
        .map(|target| json!({ "target": target, "reached": log.reached(day) }));
    json!({
        "day": day,
        "seconds": total.seconds,
        "goal": goal,
        "rest": log.is_rest(day),
        "cards": total.cards,
        "characters": total.characters,
        "cards_mined": total.cards_mined,
        "activities": by_activity(&total.activities, activities),
        "sources": total.sources,
    })
}

pub async fn day(State(app): State<App>, Part(day): Part) -> Result<Json<Value>> {
    let day = day_in_address(&day)?;
    app.run(move |conn, now| {
        let log = Log::read(conn, now)?;
        let activities = db::activities(conn)?;
        let mut answer = day_total(&log, &activities, day);
        let start = log.calendar.day_start(day);
        let hours = log.hours(day).into_iter().map(|(hour, time)| {
            json!({
                "hour": hour,
                "start": moment(&log.calendar, start + Duration::hours(hour)),
                "seconds": time.values().sum::<i64>(),
                "activities": by_activity(&time, &activities),
            })
        });
        answer["hours"] = hours.collect();
        answer["speed"] = speed::of_day(&log, &activities, day).into();
        let shelf = Shelf::read(conn, &log, &activities)?;
        let mut entries = entries_of(&log, &activities, &shelf, day);
        for (answer, (entry, _)) in entries.iter_mut().zip(log.entries_on(day)) {
            answer["speed"] = json!(of_entry(entry, &activities));
        }
        answer["entries"] = entries.into();
        Ok(Json(answer))
    })
    .await
}

pub async fn history(State(app): State<App>, Params(mut params): Params) -> Result<Json<Value>> {
    let (from, to) = (params.day("from")?, params.day("to")?);
    params.finish()?;
    let from = need(from, "from", "Send the first day, such as from=2026-12-01.")?;
    let to = need(to, "to", "Send the last day, such as to=2026-12-18.")?;
    if to < from {
        return Err(Error::field("to", "“to” is before “from”. Swap them."));
    }
    let days = (to - from).num_days() + 1;
    if days > MOST_DAYS {
        return Err(Error::field(
            "from",
            format!("That is {days} days. Ask for at most {MOST_DAYS} at once."),
        ));
    }
    app.run(move |conn, now| {
        let log = Log::read(conn, now)?;
        let activities = db::activities(conn)?;
        let days: Vec<_> = from
            .iter_days()
            .take_while(|day| *day <= to)
            .map(|day| day_total(&log, &activities, day))
            .collect();
        Ok(Json(json!({ "from": from, "to": to, "days": days })))
    })
    .await
}

/// The most titles `/stats/summary` answers with.
const MOST_TITLES: usize = 50;

pub async fn summary(State(app): State<App>, Params(mut params): Params) -> Result<Json<Value>> {
    let period = Period::take(&mut params)?;
    params.finish()?;
    app.run(move |conn, now| {
        let log = Log::read(conn, now)?;
        let activities = db::activities(conn)?;
        let span = period.span(&log);
        let sum = log.sum(span.from, span.to);
        // Days that haven't come yet don't pull the average down.
        let days = span.days_so_far(log.today);
        let average = |total: i64| if days == 0 { 0 } else { (total as f64 / days as f64).round() as i64 };
        let previous = span.before.map(|(before, end)| {
            let sum = log.sum(before, end);
            json!({
                "from": before,
                "to": end,
                "seconds": sum.seconds,
                "seconds_at_same_point": span.seconds_before_at_same_point(&log),
                "cards": sum.cards,
                "characters": sum.characters,
                "cards_mined": sum.cards_mined,
                "days_with_time": sum.days_with_time,
                "days_at_goal": sum.days_at_goal,
            })
        });
        let titles = log.titles(span.from, span.to);
        let name = |id: &str| activities.iter().find(|activity| activity.id == id).map(|found| &found.name);
        let shown: Vec<_> = titles
            .iter()
            .take(MOST_TITLES)
            .map(|title| {
                json!({
                    "activity": name(&title.activity_id),
                    "activity_id": title.activity_id,
                    "title": title.title,
                    "seconds": title.seconds,
                    "characters": title.characters,
                    "cards_mined": title.cards_mined,
                    "last_day": title.last_day,
                })
            })
            .collect();
        Ok(Json(json!({
            "range": period.range,
            "from": span.from,
            "to": span.to,
            "days": days,
            "seconds": sum.seconds,
            "cards": sum.cards,
            "characters": sum.characters,
            "cards_mined": sum.cards_mined,
            "days_with_time": sum.days_with_time,
            "days_at_goal": sum.days_at_goal,
            "goal_days": log.goal_days(span.from, span.to),
            "average": {
                "seconds": average(sum.seconds),
                "cards": average(sum.cards),
                "characters": average(sum.characters),
            },
            "best_day": sum.best.map(|(day, seconds)| json!({ "day": day, "seconds": seconds })),
            "activities": by_activity(&sum.activities, &activities),
            "titles": shown,
            "titles_in_all": titles.len(),
            "previous": previous,
        })))
    })
    .await
}

pub async fn goals(State(app): State<App>) -> Result<Json<Value>> {
    app.run(|conn, now| Ok(Json(goals_json(conn, now)?))).await
}

/// Every goal: the current ones with how far they are, and the earlier ones.
pub fn goals_json(conn: &Connection, now: DateTime<Utc>) -> Result<Value> {
    let log = Log::read(conn, now)?;
    let activities = db::activities(conn)?;
    let base = |goal: &Goal| {
        let activity = activities.iter().find(|activity| Some(&activity.id) == goal.activity_id.as_ref());
        json!({
            "kind": goal.kind,
            "activity": activity.map(|activity| &activity.name),
            "activity_id": goal.activity_id,
            "target": goal.target,
            "from": goal.effective_from,
        })
    };

    let mut current: Vec<_> = log.goals.iter().filter(|goal| goal.effective_to.is_none()).collect();
    let place = |goal: &Goal| {
        let activity = activities.iter().position(|activity| Some(&activity.id) == goal.activity_id.as_ref());
        (GoalKind::ALL.iter().position(|kind| *kind == goal.kind), activity)
    };
    current.sort_by_key(|goal| place(goal));
    let current: Vec<_> = current
        .into_iter()
        .map(|goal| {
            let progress = progress(&log, goal.kind, goal.activity_id.as_deref(), goal.target);
            let mut answer = base(goal);
            answer["done"] = progress.done.into();
            answer["left"] = progress.left.into();
            answer["reached"] = progress.reached.into();
            answer["a_day"] = progress.a_day.into();
            answer["text"] = progress.text.into();
            answer
        })
        .collect();
    let earlier: Vec<_> = log
        .goals
        .iter()
        .rev()
        .filter_map(|goal| {
            let mut answer = base(goal);
            answer["to"] = json!(goal.effective_to? - Days::new(1));
            Some(answer)
        })
        .collect();
    let best_day = log.first_day().and_then(|first| log.sum(first, log.today).best);
    Ok(json!({
        "day": log.today,
        "goals": current,
        "plans": plans::plans_json(conn, &log, &activities)?,
        "heading": heading::next_numbers(&log),
        "rest_days": rest::spans(rest::days(conn)?),
        "week": week_json(&log),
        "streak": streak_json(&log),
        "best_day": best_day.map(|(day, seconds)| json!({ "day": day, "seconds": seconds })),
        "best_week": log.best_week().map(|(monday, seconds)| json!({ "from": monday, "seconds": seconds })),
        "milestones_new": new_milestones(conn, &log)?,
        "earlier": earlier,
    }))
}

pub async fn activities(State(app): State<App>) -> Result<Json<Value>> {
    let answer = |conn: &mut Connection, _| {
        Ok(Json(json!({ "activities": db::activities(conn)?, "colours": colours::own() })))
    };
    app.run(answer).await
}

/// For whoever has just set Michi up.
const NO_ANKI: &str = "Not connected yet. Set MICHI_ANKI_DIR on the server to the folder with Anki’s collection, \
     then start Michi again.";

pub async fn ingest_status(State(app): State<App>) -> Result<Json<Value>> {
    let no_anki = app.anki.is_none();
    app.run(move |conn, _| {
        let calendar = db::calendar(conn)?;
        let at = |at: Option<DateTime<Utc>>| at.map(|at| moment(&calendar, at));
        let mut sources = Vec::new();
        for &source in model::IngestSource::ALL {
            let last_run = conn
                .prepare_cached(
                    "SELECT started_at, finished_at, added, updated, skipped, ok, error FROM ingest_runs
                     WHERE source = ?1 ORDER BY started_at DESC, id DESC LIMIT 1",
                )?
                .query_row([source], |row| {
                    Ok(json!({
                        "started_at": at(row.get(0)?),
                        "finished_at": at(row.get(1)?),
                        "added": row.get::<_, i64>(2)?,
                        "updated": row.get::<_, i64>(3)?,
                        "skipped": row.get::<_, i64>(4)?,
                        "ok": row.get::<_, Option<bool>>(5)?,
                        "error": row.get::<_, Option<String>>(6)?,
                    }))
                })
                .optional()?;
            let mut answer = conn
                .prepare_cached("SELECT status, last_run_at, detail FROM ingest_sources WHERE name = ?1")?
                .query_row([source], |row| {
                    Ok(json!({
                        "source": source,
                        "status": row.get::<_, String>(0)?,
                        "checked_at": at(row.get(1)?),
                        "detail": row.get::<_, Option<String>>(2)?,
                        "last_run": last_run,
                    }))
                })?;
            if no_anki && source == model::IngestSource::Anki && answer["detail"].is_null() {
                answer["detail"] = json!(NO_ANKI);
            }
            sources.push(answer);
        }
        Ok(Json(json!({ "sources": sources })))
    })
    .await
}
