//! Covers and facts of titles: reading them, choosing them, and the round that
//! looks new titles up by itself (docs/COVERS.md).

use std::time::Duration;

use axum::Json;
use axum::extract::{DefaultBodyLimit, FromRequest, Multipart, Path, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use rusqlite::Connection;
use serde_json::{Value, json};

use super::titles::one;
use super::{App, Body, Params, Part};
use crate::error::{Error, Result};
use crate::facts::{self, FIXABLE, Known, Link, Size};
use crate::fields::{need, refuse};
use crate::lookup::{self, Asker};
use crate::model::{Origin, Source};
use crate::pictures;
use crate::titles::{self, Notes, Title};
use crate::totals::Log;
use crate::{db, model::Activity};

/// The setting for asking other sites. It is on unless it says “no”.
const LOOK_UP: &str = "look_up";

pub fn looks_up(conn: &Connection) -> rusqlite::Result<bool> {
    Ok(db::setting(conn, LOOK_UP)?.as_deref() != Some("no"))
}

pub fn set_look_up(conn: &Connection, on: bool) -> rusqlite::Result<()> {
    db::set_setting(conn, LOOK_UP, if on { "yes" } else { "no" })
}

/// The setting for covers that are sexual or violent, or that nobody has rated.
/// It is off unless it says “yes”.
const EXPLICIT: &str = "explicit_covers";

pub fn takes_explicit(conn: &Connection) -> rusqlite::Result<bool> {
    Ok(db::setting(conn, EXPLICIT)?.as_deref() == Some("yes"))
}

pub fn set_explicit(conn: &Connection, on: bool) -> rusqlite::Result<()> {
    db::set_setting(conn, EXPLICIT, if on { "yes" } else { "no" })
}

/// How often new titles are looked for, and how long to leave the sites alone
/// after one didn't answer.
const EVERY: Duration = Duration::from_secs(5 * 60);
const AFTER_TROUBLE: Duration = Duration::from_secs(60 * 60);

/// So many titles in a row without an answer end a round.
const MOST_TROUBLE: u32 = 3;

/// A title that nothing is known about yet.
struct Unknown {
    id: String,
    name: String,
    builtin: String,
    links: Vec<Link>,
}

/// Titles whose name can be sent to a site by itself. A name that only
/// Tidepool's rules gave can be the title of any window, so it stays here, and
/// “Netflix” or “Manga” is no title.
fn unknown(title: &Title, activities: &[Activity], known: &Known) -> Option<Unknown> {
    let guessed = |source: &&str| *source == Source::Auto.as_str();
    if titles::is_general(&title.name) || title.names.iter().all(|name| name.sources.iter().all(guessed)) {
        return None;
    }
    let builtin = builtin(title, activities).filter(|builtin| !lookup::sites_for(builtin).is_empty())?;
    let facts = known.facts_row(title).and_then(|row| row.facts.as_ref());
    known.is_open(title).then(|| Unknown {
        id: title.id.clone(),
        name: title.name.clone(),
        builtin: builtin.to_owned(),
        links: facts.map(|facts| facts.links.clone()).unwrap_or_default(),
    })
}

/// Which sites know it. Those for visual novels know the other games too.
fn builtin<'a>(title: &Title, activities: &'a [Activity]) -> Option<&'a str> {
    let activity = activities.iter().find(|activity| activity.id == title.activity_id)?;
    if titles::is_games(activity) { Some("visual_novels") } else { activity.builtin.as_deref() }
}

/// GSM and LearnFromGames don't say which games are visual novels. One that
/// Jiten calls a video game and that VNDB doesn't have goes to Games, if there
/// is such an activity and they haven't filed it themselves.
fn file_game(conn: &Connection, now: chrono::DateTime<chrono::Utc>, id: &str) -> Result<()> {
    let activities = db::activities(conn)?;
    let Some(games) = activities.iter().find(|activity| titles::is_games(activity)) else { return Ok(()) };
    let is_game = with_title(conn, now, id, |title, _| {
        let known = Known::read(conn)?;
        let facts = known.facts_row(title).and_then(|row| row.facts.as_ref());
        let is_game = facts.is_some_and(|facts| {
            facts.kind.as_deref() == Some("Video game")
                && !facts.links.iter().any(|link| link.url.starts_with("https://vndb.org/v"))
        });
        let apps = [Source::Gsm.as_str(), Source::Lfg.as_str(), Source::Bsm.as_str()];
        let from_app = title.names.iter().any(|name| name.sources.iter().any(|source| apps.contains(source)));
        let is_novel = activities.iter().any(|activity| {
            activity.id == title.activity_id && activity.builtin.as_deref() == Some("visual_novels")
        });
        Ok(is_game && from_app && is_novel && title.ids().len() == 1)
    })?;
    if is_game { titles::file_as(conn, now, id, Some(games), None) } else { Ok(()) }
}

