//! Goals with an end, and rest days. `GET /goals` has both.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::Connection;
use serde_json::{Value, json};

use super::{App, Body, Part};
use crate::entries;
use crate::error::{Error, Result};
use crate::facts::Known;
use crate::fields::{Fields, need, refuse};
use crate::kept::Store;
use crate::lookup::plain;
use crate::model::{Activity, PlanKind, PlanUnit, Status, new_id, utc_text};
use crate::plans::{self, Plan, known_words, note_reached, standing};
use crate::titles::{self, Notes, Said, Title};
use crate::totals::Log;
use crate::{db, rest};

/// The most rest days one call sets.
const MOST_REST: i64 = 366;
/// The longest a note for a rest day can be.
const NOTE: usize = 60;

const TITLE: &str = "Send the ID of a title. GET /api/v1/titles lists them. For one that isn’t there yet, send its name in “title”, and its “activity”.";

/// Every plan with how far it is, the one that ends first at the start.
pub fn plans_json(conn: &Store, log: &Log, activities: &[Activity]) -> Result<Vec<Value>> {
    let all = plans::all(conn)?;
    // Titles take a while to add up, and few plans need them.
    if all.iter().any(|plan| plan.kind == PlanKind::Title) {
        let notes = Notes::read(conn)?;
        let (titles, known) = (conn.titles(log, activities)?, conn.known()?);
        json_of(conn, log, activities, all, &titles, &known, &notes)
    } else {
        json_of(conn, log, activities, all, &[], &Known::default(), &Notes::default())
    }
}

/// The goal to finish a title that still goes on, or `null`.
pub fn plan_of(conn: &Store, log: &Log, activities: &[Activity], title: &Title) -> Result<Value> {
    if !plans::all(conn)?.iter().any(|plan| plan.kind == PlanKind::Title) {
        return Ok(Value::Null);
    }
    let all = plans_json(conn, log, activities)?;
    Ok(all.into_iter().find(|plan| plan["title_id"] == title.id && plan["state"] != "reached").into())
}

/// What the plans ask for today, and those that were done today or could be
/// marked as done.
pub fn of_today(
    conn: &Connection,
    log: &Log,
    activities: &[Activity],
    titles: &[Title],
    known: &Known,
) -> Result<Vec<Value>> {
    let all = plans::all(conn)?;
    if all.is_empty() {
        return Ok(Vec::new());
    }
    let mut all = json_of(conn, log, activities, all, titles, known, &Notes::read(conn)?)?;
    let today = json!(log.today);
    all.retain(|plan| {
        let all_there = plan["kind"] == "title" && plan["state"] == "open" && plan["left"] == 0;
        !plan["today"].is_null() || all_there || plan["reached_on"] == today
    });
    Ok(all)
}

/// Whether time of one activity can be of a title that was expected in the
/// other. GSM and LearnFromGames put every game under visual novels.
fn alike(one: &str, other: &str, activities: &[Activity]) -> bool {
    let plays = |id: &str| {
        activities.iter().any(|activity| {
            activity.id == id
                && (titles::is_games(activity) || activity.builtin.as_deref() == Some("visual_novels"))
        })
    };
    one == other || (plays(one) && plays(other))
}

/// The title of a plan, if it has time in the log. One they hadn't started when
/// they made the plan can come with its name written in another way, or under
/// another name that a site knows. It has to be the only one, and to have begun
/// since: an older one they would have chosen themselves.
fn title_of<'t>(
    plan: &Plan,
    titles: &'t [Title],
    known: &Known,
    said: Option<Said>,
    activities: &[Activity],
) -> Option<&'t Title> {
    let id = plan.title.as_deref()?;
    if let Ok(title) = titles::find(titles, id) {
        return Some(title);
    }
    let said = said?;
    let wanted = plain(said.name);
    let mut like = titles.iter().filter(|title| {
        title.first_day() >= plan.from
            && alike(&title.activity_id, said.activity_id, activities)
            && (title.names.iter().any(|name| plain(&name.name) == wanted)
                || known.told_apart(title).1.iter().any(|name| plain(name) == wanted))
    });
    like.next().filter(|_| !wanted.is_empty() && like.next().is_none())
}

