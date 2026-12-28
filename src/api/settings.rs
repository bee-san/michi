//! What the Settings page reads and changes, besides activities and sources.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use rusqlite::Connection;
use serde_json::{Value, json};

use super::covers::{looks_up, set_explicit, set_look_up, takes_explicit};
use super::{App, Body, Part};
use crate::apps::tidepool;
use crate::devices::Device;
use crate::entries::local_text;
use crate::error::{Error, Result};
use crate::fields::{need, refuse};
use crate::{achievements, anki, copies, db, devices, lines, moves};

fn settings_json(conn: &Connection, now: DateTime<Utc>) -> Result<Json<Value>> {
    let calendar = db::calendar(conn)?;
    Ok(Json(json!({
        "rollover_hour": calendar.rollover(),
        "time_zone": calendar.zone_at(now).name(),
        "look_up": looks_up(conn)?,
        "explicit_covers": takes_explicit(conn)?,
        "keep_lines": lines::keeps(conn)?,
        "achievements": achievements::shows(conn)?,
    })))
}

pub async fn settings(State(app): State<App>) -> Result<Json<Value>> {
    app.look(|conn, now| settings_json(conn, now)).await
}

/// Another time zone holds from now on, for when they have flown somewhere.
/// Another rollover hour moves minutes to other days. What is worked out when
/// asked for follows by itself. Anki's days follow at its next reading, which
/// sees that the setting has changed.
pub async fn change_settings(State(app): State<App>, Body(mut fields): Body) -> Result<Json<Value>> {
    let hour = fields.whole("rollover_hour", 0..=23)?;
    let look_up = fields.yes_no("look_up")?;
    let explicit = fields.yes_no("explicit_covers")?;
    let zone = fields.text("time_zone", 60)?;
    let keep_lines = fields.yes_no("keep_lines")?;
    let shows = fields.yes_no("achievements")?;
    fields.finish()?;
    let known = |zone: String| {
        let how = "Send the name of a time zone, such as Asia/Tokyo or Europe/London.";
        zone.parse::<chrono_tz::Tz>().map_err(|_| refuse("time_zone", &zone.into(), how))
    };
    let zone = zone.map(known).transpose()?;
    let switches = [look_up, explicit, keep_lines, shows];
    if hour.is_none() && zone.is_none() && switches.iter().all(Option::is_none) {
        return Err(Error::new(
            StatusCode::BAD_REQUEST,
            "Nothing was sent to change. Send “rollover_hour”, “time_zone”, “look_up”, “explicit_covers”, “keep_lines” or “achievements”.",
        ));
    }
    app.run(move |conn, now| {
        let tx = conn.transaction()?;
        if let Some(on) = look_up {
            set_look_up(&tx, on)?;
        }
        if let Some(on) = explicit {
            set_explicit(&tx, on)?;
        }
        if let Some(on) = keep_lines {
            lines::set_keep(&tx, on)?;
        }
        if let Some(on) = shows {
            achievements::set_shows(&tx, on, now)?;
        }
        let slip = zone.map(|zone| moves::move_to(&tx, zone, now)).transpose()?.flatten();
        if let Some(hour) = hour {
            db::set_setting(&tx, "rollover_hour", &hour.to_string())?;
        }
        if hour.is_some() || zone.is_some() {
            tidepool::settle_day_chars(&tx)?;
            copies::settle(&tx, now)?;
        }
        if let Some(since) = slip {
            moves::settle(&tx, since, now)?;
        }
        tx.commit()?;
        settings_json(conn, now)
    })
    .await
}

fn device_json(conn: &Connection, device: &Device) -> Result<Value> {
    let calendar = db::calendar(conn)?;
    let at = |at: DateTime<Utc>| local_text(at, calendar.offset_at(at));
    Ok(json!({
        "id": device.id,
        "name": device.name,
        "created_at": at(device.created_at),
        "last_seen_at": device.last_seen_at.map(at),
        "revoked_at": device.revoked_at.map(at),
        "read_only": device.read_only,
    }))
}

pub async fn devices(State(app): State<App>) -> Result<Json<Value>> {
    app.look(|conn, _| {
        let all = devices::devices(conn)?;
        let all = all.iter().map(|device| device_json(conn, device)).collect::<Result<Vec<_>>>()?;
        Ok(Json(json!({ "devices": all })))
    })
    .await
}