/// Work with the network, off the async threads.
async fn apart<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T> {
    Ok(tokio::task::spawn_blocking(work).await.map_err(anyhow::Error::from)?)
}

impl App {
    /// Looks up every title that wasn't yet. Gives how many were, and whether
    /// the sites answered.
    pub async fn look_up_new(&self) -> Result<(u32, bool)> {
        let Some(ask) = self.ask.clone() else { return Ok((0, true)) };
        let all = self
            .run(|conn, now| {
                if !looks_up(conn)? {
                    return Ok(vec![]);
                }
                let log = Log::read(conn, now)?;
                let activities = db::activities(conn)?;
                let known = Known::read(conn)?;
                let titles = titles::titles(&log, &activities, &Notes::read(conn)?);
                Ok(titles.iter().filter_map(|title| unknown(title, &activities, &known)).collect())
            })
            .await?;
        let (mut done, mut trouble, mut in_a_row) = (0, false, 0);
        for title in all {
            // They may have switched it off meanwhile.
            if in_a_row == MOST_TROUBLE || !self.run(|conn, _| Ok(looks_up(conn)?)).await? {
                break;
            }
            let explicit = self.run(|conn, _| Ok(takes_explicit(conn)?)).await?;
            let ask = ask.clone();
            let Unknown { id, name, builtin, links } = title;
            match apart(move || lookup::look_up(&ask, &builtin, &name, &links, explicit)).await? {
                Ok(outcome) => {
                    self.run(move |conn, now| {
                        facts::found(conn, now, &id, &outcome)?;
                        file_game(conn, now, &id)
                    })
                    .await?;
                    (done, in_a_row) = (done + 1, 0);
                }
                Err(error) => {
                    tracing::warn!("Looking up title {id}: {error:#}");
                    (trouble, in_a_row) = (true, in_a_row + 1);
                }
            }
        }
        Ok((done, !trouble))
    }

    /// Does that now, and then again and again.
    pub async fn keep_looking_up(self) {
        loop {
            let wait = match self.look_up_new().await {
                Ok((done, answered)) => {
                    if done > 0 {
                        tracing::info!("Looked up {done} titles");
                    }
                    if answered { EVERY } else { AFTER_TROUBLE }
                }
                Err(_) => AFTER_TROUBLE,
            };
            tokio::time::sleep(wait).await;
        }
    }

    /// The way to other sites, if they let Michi ask them.
    async fn asker(&self) -> Result<Asker> {
        let on = self.run(|conn, _| Ok(looks_up(conn)?)).await?;
        match self.ask.clone() {
            _ if !on => Err(Error::conflict(
                "Looking titles up is switched off, so no other site was asked. Switch it on in Settings first.",
            )),
            Some(ask) => Ok(ask),
            None => Err(Error::new(StatusCode::NOT_IMPLEMENTED, "This Michi can’t ask other sites.")),
        }
    }
}

fn no_answer(source: Origin) -> impl Fn(anyhow::Error) -> Error {
    move |error| {
        tracing::warn!("{}: {error:#}", source.name());
        let message =
            format!("{} didn’t answer, and nothing was changed. Try again in a few minutes.", source.name());
        Error::new(StatusCode::BAD_GATEWAY, message)
    }
}

/// Runs something with a title. Its ID can also be that of a name joined to it.
fn with_title<T>(
    conn: &Connection,
    now: chrono::DateTime<chrono::Utc>,
    id: &str,
    run: impl FnOnce(&Title, &[Activity]) -> Result<T>,
) -> Result<T> {
    let log = Log::read(conn, now)?;
    let activities = db::activities(conn)?;
    let all = titles::titles(&log, &activities, &Notes::read(conn)?);
    run(titles::find(&all, id)?, &activities)
}

/* ---------- Reading ---------- */

fn jpeg(bytes: Vec<u8>, caching: &str, tag: &str) -> Response {
    let headers = [
        (header::CONTENT_TYPE, "image/jpeg"),
        (header::CACHE_CONTROL, caching),
        (header::ETAG, tag),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ];
    (headers, bytes).into_response()
}