fn json_of(
    conn: &Connection,
    log: &Log,
    activities: &[Activity],
    mut all: Vec<Plan>,
    titles: &[Title],
    known: &Known,
    notes: &Notes,
) -> Result<Vec<Value>> {
    let words = known_words(conn)?.unwrap_or(0);
    let json = |plan: &mut Plan| {
        note_reached(conn, plan, words, log.today)?;
        let said = plan.title.as_deref().and_then(|id| notes.said(id));
        let title = title_of(plan, titles, known, said, activities);
        let length = match plan.unit {
            Some(PlanUnit::Characters) => title
                .and_then(|title| known.length(title, activities))
                .map(|(length, _)| length)
                .or(said.and_then(|said| said.length)),
            _ => plan.length,
        };
        let activity = activities.iter().find(|activity| Some(&activity.id) == plan.activity_id.as_ref());
        let title_activity =
            title.map(|title| title.activity_id.as_str()).or(said.map(|said| said.activity_id));
        let mut answer = json!({
            "id": plan.id,
            "kind": plan.kind,
            "activity": activity.map(|activity| &activity.name),
            "activity_id": plan.activity_id,
            "title": title.map(|title| title.name.as_str()).or(said.map(|said| said.name)),
            "title_id": title.map(|title| &title.id).or(plan.title.as_ref()),
            "title_activity_id": title_activity,
            "title_type": title.and_then(|title| known.told_apart(title).0),
            "started": title.is_some(),
            "cover": title.map(|title| known.cover_json(title)),
            "of_title": title.map(|title| json!({
                "status": title.mark.map(|mark| mark.status),
                "status_day": title.mark.map(|mark| mark.day),
                "last_day": title.last_day(),
                "seconds": title.seconds(),
                "characters": title.characters(),
                "length": known.length(title, activities).map(|(length, _)| length),
            })),
            "from": plan.from,
            "to": plan.to,
        });
        let standing = json!(standing(plan, log, title, length, words));
        for (name, value) in standing.as_object().into_iter().flatten() {
            answer[name] = value.clone();
        }
        Ok(answer)
    };
    all.iter_mut().map(json).collect()
}

fn one_json(conn: &Store, now: DateTime<Utc>, id: &str) -> Result<Value> {
    let log = conn.log(now)?;
    let all = plans_json(conn, &log, &db::activities(conn)?)?;
    all.into_iter().find(|plan| plan["id"] == id).ok_or_else(no_such_plan)
}

fn no_such_plan() -> Error {
    Error::not_found(
        "There is no goal with an end that has this ID. GET /api/v1/goals lists them in “plans”.",
    )
}

/// A last day that can still be reached, and that comes after the first.
fn check_days(from: NaiveDate, to: NaiveDate, today: NaiveDate) -> Result<()> {
    if to < today {
        return Err(Error::field("to", "“to” is over already. Send today or a later day."));
    }
    if to < from {
        return Err(Error::field("to", "“to” is before “from”. Swap them."));
    }
    Ok(())
}

/// More words than they know now, or there would be nothing to do.
fn check_words(conn: &Connection, kind: PlanKind, target: Option<i64>) -> Result<()> {
    if kind != PlanKind::KnownWords {
        return Ok(());
    }
    let Some(known) = known_words(conn)? else {
        return Err(Error::field(
            "kind",
            "Michi doesn’t know the words on your cards yet. They come with a reading of Anki, and need the dictionary.",
        ));
    };
    if target.is_some_and(|target| target <= known) {
        return Err(Error::field("target", format!("You know {known} words now. Send a higher number.")));
    }
    Ok(())
}