pub async fn revoke_device(State(app): State<App>, Part(id): Part) -> Result<Json<Value>> {
    app.run(move |conn, now| {
        let device = devices::revoke_by_id(conn, &id, now)?.ok_or_else(|| {
            Error::not_found("There is no device with this ID. GET /api/v1/devices lists the IDs.")
        })?;
        Ok(Json(device_json(conn, &device)?))
    })
    .await
}

fn decks_json(conn: &Connection) -> Result<Vec<Value>> {
    let left_out = anki::decks_left_out(conn)?;
    let decks = anki::decks(conn)?.into_iter().map(|deck| {
        json!({
            "id": deck.id,
            "name": deck.name,
            "cards": deck.cards,
            "counts": !left_out.contains(&deck.id),
        })
    });
    Ok(decks.collect())
}

pub async fn decks(State(app): State<App>) -> Result<Json<Value>> {
    app.look(|conn, _| Ok(Json(json!({ "decks": decks_json(conn)? })))).await
}

pub async fn change_deck(
    State(app): State<App>,
    Part(id): Part,
    Body(mut fields): Body,
) -> Result<Json<Value>> {
    let counts = fields.yes_no("counts")?;
    fields.finish()?;
    let counts = need(counts, "counts", "Send true or false.")?;
    app.run(move |conn, _| {
        let id = id.parse::<i64>().ok();
        let known = |deck: &Value| deck["id"].as_i64() == id;
        let deck = decks_json(conn)?.into_iter().find(known).ok_or_else(|| {
            Error::not_found("There is no deck with this ID. GET /api/v1/anki/decks lists the IDs.")
        })?;
        anki::count_deck(conn, deck["id"].as_i64().unwrap_or_default(), counts)?;
        Ok(Json(decks_json(conn)?.into_iter().find(known).unwrap_or(deck)))
    })
    .await
}

/// The note types at the last reading. A field they have chosen since then is
/// there already, and its words are after the next one.
fn note_types_json(conn: &Connection) -> Result<Vec<Value>> {
    let chosen = anki::word_fields(conn)?;
    let mut statement = conn.prepare_cached(
        "SELECT id, name, notes, fields, field, examples FROM anki_note_types ORDER BY notes DESC, id",
    )?;
    let mut rows = statement.query([])?;
    let mut found = Vec::new();
    while let Some(row) = rows.next()? {
        let id: i64 = row.get(0)?;
        let list = |column: usize| -> Result<Vec<String>> {
            Ok(serde_json::from_str(row.get_ref(column)?.as_str().map_err(anyhow::Error::from)?)
                .map_err(anyhow::Error::from)?)
        };
        let fields = list(3)?;
        let used: Option<String> = row.get(4)?;
        // One that was renamed in Anki since then can't be read.
        let own = chosen.get(&id).filter(|own| own.as_ref().is_none_or(|own| fields.contains(own)));
        let field = own.cloned().unwrap_or_else(|| used.clone());
        let waits = field != used;
        found.push(json!({
            "id": id,
            "name": row.get::<_, String>(1)?,
            "notes": row.get::<_, i64>(2)?,
            "fields": fields,
            "field": field,
            "chosen": own.is_some(),
            "waits": waits,
            "examples": if waits { vec![] } else { list(5)? },
        }));
    }
    Ok(found)
}

pub async fn note_types(State(app): State<App>) -> Result<Json<Value>> {
    app.look(|conn, _| Ok(Json(json!({ "note_types": note_types_json(conn)? })))).await
}

pub async fn change_note_type(
    State(app): State<App>,
    Part(id): Part,
    Body(mut fields): Body,
) -> Result<Json<Value>> {
    let none = fields.is_null("field");
    let field = fields.text("field", 200)?;
    fields.finish()?;
    if !none {
        need(field.as_ref(), "field", "Send the name of the field with the word, or null if there is none.")?;
    }
    app.run(move |conn, _| {
        let id = id.parse::<i64>().ok();
        let known = |kind: &Value| kind["id"].as_i64() == id;
        let kind = note_types_json(conn)?.into_iter().find(known).ok_or_else(|| {
            Error::not_found("There is no note type with this ID. GET /api/v1/anki/note-types lists the IDs.")
        })?;
        let names: Vec<_> =
            kind["fields"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        if let Some(field) = field.as_deref().filter(|field| !names.contains(field)) {
            return Err(refuse(
                "field",
                &field.into(),
                &format!("Send one of {}, or null.", names.join(", ")),
            ));
        }
        anki::choose_field(conn, kind["id"].as_i64().unwrap_or_default(), field)?;
        Ok(Json(note_types_json(conn)?.into_iter().find(known).unwrap_or(kind)))
    })
    .await
}
