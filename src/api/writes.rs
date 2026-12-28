//! The calls that change something.

use std::io::Write;

use axum::extract::multipart::MultipartError;
use axum::extract::{DefaultBodyLimit, FromRequest, Multipart, Request, State};
use axum::http::{StatusCode, header};
use axum::{Extension, Json};
use rusqlite::{Connection, params};
use serde_json::{Value, json};

use super::{App, Body, Part, reads};
use crate::access::Caller;
use crate::db;
use crate::entries;
use crate::error::{Error, Result};
use crate::fields::{Fields, need, refuse};
use crate::ingest::{self, Batch, Payload};
use crate::model::{Activity, Entry, GoalKind, IngestSource};
use crate::{goals, milestones};

/// The largest file `/ingest/{source}` takes.
const UPLOAD_LIMIT: usize = 50 << 20;

type Answer = Result<(StatusCode, Json<Value>)>;

fn answer(conn: &Connection, status: StatusCode, entry: &Entry) -> Answer {
    // A timer that was just started has run for no time yet.
    let json = entries::json(entry, &db::activities(conn)?, entry.updated_at);
    Ok((status, Json(json)))
}

pub async fn add_entry(
    State(app): State<App>,
    Extension(caller): Extension<Caller>,
    Body(fields): Body,
) -> Answer {
    app.run(move |conn, now| {
        let (new, entry) = entries::add(conn, now, caller.device_id, fields)?;
        answer(conn, if new { StatusCode::CREATED } else { StatusCode::OK }, &entry)
    })
    .await
}

pub async fn change_entry(State(app): State<App>, Part(id): Part, Body(fields): Body) -> Answer {
    app.run(move |conn, now| answer(conn, StatusCode::OK, &entries::change(conn, now, &id, fields)?)).await
}

pub async fn delete_entry(State(app): State<App>, Part(id): Part) -> Answer {
    app.run(move |conn, now| answer(conn, StatusCode::OK, &entries::delete(conn, now, &id)?)).await
}

pub async fn restore_entry(State(app): State<App>, Part(id): Part) -> Answer {
    app.run(move |conn, now| answer(conn, StatusCode::OK, &entries::restore(conn, now, &id)?)).await
}

pub async fn start_timer(
    State(app): State<App>,
    Extension(caller): Extension<Caller>,
    Body(fields): Body,
) -> Answer {
    app.run(move |conn, now| {
        answer(conn, StatusCode::CREATED, &entries::start_timer(conn, now, caller.device_id, fields)?)
    })
    .await
}

pub async fn stop_timer(State(app): State<App>, Body(fields): Body) -> Answer {
    app.run(move |conn, now| answer(conn, StatusCode::OK, &entries::stop_timer(conn, now, fields)?)).await
}

/// Sets the goals that were sent and leaves the others alone. All of them or,
/// if one can't be read, none.
pub async fn set_goals(State(app): State<App>, Body(mut fields): Body) -> Result<Json<Value>> {
    let sent = fields.list("goals")?;
    fields.finish()?;
    let sent = need(sent, "goals", "Send a list, such as [{\"kind\": \"daily_minutes\", \"target\": 120}].")?;
    app.run(move |conn, now| {
        let today = db::calendar(conn)?.day_of(now);
        let tx = conn.transaction()?;
        for goal in sent {
            let mut fields = Fields::from_item(goal, "goals")?;
            let kinds: Vec<_> = GoalKind::ALL.iter().map(|kind| kind.as_str()).collect();
            let kinds = format!("Send one of {}.", kinds.join(", "));
            let kind = need(fields.text("kind", 100)?, "kind", &kinds)?;
            let kind = GoalKind::parse(&kind).ok_or_else(|| refuse("kind", &kind.into(), &kinds))?;
            let activity = fields.text("activity", 200)?;
            let end = fields.is_null("target");
            let target = fields.whole("target", kind.targets())?;
            fields.finish()?;
            if !end {
                need(target, "target", "Send a number, or null to end the goal.")?;
            }
            if activity.is_some() && !kind.takes_activity() {
                return Err(Error::field(
                    "activity",
                    format!("A {} goal is for all Japanese. Leave “activity” out.", kind.as_str()),
                ));
            }
            let activity = activity.map(|activity| entries::find_activity(&tx, &activity)).transpose()?;
            let activity_id = activity.as_ref().map(|activity| activity.id.as_str());
            goals::set(&tx, kind, activity_id, target, today, now)?;
        }
        tx.commit()?;
        Ok(Json(reads::goals_json(conn, now)?))
    })
    .await
}