pub(super) async fn add(State(app): State<App>, Body(mut fields): Body) -> Result<(StatusCode, Json<Value>)> {
    let kinds: Vec<_> = PlanKind::ALL.iter().map(|kind| kind.as_str()).collect();
    let kinds = format!("Send one of {}.", kinds.join(", "));
    let kind = need(fields.text("kind", 100)?, "kind", &kinds)?;
    let kind = PlanKind::parse(&kind).ok_or_else(|| refuse("kind", &kind.into(), &kinds))?;
    let target = fields.whole("target", kind.targets())?;
    let (activity, id) = (fields.text("activity", 200)?, fields.text("title_id", 100)?);
    let name = fields.text("title", 300)?.filter(|name| !name.is_empty());
    let (unit, length) = unit_and_length(&mut fields)?;
    let (from, to) = (fields.day("from")?, fields.day("to")?);
    fields.finish()?;
    let to = need(to, "to", "Send the last day, such as 2027-03-01.")?;
    let refuse_extra = |there: bool, name: &str, why: &str| {
        if there { Err(Error::field(name, format!("{why} Leave “{name}” out."))) } else { Ok(()) }
    };
    if kind == PlanKind::Title {
        if name.is_none() {
            need(id.as_ref(), "title_id", TITLE)?;
        }
        refuse_extra(name.is_some() && id.is_some(), "title", "“title_id” says which one it is.")?;
        refuse_extra(activity.is_some() && id.is_some(), "activity", "“title_id” says which one it is.")?;
        if name.is_some() {
            need(activity.as_ref(), "activity", "Send what the title is, such as Visual novels.")?;
        }
        refuse_extra(target.is_some(), "target", "The length of the title is the target: send “length”.")?;
    } else {
        need(target, "target", "Send a number in the unit of the goal.")?;
        for (there, field) in [
            (id.is_some(), "title_id"),
            (name.is_some(), "title"),
            (unit.is_some(), "unit"),
            (length.is_some(), "length"),
        ] {
            refuse_extra(there, field, "Only a goal of the kind “title” is about one.")?;
        }
        let one_activity = activity.is_some() && kind != PlanKind::Minutes;
        refuse_extra(one_activity, "activity", "Only time can be for one activity.")?;
    }
    refuse_extra(from.is_some() && !kind.counts_from(), "from", "This kind counts everything so far.")?;
    app.run(move |conn, now| {
        let today = db::calendar(conn)?.day_of(now);
        let from = from.unwrap_or(today);
        check_days(from, to, today)?;
        check_words(conn, kind, target)?;
        let tx = conn.unchecked_transaction()?;
        let (activity, title) = if kind == PlanKind::Title {
            let sent = Wish { id, name: name.zip(activity), unit, length };
            (None, Some(wish(conn, now, sent, None)?))
        } else {
            (activity.map(|activity| entries::find_activity(&tx, &activity)).transpose()?, None)
        };
        let unit = title.as_ref().map(|(_, unit, _)| *unit);
        let length = title.as_ref().and_then(|(_, _, length)| *length);
        let plan = Plan {
            id: new_id(),
            kind,
            target,
            activity_id: activity.map(|activity| activity.id),
            title: title.map(|(id, _, _)| id),
            unit,
            length,
            from,
            to,
            reached_on: None,
        };
        plans::put(&tx, &plan, &utc_text(now))?;
        tx.commit()?;
        Ok((StatusCode::CREATED, Json(one_json(conn, now, &plan.id)?)))
    })
    .await
}

/// What was sent about the title to finish.
struct Wish {
    id: Option<String>,
    /// For one that has no time in the log yet, with what it is.
    name: Option<(String, String)>,
    unit: Option<PlanUnit>,
    length: Option<i64>,
}

const UNITS: &str = "Send characters, minutes or episodes.";

/// The fields `unit` and `length`. The length is checked by [`check_length`],
/// once the unit is known for sure.
fn unit_and_length(fields: &mut Fields) -> Result<(Option<PlanUnit>, Option<i64>)> {
    let unit = fields.text("unit", 20)?;
    let unit = unit.map(|sent| PlanUnit::parse(&sent).ok_or_else(|| refuse("unit", &sent.into(), UNITS)));
    Ok((unit.transpose()?, fields.whole("length", 1..=100_000_000)?))
}

fn check_length(unit: PlanUnit, length: Option<i64>) -> Result<()> {
    let lengths = unit.lengths();
    match length.filter(|length| !lengths.contains(length)) {
        Some(length) => {
            let what = format!("Send a whole number of {} from 1 to {}.", unit.as_str(), lengths.end());
            Err(refuse("length", &length.into(), &what))
        }
        None => Ok(()),
    }
}

