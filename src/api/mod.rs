//! What the server answers. docs/API.md is the contract; tests/docs.rs runs
//! its examples.

mod achievements;
mod anki;
mod covers;
mod habits;
mod kanji;
mod lines;
pub mod plans;
mod reads;
mod recaps;
mod series;
mod settings;
mod speed;
mod then;
mod titles;
mod words;
mod wrapped;
mod writes;

pub use achievements::achievements_json;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, FromRequest, FromRequestParts, Path, Query, Request, State};
use axum::http::request::Parts;
use axum::http::{Method, StatusCode, Uri};
use axum::middleware::from_fn_with_state;
use axum::response::IntoResponse;
use axum::routing::{get, patch, post, put};
use axum::{Json, Router};
use chrono::{DateTime, SubsecRound, Utc};
use rusqlite::Connection;
use serde::Serialize;
use tokio::time::MissedTickBehavior;

use crate::db::{self, Db};
use crate::error::{Error, Result};
use crate::fields::Fields;
use crate::ingest::{self, Reader, Report};
use crate::kept::Store;
use crate::lookup::Asker;
use crate::model::IngestSource;
use crate::{access, mcp, web};

/// The largest JSON body.
const JSON_LIMIT: usize = 1 << 20;

/// What every request shares.
#[derive(Clone)]
pub struct App {
    db: Db,
    /// The name of the site. Requests for other names are refused.
    pub host: Arc<str>,
    /// Tests set another time.
    pub clock: fn() -> DateTime<Utc>,
    /// Tests bring their own readers.
    pub readers: fn(IngestSource) -> Option<Reader>,
    /// Where Anki's collection is. Without it, Anki can't be read.
    pub anki: Option<Anki>,
    /// How other sites are asked about titles. Without it, none is.
    pub ask: Option<Asker>,
    /// Where the dictionary for counting words is. Without it, none are.
    pub words: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct Anki {
    pub place: crate::anki::Place,
    /// The folder copies are made in. It needs room for the whole collection.
    pub copies: PathBuf,
}

impl App {
    pub fn new(store: impl Into<Store>, host: &str) -> Self {
        Self {
            db: Db::new(store.into()),
            host: host.into(),
            clock: Utc::now,
            readers: ingest::reader,
            anki: None,
            ask: None,
            words: None,
        }
    }

    /// Runs a function with the database and the time. It may change something.
    pub async fn run<T, F>(&self, run: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Store, DateTime<Utc>) -> Result<T> + Send + 'static,
    {
        let now = self.now();
        self.db.call(move |conn| Ok(run(conn, now))).await?
    }

    /// The same for one that only looks, which doesn't wait for an import.
    pub async fn look<T, F>(&self, run: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Store, DateTime<Utc>) -> Result<T> + Send + 'static,
    {
        let now = self.now();
        self.db.look(move |conn| Ok(run(conn, now))).await?
    }

    /// The same for one that can take seconds. The pages go on meanwhile, with
    /// the log as it was.
    pub async fn job<T, F>(&self, run: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection, DateTime<Utc>) -> Result<T> + Send + 'static,
    {
        let now = self.now();
        self.db.job(move |conn| Ok(run(conn, now))).await?
    }

    /// As exact as the database is.
    fn now(&self) -> DateTime<Utc> {
        (self.clock)().trunc_subsecs(3)
    }

    /// Reads Anki's collection. Unless `always`, only if something has changed
    /// since the last time; `None` if nothing has. The copy is made before the
    /// database is taken, so that other calls don't wait for it.
    pub async fn read_anki(&self, always: bool, device_id: Option<String>) -> Result<Option<Report>> {
        let Anki { place, copies } = self.anki.clone().ok_or_else(|| {
            Error::new(
                StatusCode::NOT_IMPLEMENTED,
                "Michi doesn’t know where Anki’s collection is. Set MICHI_ANKI_DIR or MICHI_ANKI_SSH on the server.",
            )
        })?;
        let words = self.words.clone();
        let has_words = words.is_some();
        let seen = if always {
            None
        } else {
            self.look(move |conn, _| Ok(crate::anki::seen(conn, has_words)?)).await?
        };
        let copied = tokio::task::spawn_blocking(move || place.copy(&copies, seen.as_deref()))
            .await
            .map_err(anyhow::Error::from)?;
        self.job(move |conn, now| crate::anki::store(conn, now, device_id, words, copied)).await
    }