pub async fn cover(
    State(app): State<App>,
    Part(id): Part,
    Params(mut params): Params,
    headers: HeaderMap,
) -> Result<Response> {
    let size = params.text("size", 10)?;
    let version = params.text("v", 40)?;
    params.finish()?;
    let size = match size {
        None => Size::Large,
        Some(sent) => {
            Size::parse(&sent).ok_or_else(|| refuse("size", &sent.into(), "Send small, medium or large."))?
        }
    };
    let found = app
        .run(move |conn, now| {
            if let Some(found) = facts::cover(conn, &id, size)? {
                return Ok(Some(found));
            }
            let known = Known::read(conn)?;
            let id = with_title(conn, now, &id, |title, _| Ok(facts::cover_id(&known, title)))?;
            Ok(match id {
                Some(id) => facts::cover(conn, &id, size)?,
                None => None,
            })
        })
        .await?;
    let (tag, bytes) = found.ok_or_else(|| {
        Error::not_found("This title has no cover. “cover” is null in GET /api/v1/titles then.")
    })?;
    // An address with the tag always has the same picture.
    let caching = if version.is_some_and(|version| version == tag) {
        "private, max-age=31536000, immutable"
    } else {
        "private, no-cache"
    };
    let letter = match size {
        Size::Small => "s",
        Size::Medium => "m",
        Size::Large => "l",
    };
    let tag = format!("\"{tag}-{letter}\"");
    if headers.get(header::IF_NONE_MATCH).is_some_and(|sent| sent.as_bytes() == tag.as_bytes()) {
        return Ok((
            StatusCode::NOT_MODIFIED,
            [(header::ETAG, tag.as_str()), (header::CACHE_CONTROL, caching)],
        )
            .into_response());
    }
    Ok(jpeg(bytes, caching, &tag))
}

fn suggestions_json(conn: &Connection, id: &str) -> Result<Json<Value>> {
    Ok(Json(json!({ "suggestions": facts::suggestions(conn, id)? })))
}

pub async fn suggestions(State(app): State<App>, Part(id): Part) -> Result<Json<Value>> {
    app.run(move |conn, now| {
        let id = with_title(conn, now, &id, |title, _| Ok(title.id.clone()))?;
        suggestions_json(conn, &id)
    })
    .await
}

pub async fn suggestion_picture(
    State(app): State<App>,
    Path((id, place)): Path<(String, String)>,
) -> Result<Response> {
    let bytes = app.run(move |conn, _| Ok(facts::suggestion_picture(conn, &id, &place)?)).await?;
    let bytes =
        bytes.ok_or_else(|| Error::not_found("There is no picture here. Ask for the suggestions again."))?;
    // Another search puts other pictures at the same address.
    Ok(jpeg(bytes, "no-store", "\"suggestion\""))
}

/* ---------- Choosing ---------- */

const SITES: &str = "Send jiten, vndb, tvmaze or openlibrary.";

fn site(sent: Option<String>) -> Result<Option<Origin>> {
    sent.map(|sent| {
        Origin::parse(&sent)
            .filter(|source| *source != Origin::Gsm)
            .ok_or_else(|| refuse("source", &sent.into(), SITES))
    })
    .transpose()
}

/// Searches a site and keeps what it finds, to choose from.
pub async fn search(State(app): State<App>, Part(id): Part, Body(mut fields): Body) -> Result<Json<Value>> {
    let words = fields.text("search", 200)?.filter(|words| !words.is_empty());
    let source = site(fields.text("source", 20)?)?;
    fields.finish()?;
    let ask = app.asker().await?;
    let (id, words, builtin) = app
        .run(move |conn, now| {
            with_title(conn, now, &id, |title, activities| {
                let builtin = builtin(title, activities).map(str::to_owned);
                Ok((title.id.clone(), words.unwrap_or_else(|| title.name.clone()), builtin))
            })
        })
        .await?;
    let usual = || lookup::sites_for(builtin.as_deref()?).first().copied();
    let source = source.or_else(usual);
    let source = need(source, "source", SITES)?;
    let explicit = app.run(|conn, _| Ok(takes_explicit(conn)?)).await?;
    let found = apart(move || lookup::search_for_them(&ask, source, builtin.as_deref(), &words, explicit))
        .await?
        .map_err(no_answer(source))?;
    app.run(move |conn, now| {
        facts::searched(conn, now, &id, &found)?;
        suggestions_json(conn, &id)
    })
    .await
}