/// Finds the title, or notes the one to come, and keeps its length where that
/// belongs. Gives the ID, the unit, and the length that the plan keeps.
fn wish(
    conn: &Store,
    now: DateTime<Utc>,
    sent: Wish,
    except: Option<&str>,
) -> Result<(String, PlanUnit, Option<i64>)> {
    let (log, activities) = (conn.log(now)?, db::activities(conn)?);
    let all = conn.titles(&log, &activities)?;
    let field = if sent.id.is_some() { "title_id" } else { "title" };
    let found = match (&sent.id, &sent.name) {
        (Some(id), _) => {
            Some(titles::find(&all, id).map_err(|error| Error { field: Some(field.into()), ..error })?)
        }
        (None, Some((name, activity))) => {
            let activity = entries::find_activity(conn, activity)?;
            if activity.builtin.as_deref() == Some("anki") {
                return Err(Error::field("activity", "Time from Anki has no titles. Send another activity."));
            }
            titles::named(&all, &activity.id, name)
        }
        (None, None) => return Err(need::<()>(None, "title_id", TITLE).unwrap_err()),
    };
    if let Some(title) = found {
        let over = match title.mark.map(|mark| mark.status) {
            Some(Status::Finished) => Some("finished already"),
            Some(Status::Dropped) => Some("dropped"),
            _ => None,
        };
        if let Some(over) = over {
            let message = format!("“{}” is {over}. Choose another title, or change its status.", title.name);
            return Err(Error::field(field, message));
        }
    }
    let (id, activity_id) = match (found, sent.name) {
        (Some(title), _) => {
            titles::note(conn, now, &title.id, &title.activity_id, &title.name)?;
            (title.id.clone(), title.activity_id.clone())
        }
        (None, Some((name, activity))) => {
            let activity = entries::find_activity(conn, &activity)?;
            (titles::expect(conn, now, &activity, &name)?, activity.id)
        }
        (None, None) => unreachable!("one of them was needed above"),
    };
    let same = |plan: &&Plan| {
        let ids = found.map(Title::ids).unwrap_or_else(|| vec![id.as_str()]);
        Some(plan.id.as_str()) != except
            && plan.to >= log.today
            && plan.title.as_deref().is_some_and(|title| ids.contains(&title))
    };
    if let Some(plan) = plans::all(conn)?.iter().find(same) {
        let message =
            format!("There is a goal to finish this title by {} already. Change that one.", plan.to);
        return Err(Error { field: Some(field.into()), ..Error::conflict(message) });
    }
    let activity = activities.iter().find(|activity| activity.id == activity_id);
    let unit = sent.unit.unwrap_or(match activity {
        Some(activity) if titles::is_games(activity) => PlanUnit::Minutes,
        activity => PlanUnit::usual(activity.and_then(|activity| activity.builtin.as_deref())),
    });
    check_length(unit, sent.length)?;
    let kept = keep_length(conn, now, &id, unit, sent.length)?;
    Ok((id, unit, kept))
}

/// Characters go to the title, where its page has them too. The rest stays with
/// the plan.
fn keep_length(
    conn: &Connection,
    now: DateTime<Utc>,
    title: &str,
    unit: PlanUnit,
    length: Option<i64>,
) -> Result<Option<i64>> {
    match (unit, length) {
        (PlanUnit::Characters, Some(length)) => {
            titles::set_length(conn, now, title, length)?;
            Ok(None)
        }
        (PlanUnit::Characters, None) => Ok(None),
        (_, length) => Ok(length),
    }
}