    /// Looks for new Anki reviews now, and then again and again.
    pub async fn keep_reading_anki(self, every: Duration) {
        let mut next = tokio::time::interval(every);
        next.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            next.tick().await;
            match self.read_anki(false, None).await {
                Ok(Some(report)) => tracing::info!("Anki: {}", report.note.unwrap_or_default()),
                Ok(None) => tracing::debug!("Anki: nothing new"),
                Err(error) => tracing::warn!("Anki: {}", error.message),
            }
        }
    }
}

/// The whole site: the API and the pages.
pub fn router(app: App) -> Router {
    let api = Router::new()
        .route("/today", get(reads::today))
        .route("/days/{day}", get(reads::day))
        .route("/history", get(reads::history))
        .route("/stats/summary", get(reads::summary))
        .route("/stats/series", get(series::series))
        .route("/stats/speed", get(speed::speed))
        .route("/stats/anki", get(anki::stats))
        .route("/stats/habits", get(habits::habits))
        .route("/stats/words", get(words::stats))
        .route("/words", post(words::upload))
        .route("/words/{id}/lines", get(lines::of_word))
        .route("/lines", get(lines::status).delete(lines::delete))
        .route("/lines/search", post(lines::search))
        .route("/lines/recount", post(lines::recount))
        .route("/stats/kanji", get(kanji::stats))
        .route("/kanji", get(kanji::grid))
        .route("/kanji/{kanji}", get(kanji::one))
        .route("/titles", get(titles::titles))
        .route("/titles/{id}", get(titles::title).patch(titles::change))
        .route("/titles/{id}/sessions", get(titles::sessions))
        .route("/titles/{id}/cover", get(covers::cover).put(covers::set_cover).delete(covers::no_cover))
        .route("/titles/{id}/facts", put(covers::choose).patch(covers::fix))
        .route("/titles/{id}/facts/undo", post(covers::undo))
        .route("/titles/{id}/suggestions", get(covers::suggestions).post(covers::search))
        .route("/titles/{id}/suggestions/{place}/picture", get(covers::suggestion_picture))
        .route("/titles/{id}/join", post(titles::join))
        .route("/titles/{id}/split", post(titles::split))
        .route("/goals", get(reads::goals).put(writes::set_goals))
        .route("/plans", post(plans::add))
        .route("/plans/{id}", patch(plans::change).delete(plans::delete))
        .route("/rest-days", put(plans::rest))
        .route("/milestones", get(reads::milestones))
        .route("/milestones/seen", post(writes::milestones_seen))
        .route("/recaps", get(recaps::recaps))
        .route("/wrapped", get(wrapped::wrapped))
        .route("/achievements", get(achievements::achievements))
        .route("/achievements/seen", post(achievements::seen))
        .route("/activities", get(reads::activities).post(writes::add_activity))
        .route("/activities/{id}", patch(writes::change_activity))
        .route("/entries", post(writes::add_entry))
        .route("/entries/{id}", patch(writes::change_entry).delete(writes::delete_entry))
        .route("/entries/{id}/restore", post(writes::restore_entry))
        .route("/timer/start", post(writes::start_timer))
        .route("/timer/stop", post(writes::stop_timer))
        .route("/settings", get(settings::settings).patch(settings::change_settings))
        .route("/devices", get(settings::devices))
        .route("/devices/{id}/revoke", post(settings::revoke_device))
        .route("/anki/cards", get(anki::cards))
        .route("/anki/coming", get(anki::coming))
        .route("/anki/decks", get(settings::decks))
        .route("/anki/decks/{id}", patch(settings::change_deck))
        .route("/anki/note-types", get(settings::note_types))
        .route("/anki/note-types/{id}", patch(settings::change_note_type))
        .route("/ingest/status", get(reads::ingest_status))
        .route("/ingest/{source}", post(writes::ingest))
        .fallback(no_such_call)
        .method_not_allowed_fallback(wrong_method)
        .layer(DefaultBodyLimit::max(JSON_LIMIT))
        .layer(from_fn_with_state(app.clone(), access::check_caller));
    let reads = api.clone().route("/health", get(health)).with_state(app.clone());
    let api = api.layer(from_fn_with_state(reads, then::answer_both));
    Router::new()
        .merge(web::pages())
        .route("/health", get(health))
        .route("/api/v1/health", get(health))
        .nest("/api/v1", api)
        .merge(mcp::route(&app))
        .fallback(web::no_such_page)
        .method_not_allowed_fallback(wrong_method)
        .layer(from_fn_with_state(app.clone(), access::check_host))
        .with_state(app)
}