/// The keys a page sends. `how` says what they look like.
pub fn keys(mut fields: Fields, how: &str) -> Result<Vec<String>> {
    let sent = fields.list("keys")?;
    fields.finish()?;
    let key = |key: &Value| key.as_str().map(str::to_owned).ok_or_else(|| refuse("keys", key, how));
    need(sent, "keys", how)?.iter().map(key).collect()
}

/// Notes milestones a page has shown, so that they are no longer new.
pub async fn milestones_seen(State(app): State<App>, Body(fields): Body) -> Result<Json<Value>> {
    let keys = keys(fields, "Send a list of keys, such as [\"streak:7\"].")?;
    app.run(move |conn, now| {
        milestones::mark_seen(conn, now, &keys)?;
        Ok(Json(reads::milestones_json(conn, now)?))
    })
    .await
}

/// The name in a request, if it is one nothing else has.
fn free_name(name: Option<String>, all: &[Activity], own_id: Option<&str>) -> Result<Option<String>> {
    let Some(name) = name else { return Ok(None) };
    if name.is_empty() {
        return Err(Error::field("name", "“name” is empty. Send a name, such as “Podcasts”."));
    }
    let taken =
        all.iter().find(|other| Some(other.id.as_str()) != own_id && other.name.eq_ignore_ascii_case(&name));
    match taken {
        None => Ok(Some(name)),
        Some(other) => {
            let what = if other.archived { "It is archived: bring it back" } else { "Choose another name" };
            let message = format!("There is already an activity “{}”. {what}.", other.name);
            Err(Error { field: Some("name".into()), ..Error::conflict(message) })
        }
    }
}

pub async fn add_activity(State(app): State<App>, Body(mut fields): Body) -> Answer {
    let (name, colour) = (fields.text("name", 60)?, fields.whole("colour", 0..=7)?);
    fields.finish()?;
    let name = need(name, "name", "Send a name, such as “Podcasts”.")?;
    app.run(move |conn, _| {
        let all = db::activities(conn)?;
        let name = free_name(Some(name), &all, None)?.unwrap_or_default();
        let id = db::add_activity(conn, &name, colour)?;
        activity(conn, StatusCode::CREATED, &id)
    })
    .await
}

pub async fn change_activity(State(app): State<App>, Part(id): Part, Body(mut fields): Body) -> Answer {
    let nothing = fields.is_empty();
    let (name, colour) = (fields.text("name", 60)?, fields.whole("colour", 0..=7)?);
    let archived = fields.yes_no("archived")?;
    fields.finish()?;
    if nothing {
        return Err(Error::new(
            StatusCode::BAD_REQUEST,
            "Nothing was sent to change. Send “name”, “colour” or “archived”.",
        ));
    }
    app.run(move |conn, _| {
        let name = free_name(name, &db::activities(conn)?, Some(&id))?;
        conn.execute(
            "UPDATE activities SET name = coalesce(?2, name), colour = coalesce(?3, colour),
             archived = coalesce(?4, archived) WHERE id = ?1",
            params![id, name, colour, archived],
        )?;
        activity(conn, StatusCode::OK, &id)
    })
    .await
}

fn activity(conn: &Connection, status: StatusCode, id: &str) -> Answer {
    match db::activities(conn)?.into_iter().find(|activity| activity.id == id) {
        Some(activity) => Ok((status, Json(json!(activity)))),
        None => {
            Err(Error::not_found("There is no activity with this ID. GET /api/v1/activities lists the IDs."))
        }
    }
}