pub(super) async fn change(
    State(app): State<App>,
    Part(id): Part,
    Body(mut fields): Body,
) -> Result<Json<Value>> {
    app.run(move |conn, now| {
        let mut plan = plans::one(conn, &id)?.ok_or_else(no_such_plan)?;
        if fields.is_empty() {
            return Err(Error::new(
                StatusCode::BAD_REQUEST,
                "Nothing was sent to change. Send “target”, “from” or “to”, or “length”, “unit” or “title_id” for a title.",
            ));
        }
        let target = fields.whole("target", plan.kind.targets())?;
        let (from, to) = (fields.day("from")?, fields.day("to")?);
        let (unit, length) = unit_and_length(&mut fields)?;
        let id_of_title = fields.text("title_id", 100)?;
        fields.finish()?;
        if target.is_some() && plan.kind == PlanKind::Title {
            return Err(Error::field("target", "The length of the title is the target: send “length”."));
        }
        for (there, field) in
            [(unit.is_some(), "unit"), (length.is_some(), "length"), (id_of_title.is_some(), "title_id")]
        {
            if there && plan.kind != PlanKind::Title {
                let message = format!("Only a goal of the kind “title” has a “{field}”. Leave it out.");
                return Err(Error::field(field, message));
            }
        }
        if from.is_some() && !plan.kind.counts_from() {
            return Err(Error::field("from", "This kind counts everything so far. Leave “from” out."));
        }
        let today = db::calendar(conn)?.day_of(now);
        if target.is_some_and(|target| Some(target) != plan.target) {
            check_words(conn, plan.kind, target)?;
            plan.reached_on = None;
        }
        plan.target = target.or(plan.target);
        plan.from = from.unwrap_or(plan.from);
        // Another target alone is fine for one whose end is over.
        check_days(plan.from, to.unwrap_or(plan.to.max(today)), today)?;
        plan.to = to.unwrap_or(plan.to);
        if plan.to < plan.from {
            return Err(Error::field(
                "from",
                "“from” is after its last day. Send an earlier day, or another “to”.",
            ));
        }
        let tx = conn.unchecked_transaction()?;
        if id_of_title.is_some() {
            // It turned out to have another name, so it is that title now.
            let sent = Wish { id: id_of_title, name: None, unit: unit.or(plan.unit), length: None };
            plan.title = Some(wish(conn, now, sent, Some(&plan.id))?.0);
        }
        if let (Some(old), Some(title)) = (plan.unit, plan.title.as_deref()) {
            let new = unit.unwrap_or(old);
            check_length(new, length)?;
            // A number of episodes is no number of minutes.
            let sent = length.or(plan.length.filter(|_| new == old));
            if new == PlanUnit::Characters && length.is_some() {
                name_title(conn, now, title)?;
            }
            plan.length = keep_length(&tx, now, title, new, sent)?;
            plan.unit = Some(new);
        }
        plans::put(&tx, &plan, &utc_text(now))?;
        tx.commit()?;
        Ok(Json(one_json(conn, now, &id)?))
    })
    .await
}

/// Gives a title a row, if it has none: a goal from before had none made.
fn name_title(conn: &Store, now: DateTime<Utc>, id: &str) -> Result<()> {
    let log = conn.log(now)?;
    let all = conn.titles(&log, &db::activities(conn)?)?;
    if let Ok(title) = titles::find(&all, id) {
        titles::note(conn, now, &title.id, &title.activity_id, &title.name)?;
    }
    Ok(())
}

/// Answers with what was there, so that it can be added again.
pub(super) async fn delete(State(app): State<App>, Part(id): Part) -> Result<Json<Value>> {
    app.run(move |conn, now| {
        let plan = one_json(conn, now, &id)?;
        plans::delete(conn, &id)?;
        Ok(Json(plan))
    })
    .await
}

/// Makes days rest days, or ordinary ones again.
pub(super) async fn rest(State(app): State<App>, Body(mut fields): Body) -> Result<Json<Value>> {
    let (from, to) = (fields.day("from")?, fields.day("to")?);
    let (on, note) = (fields.yes_no("rest")?.unwrap_or(true), fields.text("note", NOTE)?);
    fields.finish()?;
    let from = need(from, "from", "Send the first day, such as 2026-12-31.")?;
    let to = to.unwrap_or(from);
    if to < from {
        return Err(Error::field("to", "“to” is before “from”. Swap them."));
    }
    let days = (to - from).num_days() + 1;
    if days > MOST_REST {
        return Err(Error::field("to", format!("That is {days} days. Send at most {MOST_REST} at once.")));
    }
    if !on && note.is_some() {
        return Err(Error::field("note", "A day that is no rest day has no note. Leave “note” out."));
    }
    app.run(move |conn, _| {
        let tx = conn.transaction()?;
        rest::set(&tx, from, to, on.then(|| note.as_deref().unwrap_or("")))?;
        tx.commit()?;
        Ok(Json(json!({ "rest_days": rest::spans(rest::days(conn)?) })))
    })
    .await
}