/// Takes the facts and the cover from one title at a site, or from none.
pub async fn choose(State(app): State<App>, Part(id): Part, Body(mut fields): Body) -> Result<Json<Value>> {
    let nothing = fields.is_null("source");
    let source = site(fields.text("source", 20)?)?;
    let there = fields.text("id", 40)?;
    fields.finish()?;
    if nothing {
        return app
            .run(move |conn, now| {
                let id = with_title(conn, now, &id, |title, _| Ok(title.id.clone()))?;
                facts::choose_nothing(conn, now, &id)?;
                one(conn, now, &id)
            })
            .await;
    }
    let source = need(source, "source", "Send jiten, vndb, tvmaze or openlibrary, or null if none fits.")?;
    let there = need(there, "id", "Send the ID it has there, such as v20424.")?;
    if !lookup::is_id(source, &there) {
        let example = match source {
            Origin::Jiten => "78",
            Origin::Tvmaze => "53783",
            Origin::OpenLibrary => "OL16087935W",
            _ => "v20424",
        };
        let what = format!("Send an ID of {}, such as {example}.", source.name());
        return Err(refuse("id", &there.into(), &what));
    }
    let id = app.run(move |conn, now| with_title(conn, now, &id, |title, _| Ok(title.id.clone()))).await?;
    let ask = app.asker().await?;
    let found = apart(move || -> anyhow::Result<_> {
        let Some(found) = lookup::by_id(&ask, source, &there)? else { return Ok(None) };
        let picture = match &found.picture {
            Some(url) => Some(pictures::cover(&lookup::picture(&ask, url)?).map_err(anyhow::Error::msg)?),
            None => None,
        };
        Ok(Some((found, picture)))
    })
    .await?
    .map_err(no_answer(source))?;
    let (found, picture) = found.ok_or_else(|| {
        Error::field("id", format!("{} has no title with this ID. Check it.", source.name()))
    })?;
    app.run(move |conn, now| {
        facts::choose(conn, now, &id, &found, picture.as_ref())?;
        one(conn, now, &id)
    })
    .await
}

/// Facts they fix by hand. Only the fields that were sent change.
pub async fn fix(State(app): State<App>, Part(id): Part, Body(mut fields): Body) -> Result<Json<Value>> {
    let mut changes = vec![];
    for (name, longest) in FIXABLE {
        let null = fields.is_null(name);
        let text = fields.text(name, longest)?;
        if null || text.is_some() {
            changes.push((name, text));
        }
    }
    fields.finish()?;
    if changes.is_empty() {
        let names: Vec<_> = FIXABLE.iter().map(|(name, _)| format!("“{name}”")).collect();
        let message = format!("Nothing was sent to change. Send one of {}.", names.join(", "));
        return Err(Error::new(StatusCode::BAD_REQUEST, message));
    }
    app.run(move |conn, now| {
        with_title(conn, now, &id, |title, _| Ok(facts::fix(conn, now, &title.ids(), &changes)?))?;
        one(conn, now, &id)
    })
    .await
}

/// Takes back what they chose or fixed last, and the next one brings it back.
pub async fn undo(State(app): State<App>, Part(id): Part, Body(fields): Body) -> Result<Json<Value>> {
    fields.finish()?;
    app.run(move |conn, now| {
        let id = with_title(conn, now, &id, |title, _| Ok(title.id.clone()))?;
        if !facts::undo(conn, &id)? {
            return Err(Error::conflict(
                "There is nothing to take back: no cover or fact of this title was chosen or fixed here.",
            ));
        }
        one(conn, now, &id)
    })
    .await
}

/// Their own picture, in the field “file”.
pub async fn set_cover(State(app): State<App>, Part(id): Part, request: Request) -> Result<Json<Value>> {
    let id = app.run(move |conn, now| with_title(conn, now, &id, |title, _| Ok(title.id.clone()))).await?;
    let bytes = upload(request).await?;
    let picture =
        apart(move || pictures::cover(&bytes)).await?.map_err(|error| Error::field("file", error))?;
    app.run(move |conn, now| {
        facts::set_cover(conn, now, &id, Some(&picture))?;
        one(conn, now, &id)
    })
    .await
}

pub async fn no_cover(State(app): State<App>, Part(id): Part) -> Result<Json<Value>> {
    app.run(move |conn, now| {
        let id = with_title(conn, now, &id, |title, _| Ok(title.id.clone()))?;
        facts::set_cover(conn, now, &id, None)?;
        one(conn, now, &id)
    })
    .await
}

async fn upload(mut request: Request) -> Result<Vec<u8>> {
    // The picture itself is measured below. This leaves room for what is around it.
    DefaultBodyLimit::max(pictures::LARGEST_FILE + (64 << 10)).apply(&mut request);
    let how = "Send one with curl -X PUT -F file=@cover.jpg.";
    let too_large =
        || Error::new(StatusCode::PAYLOAD_TOO_LARGE, "The picture is larger than 10 MB. Send a smaller one.");
    let broken = |error: axum::extract::multipart::MultipartError| match error.status() {
        StatusCode::PAYLOAD_TOO_LARGE => too_large(),
        _ => Error::new(StatusCode::BAD_REQUEST, "The upload didn’t arrive whole. Send it again."),
    };
    let mut parts = Multipart::from_request(request, &())
        .await
        .map_err(|_| Error::new(StatusCode::BAD_REQUEST, format!("The upload has no parts. {how}")))?;
    while let Some(part) = parts.next_field().await.map_err(broken)? {
        if part.name() == Some("file") {
            let bytes = part.bytes().await.map_err(broken)?;
            return if bytes.len() > pictures::LARGEST_FILE { Err(too_large()) } else { Ok(bytes.into()) };
        }
    }
    Err(Error::field("file", format!("“file” is missing. {how}")))
}
