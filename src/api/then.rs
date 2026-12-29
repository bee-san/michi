//! A change and what a page shows after it, in one answer. A page that saves needs its
//! numbers again, and would else go to the server twice: once to save, and once to ask.
//!
//! It names its calls in the header `Michi-Then`, with spaces between them. The answer is
//! then `{"answer": …, "then": {"/today": …}}`. If the change is refused, or without the
//! header, the answer is as ever.

use axum::Router;
use axum::body::{Body, Bytes, to_bytes};
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use serde_json::Value;
use tower::ServiceExt;

const THEN: HeaderName = HeaderName::from_static("michi-then");

/// No page has more calls than this.
const MOST: usize = 16;

/// `reads` is the API once more, for the calls that come after the change.
pub async fn answer_both(State(reads): State<Router>, mut request: Request, next: Next) -> Response {
    let asked = request.headers_mut().remove(THEN);
    let asked = asked.filter(|_| !request.method().is_safe());
    let Some(asked) = asked.as_ref().and_then(|asked| asked.to_str().ok()) else {
        return next.run(request).await;
    };
    let headers = who_asks(request.headers());
    let response = next.run(request).await;
    if !is_json(&response) {
        return response;
    }
    let (parts, body) = response.into_parts();
    // It is in memory already, so this can't fail.
    let answer = whole(body).await.unwrap_or_default();
    let mut both = Vec::with_capacity(answer.len() + 16 * 1024);
    both.extend_from_slice(b"{\"answer\":");
    both.extend_from_slice(&answer);
    both.extend_from_slice(b",\"then\":{");
    let mut first = true;
    // All at once, as a page would ask.
    let paths = asked.split_ascii_whitespace().take(MOST);
    let answers: Vec<_> = paths
        .map(|path| (path, tokio::spawn(read(reads.clone(), path.to_owned(), headers.clone()))))
        .collect();
    for (path, answer) in answers {
        // What can't be answered is left out, and the page asks for it itself.
        let Ok(Some(answer)) = answer.await else { continue };
        if !first {
            both.push(b',');
        }
        first = false;
        both.extend_from_slice(Value::from(path).to_string().as_bytes());
        both.push(b':');
        both.extend_from_slice(&answer);
    }
    both.extend_from_slice(b"}}");
    let json = HeaderValue::from_static("application/json");
    (parts.status, [(header::CONTENT_TYPE, json)], both).into_response()
}

/// What says who is asking, which holds for the calls after it too.
fn who_asks(headers: &HeaderMap) -> HeaderMap {
    let same = |(name, _): &(&HeaderName, &HeaderValue)| {
        [header::HOST, header::ORIGIN, header::AUTHORIZATION].contains(name)
            || name.as_str().starts_with("sec-fetch-")
    };
    headers.iter().filter(same).map(|(name, value)| (name.clone(), value.clone())).collect()
}

async fn whole(body: Body) -> Option<Bytes> {
    to_bytes(body, usize::MAX).await.ok()
}

/// Whether it went well and is JSON, and no picture or file.
fn is_json(response: &Response) -> bool {
    let kind = response.headers().get(header::CONTENT_TYPE);
    response.status().is_success()
        && kind.is_some_and(|kind| kind.as_bytes().starts_with(b"application/json"))
}

async fn read(reads: Router, path: String, headers: HeaderMap) -> Option<Bytes> {
    let mut request = Request::get(path).body(Body::empty()).ok()?;
    *request.headers_mut() = headers;
    let response = reads.oneshot(request).await.ok()?;
    if !is_json(&response) {
        return None;
    }
    whole(response.into_body()).await
}