async fn no_such_call(uri: Uri) -> Error {
    Error::not_found(format!("There is no call {}. docs/API.md lists all of them.", uri.path()))
}

async fn wrong_method(method: Method) -> Error {
    Error::new(
        StatusCode::METHOD_NOT_ALLOWED,
        format!("This address doesn’t take {method}. The Allow header lists what it takes."),
    )
}

/// The fields in the address, after the question mark.
struct Params(Fields);

impl<S: Send + Sync> FromRequestParts<S> for Params {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self> {
        match Query::<HashMap<String, String>>::try_from_uri(&parts.uri) {
            Ok(Query(values)) => Ok(Self(Fields::from_query(values))),
            Err(_) => Err(Error::new(
                StatusCode::BAD_REQUEST,
                "The part of the address after “?” can’t be read. Send it as name=value&name=value.",
            )),
        }
    }
}

/// The fields in a JSON body.
struct Body(Fields);

impl<S: Send + Sync> FromRequest<S> for Body {
    type Rejection = Error;

    async fn from_request(request: Request, state: &S) -> Result<Self> {
        let bytes = Bytes::from_request(request, state).await.map_err(|error| {
            let status = error.into_response().status();
            if status == StatusCode::PAYLOAD_TOO_LARGE {
                Error::new(status, "The body is larger than 1 MB. Send it in several parts.")
            } else {
                Error::new(StatusCode::BAD_REQUEST, "The body didn’t arrive whole. Send it again.")
            }
        })?;
        Fields::from_json(&bytes).map(Self)
    }
}

/// The one variable part of an address.
struct Part(String);

impl<S: Send + Sync> FromRequestParts<S> for Part {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self> {
        match Path::from_request_parts(parts, state).await {
            Ok(Path(part)) => Ok(Self(part)),
            Err(_) => Err(Error::new(StatusCode::BAD_REQUEST, "The address isn’t valid text. Check it.")),
        }
    }
}

#[derive(Serialize)]
struct Health {
    /// "ok" or "error".
    status: &'static str,
    version: &'static str,
    db: DbHealth,
}

#[derive(Serialize)]
struct DbHealth {
    ok: bool,
    /// How many migrations have run.
    schema: Option<u32>,
}

/// 200 while the database can be read, 503 when it can't. The reason goes to
/// the log and not to the caller.
async fn health(State(app): State<App>) -> impl IntoResponse {
    let schema = app
        .db
        .look(|conn| {
            db::calendar(conn)?;
            Ok(db::schema_version(conn)?)
        })
        .await
        .inspect_err(|error| tracing::error!("The health check can't read the database: {error:#}"))
        .ok();
    let ok = schema.is_some();
    let code = if ok { StatusCode::OK } else { StatusCode::SERVICE_UNAVAILABLE };
    let health = Health {
        status: if ok { "ok" } else { "error" },
        version: env!("CARGO_PKG_VERSION"),
        db: DbHealth { ok, schema },
    };
    (code, Json(health))
}