pub async fn ingest(
    State(app): State<App>,
    Extension(caller): Extension<Caller>,
    Part(source): Part,
    request: Request,
) -> Result<Json<Value>> {
    let source = IngestSource::parse(&source).ok_or_else(|| {
        let known: Vec<_> = IngestSource::ALL.iter().map(|source| source.as_str()).collect();
        Error::not_found(format!("There is no source “{source}”. Send to one of {}.", known.join(", ")))
    })?;
    let reader = (app.readers)(source).ok_or_else(|| {
        Error::new(
            StatusCode::NOT_IMPLEMENTED,
            format!(
                "Michi can’t read data from “{}” yet, and saved nothing. Keep it, and send it after an update.",
                source.as_str()
            ),
        )
    })?;
    let payload = payload(request).await?;
    let report = if source == IngestSource::Anki && matches!(payload, Payload::Nothing) {
        app.read_anki(true, caller.device_id).await?.unwrap_or_default()
    } else {
        let words = app.words.clone();
        app.job(move |conn, now| {
            let batch = Batch { payload, device_id: caller.device_id, now, words };
            ingest::run(conn, source, reader, &batch)
        })
        .await?
    };
    Ok(Json(json!({
        "added": report.counts.added,
        "updated": report.counts.updated,
        "skipped": report.counts.skipped,
        "problems": report.problems,
        "note": report.note,
    })))
}

/// Rows as JSON, a file as `multipart/form-data`, or nothing.
pub async fn payload(request: Request) -> Result<Payload> {
    let kind = request.headers().get(header::CONTENT_TYPE).and_then(|kind| kind.to_str().ok());
    if kind.is_some_and(|kind| kind.to_ascii_lowercase().starts_with("multipart/form-data")) {
        return upload(request).await;
    }
    let Body(mut fields) = Body::from_request(request, &()).await?;
    if fields.is_empty() {
        return Ok(Payload::Nothing);
    }
    let rows = fields.list("rows")?;
    fields.finish()?;
    need(rows, "rows", "Send a list of rows, or upload the app’s file.").map(Payload::Rows)
}

/// Saves the file in the field “file” to a temporary one.
async fn upload(mut request: Request) -> Result<Payload> {
    // The file itself is measured below. This leaves room for what is around it.
    DefaultBodyLimit::max(UPLOAD_LIMIT + (64 << 10)).apply(&mut request);
    let how = "Send one with curl -F file=@telly-log.sqlite.";
    let mut parts = Multipart::from_request(request, &())
        .await
        .map_err(|_| Error::new(StatusCode::BAD_REQUEST, format!("The upload has no parts. {how}")))?;
    let mut part = loop {
        match parts.next_field().await.map_err(broken_upload)? {
            Some(part) if part.name() == Some("file") => break part,
            Some(_) => {}
            None => return Err(Error::field("file", format!("“file” is missing. {how}"))),
        }
    };
    let mut file = tempfile::NamedTempFile::new().map_err(anyhow::Error::from)?;
    let (mut size, mut start) = (0, Vec::<u8>::new());
    while let Some(chunk) = part.chunk().await.map_err(broken_upload)? {
        size += chunk.len();
        if size > UPLOAD_LIMIT {
            return Err(too_large());
        }
        start.extend(chunk.iter().take(SQLITE.len() - start.len()));
        file.write_all(&chunk).map_err(anyhow::Error::from)?;
    }
    if start != SQLITE {
        return Err(Error::field(
            "file",
            "The file isn’t an SQLite database. Upload the app’s own data file.",
        ));
    }
    Ok(Payload::File(file.into_temp_path()))
}

/// What every SQLite file starts with.
const SQLITE: &[u8] = b"SQLite format 3\0";

fn too_large() -> Error {
    Error::new(
        StatusCode::PAYLOAD_TOO_LARGE,
        "The file is larger than 50 MB. Send its rows as JSON, in parts.",
    )
}

fn broken_upload(error: MultipartError) -> Error {
    if error.status() == StatusCode::PAYLOAD_TOO_LARGE {
        return too_large();
    }
    Error::new(StatusCode::BAD_REQUEST, "The upload didn’t arrive whole. Send it again.")
}
