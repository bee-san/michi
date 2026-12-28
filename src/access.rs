//! Who may call.
//!
//! Michi has no login. The network is the lock: whoever can send a request may
//! read and change the log, without a password or a token. What is left to refuse
//! are web pages of other sites, since a browser that can reach Michi would send
//! their requests here too:
//!
//! - The `Host` has to be ours, so no other name can be pointed at this address.
//! - A request that a browser sent for another site's page is refused.
//! - No answer has a CORS header, so no other page can read one.
//!
//! A token is still checked if one comes. The API does without, /mcp doesn't.

use axum::extract::{Request, State};
use axum::http::uri::Authority;
use axum::http::{HeaderName, HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::api::App;
use crate::devices;
use crate::error::{Error, Result};

pub const READ_ONLY: &str = "This token can only read, so nothing was changed. It was made that way on purpose. \
     Make the change on Michi’s own pages.";

/// Browsers say here where the page that asks is from, and no page can change
/// it. Programs don't send it.
const FETCH_SITE: HeaderName = HeaderName::from_static("sec-fetch-site");

/// Who a request came from.
#[derive(Clone, Debug)]
pub struct Caller {
    /// Empty without a token: for the web pages and most apps.
    pub device_id: Option<String>,
    /// Its token is refused for every change.
    pub read_only: bool,
}

/// The host a request was sent to.
fn host_of(request: &Request) -> Option<Authority> {
    match request.headers().get(header::HOST) {
        Some(host) => host.to_str().ok()?.parse().ok(),
        None => request.uri().authority().cloned(),
    }
}

fn is_this_machine(host: &Authority) -> bool {
    ["localhost", "127.0.0.1", "[::1]"].contains(&host.host())
}

/// Refuses requests for another site's name.
pub async fn check_host(State(app): State<App>, request: Request, next: Next) -> Response {
    let ours = host_of(&request)
        .is_some_and(|host| is_this_machine(&host) || host.host().eq_ignore_ascii_case(&app.host));
    if ours {
        return next.run(request).await;
    }
    let message = format!("This server only answers to {}. Use that address.", app.host);
    Error::new(StatusCode::MISDIRECTED_REQUEST, message).into_response()
}

/// Lets a request to the API through, unless another site's page sent it or
/// its token doesn't allow it. Notes the [`Caller`] on it.
pub async fn check_caller(State(app): State<App>, request: Request, next: Next) -> Response {
    let caller = match credentials(&request) {
        Ok(Some(token)) => device(&app, token, "Apps need none: remove the key in the app’s settings.").await,
        Ok(None) => Ok(Caller { device_id: None, read_only: false }),
        Err(error) => Err(error),
    };
    // The method says whether a call changes something, but not for /mcp: there
    // the tools ask `read_only` themselves.
    let caller = caller.and_then(|caller| match caller.read_only && !request.method().is_safe() {
        true => Err(Error::new(StatusCode::FORBIDDEN, READ_ONLY)),
        false => Ok(caller),
    });
    let_through(caller, request, next).await
}

/// The same for /mcp, which takes nobody without a token: it says which bot is
/// asking, and whether that one may only read.
pub async fn check_mcp_caller(State(app): State<App>, request: Request, next: Next) -> Response {
    let caller = match credentials(&request) {
        Ok(Some(token)) => device(&app, token, "Make a new one on the server with “michi token add”.").await,
        Ok(None) => Err(unauthorized(
            "A bot needs a token here. Make one on the server with “michi token add”, \
             and send it as “Authorization: Bearer michi_…”.",
        )),
        Err(error) => Err(error),
    };
    let_through(caller, request, next).await
}

async fn let_through(caller: Result<Caller>, mut request: Request, next: Next) -> Response {
    match caller {
        Ok(caller) => {
            request.extensions_mut().insert(caller);
            next.run(request).await
        }
        Err(error) if error.status == StatusCode::UNAUTHORIZED => {
            ([(header::WWW_AUTHENTICATE, "Bearer")], error).into_response()
        }
        Err(error) => error.into_response(),
    }
}

fn unauthorized(message: impl Into<String>) -> Error {
    Error::new(StatusCode::UNAUTHORIZED, message)
}

/// The token a request came with, if it has one.
fn credentials(request: &Request) -> Result<Option<String>> {
    if is_from_another_site(request) {
        return Err(Error::new(
            StatusCode::FORBIDDEN,
            "Another website sent this, so nothing was done. Use Michi’s own pages, or an app.",
        ));
    }
    request.headers().get(header::AUTHORIZATION).map(token_in).transpose()
}

/// The token in the `Authorization` header.
fn token_in(authorization: &HeaderValue) -> Result<String> {
    authorization
        .to_str()
        .ok()
        .and_then(|value| value.split_once(' '))
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
        .map(|(_, token)| token.trim().to_owned())
        .ok_or_else(|| {
            unauthorized(
                "The Authorization header has no token in it. Send “Authorization: Bearer michi_…”, \
                 or leave the header out.",
            )
        })
}

async fn device(app: &App, token: String, what_to_do: &str) -> Result<Caller> {
    match app.look(move |conn, now| Ok(devices::seen(conn, &token, now)?)).await? {
        Some(device) => Ok(Caller { device_id: Some(device.id), read_only: device.read_only }),
        None => {
            Err(unauthorized(format!("This token doesn’t work: it is unknown or was revoked. {what_to_do}")))
        }
    }
}

/// Whether a browser sent this for a page that isn't Michi's own. It says so
/// in two ways, and either is enough: `Origin` comes with every change, and is
/// `null` for a page that hides where it is from; `Sec-Fetch-Site` also comes
/// with a link or a picture. A program sends neither.
fn is_from_another_site(request: &Request) -> bool {
    let headers = request.headers();
    let mut from = headers.get_all(FETCH_SITE).iter();
    from.any(|site| site != "same-origin" && site != "none")
        || headers.get_all(header::ORIGIN).iter().any(|origin| !is_our_origin(origin, request))
}

fn is_our_origin(origin: &HeaderValue, request: &Request) -> bool {
    let origin = origin.to_str().ok().and_then(|origin| origin.split_once("://"));
    let (Some((scheme, site)), Some(host)) = (origin, host_of(request)) else { return false };
    let secure = scheme == "https" || (scheme == "http" && is_this_machine(&host));
    secure && site.eq_ignore_ascii_case(host.as_str())
}
