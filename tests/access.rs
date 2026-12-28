//! Who may call: anyone who can reach Michi, without a token. What is refused are
//! pages of other websites, other names for this address, and tokens that
//! don't work.

use std::collections::BTreeMap;

use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Method, Request, header};
use chrono::{DateTime, Utc};
use michi::api::{self, App};
use michi::kept::Store;
use michi::{db, devices};
use rusqlite::Connection;
use serde_json::{Value, json};
use tower::ServiceExt;

const SITE: &str = "sec-fetch-site";

/// Friday, 20:00 in London.
fn friday() -> DateTime<Utc> {
    "2026-12-18T20:00:00Z".parse().unwrap()
}

/// Every call, with an address that exists where that matters.
fn every_call() -> Vec<(Method, &'static str)> {
    vec![
        (Method::GET, "/today"),
        (Method::GET, "/days/2026-12-18"),
        (Method::GET, "/history?from=2026-12-01&to=2026-12-18"),
        (Method::GET, "/stats/summary?range=week"),
        (Method::GET, "/stats/series?by=week"),
        (Method::GET, "/stats/speed?by=week"),
        (Method::GET, "/stats/anki?by=week"),
        (Method::GET, "/anki/cards"),
        (Method::GET, "/anki/coming"),
        (Method::GET, "/stats/habits?year=2026"),
        (Method::GET, "/stats/words?by=week"),
        (Method::POST, "/words"),
        (Method::GET, "/words/1/lines"),
        (Method::GET, "/lines"),
        (Method::DELETE, "/lines"),
        (Method::POST, "/lines/search"),
        (Method::POST, "/lines/recount"),
        (Method::GET, "/stats/kanji"),
        (Method::GET, "/kanji"),
        (Method::GET, "/kanji/x"),
        (Method::GET, "/titles"),
        (Method::GET, "/titles/x"),
        (Method::PATCH, "/titles/x"),
        (Method::GET, "/titles/x/sessions"),
        (Method::POST, "/titles/x/join"),
        (Method::POST, "/titles/x/split"),
        (Method::GET, "/titles/x/cover"),
        (Method::PUT, "/titles/x/cover"),
        (Method::DELETE, "/titles/x/cover"),
        (Method::PUT, "/titles/x/facts"),
        (Method::PATCH, "/titles/x/facts"),
        (Method::POST, "/titles/x/facts/undo"),
        (Method::GET, "/titles/x/suggestions"),
        (Method::POST, "/titles/x/suggestions"),
        (Method::GET, "/titles/x/suggestions/0/picture"),
        (Method::GET, "/settings"),
        (Method::PATCH, "/settings"),
        (Method::GET, "/devices"),
        (Method::POST, "/devices/x/revoke"),
        (Method::GET, "/anki/decks"),
        (Method::PATCH, "/anki/decks/1"),
        (Method::GET, "/anki/note-types"),
        (Method::PATCH, "/anki/note-types/1"),
        (Method::GET, "/goals"),
        (Method::PUT, "/goals"),
        (Method::POST, "/plans"),
        (Method::PATCH, "/plans/x"),
        (Method::DELETE, "/plans/x"),
        (Method::PUT, "/rest-days"),
        (Method::GET, "/milestones"),
        (Method::POST, "/milestones/seen"),
        (Method::GET, "/recaps"),
        (Method::GET, "/wrapped?range=year"),
        (Method::GET, "/achievements"),
        (Method::POST, "/achievements/seen"),
        (Method::GET, "/activities"),
        (Method::POST, "/activities"),
        (Method::PATCH, "/activities/x"),
        (Method::POST, "/entries"),
        (Method::PATCH, "/entries/x"),
        (Method::DELETE, "/entries/x"),
        (Method::POST, "/entries/x/restore"),
        (Method::POST, "/timer/start"),
        (Method::POST, "/timer/stop"),
        (Method::POST, "/ingest/telly"),
        (Method::POST, "/ingest/bsm"),
        (Method::GET, "/ingest/status"),
        (Method::GET, "/nothing/here"),
    ]
}

/// A log with a goal, eight days of reading, a timer that is running, and
/// something from an app.
struct Site {
    app: App,
    token: String,
    reader: String,
}

type Headers<'a> = &'a [(&'a str, &'a str)];

impl Site {
    async fn new() -> Self {
        let mut conn = Connection::open_in_memory().unwrap();
        db::prepare(&mut conn).unwrap();
        let token = devices::add(&conn, "Pixel").unwrap();
        let reader = devices::add_read_only(&conn, "Desk display").unwrap();
        let mut app = App::new(conn, "michi.example");
        app.clock = friday;
        let site = Self { app, token, reader };
        for day in 11..=18 {
            let start = format!("2026-12-{day}T10:00:00Z");
            let entry = json!({ "activity": "Reading", "title": "こころ", "start": start, "minutes": 60, "characters": 9000 });
            site.send(Method::POST, "/entries", entry).await;
        }
        let goal = json!({ "goals": [{ "kind": "daily_minutes", "target": 60 }] });
        site.send(Method::PUT, "/goals", goal).await;
        site.send(Method::POST, "/timer/start", json!({ "activity": "Study" })).await;
        site.send(Method::POST, "/ingest/telly", episode()).await;
        site
    }

    async fn ask(
        &self,
        method: &Method,
        path: &str,
        headers: Headers<'_>,
        body: &str,
    ) -> (u16, HeaderMap, Value) {
        let mut request = Request::builder().method(method).uri(path);
        if !headers.iter().any(|(name, _)| *name == "host") {
            request = request.header("host", "michi.example");
        }
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let request = request.body(Body::from(body.to_owned())).unwrap();
        let response = api::router(self.app.clone()).oneshot(request).await.unwrap();
        let (status, headers) = (response.status().as_u16(), response.headers().clone());
        let body = to_bytes(response.into_body(), 1 << 24).await.unwrap();
        (status, headers, serde_json::from_slice(&body).unwrap_or_default())
    }

    /// As an app without a token sends it.
    async fn send(&self, method: Method, path: &str, body: Value) -> Value {
        let (status, _, json) = self.ask(&method, &format!("/api/v1{path}"), &[], &body.to_string()).await;
        assert!((200..300).contains(&status), "{method} {path}: {status} {json}");
        json
    }

    /// Every row of every table.
    async fn everything(&self) -> BTreeMap<String, Vec<String>> {
        let read = |conn: &mut Store, _| {
            let tables: Vec<String> = conn
                .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'")?
                .query_map([], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            let mut all = BTreeMap::new();
            for table in tables {
                let mut statement = conn.prepare(&format!("SELECT * FROM {table}"))?;
                let columns = statement.column_count();
                let rows = statement
                    .query_map([], |row| {
                        (0..columns)
                            .map(|i| Ok(format!("{:?}", row.get_ref(i)?)))
                            .collect::<rusqlite::Result<_>>()
                    })?
                    .collect::<rusqlite::Result<Vec<Vec<String>>>>()?;
                all.insert(table, rows.iter().map(|row| row.join(", ")).collect());
            }
            Ok(all)
        };
        self.app.run(read).await.unwrap()
    }
}

fn episode() -> Value {
    json!({ "rows": [{ "id": 1, "show_title": "Yuru Camp", "episode": 5, "seconds": 1380, "lines": 310, "chars": 3700,
        "started_at": 1797617700000_i64, "ended_at": 1797619140000_i64 }] })
}

fn bearer(token: &str) -> String {
    format!("Bearer {token}")
}

/// What a browser sends along when a page of another website asks.
const OTHER_SITES: &[Headers<'static>] = &[
    &[("origin", "https://evil.example")],
    &[("origin", "https://evil.example"), (SITE, "cross-site")],
    // From a sandboxed frame, a file, or after a redirect.
    &[("origin", "null")],
    &[("origin", "null"), (SITE, "cross-site")],
    &[("origin", "")],
    // Almost this site.
    &[("origin", "http://michi.example")],
    &[("origin", "https://other.michi.example")],
    &[("origin", "https://michi.example.evil.example")],
    &[("origin", "https://michi.example:444")],
    &[("origin", "https://ciphey.example"), (SITE, "same-site")],
    // A picture, a link or a script has no Origin.
    &[(SITE, "cross-site")],
    &[(SITE, "same-site")],
    // One right and one wrong.
    &[("origin", "https://michi.example"), (SITE, "cross-site")],
    &[("origin", "https://evil.example"), (SITE, "same-origin")],
    &[("origin", "https://michi.example"), ("origin", "https://evil.example")],
    // The cookie of older versions, which a browser can still have.
    &[("origin", "https://evil.example"), ("cookie", "__Host-michi=0123")],
];

fn no_other_page_can_read(headers: &HeaderMap) -> bool {
    !headers.keys().any(|name| name.as_str().starts_with("access-control-"))
}

#[tokio::test]
async fn no_call_needs_a_token() {
    let site = Site::new().await;
    for (method, path) in every_call() {
        let (status, headers, json) = site.ask(&method, &format!("/api/v1{path}"), &[], "").await;
        assert!(![401, 403].contains(&status), "{method} {path}: {status} {json}");
        assert!(no_other_page_can_read(&headers), "{method} {path}: {headers:?}");
    }
}

#[tokio::test]
async fn a_token_that_is_sent_is_checked() {
    let site = Site::new().await;
    let before = site.everything().await;
    let old = site.app.run(|conn, _| Ok(devices::add(conn, "Old phone")?)).await.unwrap();
    site.app.run(|conn, _| Ok(devices::revoke(conn, "Old phone")?)).await.unwrap();
    let old = bearer(&old);
    for (method, path) in every_call() {
        for authorization in [&old, "Bearer michi_wrong", "Bearer ", "Bearer", "Basic abc", ""] {
            let headers = [("authorization", authorization)];
            let (status, headers, json) = site.ask(&method, &format!("/api/v1{path}"), &headers, "").await;
            assert_eq!(status, 401, "{method} {path} with “{authorization}”: {json}");
            assert_eq!(headers[header::WWW_AUTHENTICATE], "Bearer");
            let error = json["error"].as_str().unwrap();
            assert!(error.contains("token") && !error.contains("michi token add"), "{error}");
        }
        for (token, may_change) in [(&site.token, true), (&site.reader, false)] {
            let token = bearer(token);
            let headers = [("authorization", token.as_str())];
            let (status, _, json) = site.ask(&method, &format!("/api/v1{path}"), &headers, "").await;
            assert_ne!(status, 401, "{method} {path}: {json}");
            assert_eq!(status == 403, !may_change && !method.is_safe(), "{method} {path}: {status} {json}");
        }
    }
    // Nothing above had a body that changes anything.
    assert_eq!(site.everything().await["entries"].len(), before["entries"].len());
}

#[tokio::test]
async fn a_revoked_token_stops_working_and_the_others_go_on() {
    let site = Site::new().await;
    let today = async |token: &str| {
        let (status, _, json) =
            site.ask(&Method::GET, "/api/v1/today", &[("authorization", &bearer(token))], "").await;
        (status, json.to_string())
    };
    assert_eq!(today(&site.token).await.0, 200);
    site.app.run(|conn, _| Ok(devices::revoke(conn, "Pixel")?)).await.unwrap();
    let (status, answer) = today(&site.token).await;
    assert!(status == 401 && answer.contains("revoked") && !answer.contains(&site.token), "{answer}");
    assert_eq!(today(&site.reader).await.0, 200);
}

#[tokio::test]
async fn pages_of_other_sites_can_do_nothing() {
    let site = Site::new().await;
    let entry = site.send(Method::GET, "/today", Value::Null).await["entries"][0]["id"].clone();
    let entry = format!("/entries/{}", entry.as_str().unwrap());
    let before = site.everything().await;

    // Each would work from Michi's own page: see the next test.
    let add = json!({ "activity": "Reading", "minutes": 25 }).to_string();
    let form = "--XX\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a\"\r\n\r\nSQLite format 3\0\r\n--XX--\r\n";
    let rows = episode().to_string().replace("\"id\":1", "\"id\":2");
    let writes = [
        // What a page can send without asking first: a form, an upload, text.
        (Method::POST, "/entries", "text/plain", add.as_str()),
        (Method::POST, "/entries", "application/x-www-form-urlencoded", add.as_str()),
        (Method::POST, "/ingest/telly", "text/plain", rows.as_str()),
        (Method::POST, "/ingest/telly", "multipart/form-data; boundary=XX", form),
        (Method::POST, "/ingest/anki", "text/plain", ""),
        (Method::POST, "/timer/stop", "text/plain", ""),
        // And what a browser would ask for first.
        (Method::POST, "/entries", "application/json", add.as_str()),
        (
            Method::PUT,
            "/goals",
            "application/json",
            "{\"goals\":[{\"kind\":\"daily_minutes\",\"target\":null}]}",
        ),
        (Method::PATCH, "/settings", "application/json", "{\"rollover_hour\":9}"),
        (Method::PATCH, &entry, "application/json", "{\"minutes\":1}"),
        (Method::DELETE, &entry, "text/plain", ""),
    ];
    let token = bearer(&site.token);
    for from in OTHER_SITES {
        for (method, path, kind, body) in &writes {
            // A token doesn't help: no program sends these headers.
            for token in [None, Some(token.as_str())] {
                let mut headers = from.to_vec();
                headers.push(("content-type", kind));
                headers.extend(token.map(|token| ("authorization", token)));
                let (status, answer, json) =
                    site.ask(method, &format!("/api/v1{path}"), &headers, body).await;
                assert_eq!(status, 403, "{method} {path} from {from:?}: {json}");
                assert!(no_other_page_can_read(&answer), "{answer:?}");
            }
        }
        // Reading, and asking what is allowed.
        for (method, path) in every_call() {
            for method in [method, Method::GET, Method::OPTIONS] {
                let (status, answer, _) = site.ask(&method, &format!("/api/v1{path}"), from, "").await;
                assert_eq!(status, 403, "{method} {path} from {from:?}");
                assert!(no_other_page_can_read(&answer), "{answer:?}");
            }
        }
    }
    assert_eq!(site.everything().await, before);
}

#[tokio::test]
async fn michis_own_pages_and_programs_can() {
    let site = Site::new().await;
    let own: [Headers; 4] = [
        &[("origin", "https://michi.example"), (SITE, "same-origin")],
        // Older browsers send only this one.
        &[("origin", "https://michi.example")],
        &[("host", "localhost:27800"), ("origin", "http://localhost:27800")],
        &[],
    ];
    for (index, headers) in own.iter().enumerate() {
        let body =
            json!({ "activity": "Reading", "minutes": 1, "source_key": index.to_string() }).to_string();
        let (status, _, json) = site.ask(&Method::POST, "/api/v1/entries", headers, &body).await;
        assert_eq!(status, 201, "{headers:?}: {json}");
    }
    // An address that was typed in.
    assert_eq!(site.ask(&Method::GET, "/api/v1/today", &[(SITE, "none")], "").await.0, 200);
    // The pages can be opened from anywhere, and have nothing of theirs in them.
    let (status, headers, _) = site.ask(&Method::GET, "/", &[(SITE, "cross-site")], "").await;
    assert_eq!(status, 200);
    assert!(no_other_page_can_read(&headers));
    assert!(!headers.contains_key(header::SET_COOKIE));
}

#[tokio::test]
async fn only_this_sites_name_is_answered() {
    let site = Site::new().await;
    let before = site.everything().await;
    for (host, expected) in [
        ("michi.example", 200),
        ("MICHI.example:443", 200),
        ("127.0.0.1:27800", 200),
        ("[::1]:27800", 200),
        ("localhost", 200),
        ("evil.example", 421),
        ("michi.example.evil.example", 421),
        ("127.0.0.1.evil.example", 421),
        ("", 421),
    ] {
        let (status, _, json) = site.ask(&Method::GET, "/api/v1/settings", &[("host", host)], "").await;
        assert_eq!(status, expected, "{host}: {json}");
        if expected == 421 {
            // To the browser, such a page is even asking its own site.
            let origin = format!("https://{host}");
            let headers = [("host", host), ("origin", &origin), (SITE, "same-origin")];
            let body = json!({ "activity": "Reading", "minutes": 25 }).to_string();
            for path in ["/api/v1/entries", "/mcp"] {
                assert_eq!(site.ask(&Method::POST, path, &headers, &body).await.0, 421, "{host} {path}");
            }
        }
    }
    assert_eq!(site.everything().await, before);
}

/// A link or a picture on another page can only ever ask with GET.
#[tokio::test]
async fn reading_changes_nothing_in_the_log() {
    let site = Site::new().await;
    let before = site.everything().await;
    let mut calls: Vec<String> = every_call().iter().map(|(_, path)| format!("/api/v1{path}")).collect();
    calls.extend(
        ["/", "/shelf", "/goals", "/achievements", "/history", "/charts", "/settings", "/health"]
            .map(String::from),
    );
    calls.push("/mcp".into());
    for method in [Method::GET, Method::HEAD] {
        for path in &calls {
            site.ask(&method, path, &[], "").await;
        }
    }
    let mut after = site.everything().await;
    // The only things noted: milestones and achievements the log had reached
    // already. They come from the log and don't change it.
    let noted = after.insert("milestones".into(), before["milestones"].clone()).unwrap();
    assert!(!noted.is_empty());
    let earned = after.insert("achievements".into(), before["achievements"].clone()).unwrap();
    assert!(!earned.is_empty());
    // The day from which on an achievement is news.
    after.get_mut("settings").unwrap().retain(|row| before["settings"].contains(row));
    assert_eq!(after, before);
    let new = site.send(Method::GET, "/today", Value::Null).await["milestones_new"].clone();
    assert!(new.as_array().unwrap().iter().any(|milestone| milestone["key"] == "streak:7"), "{new}");
}

#[tokio::test]
async fn a_token_is_seen_and_a_call_without_one_leaves_no_device() {
    let site = Site::new().await;
    let known = async || site.app.run(|conn, _| Ok(devices::devices(conn)?)).await.unwrap();
    assert!(known().await.iter().all(|device| device.last_seen_at.is_none()));
    site.ask(&Method::GET, "/api/v1/today", &[("authorization", &bearer(&site.token))], "").await;
    let seen: Vec<_> = known().await.iter().map(|device| device.last_seen_at).collect();
    assert_eq!(seen, [Some(friday()), None]);
}

/// A phone that sent its list with a token, and sends it again without one.
#[tokio::test]
async fn an_entry_is_the_same_with_and_without_a_token() {
    let site = Site::new().await;
    let entries = async || site.everything().await["entries"].len();
    let before = entries().await;
    let token = bearer(&site.token);
    let with = [("authorization", token.as_str())];
    for (key, orders) in [("a", [&with[..], &[], &with[..]]), ("b", [&[], &with[..], &[]])] {
        let body = json!({ "activity": "Reading", "minutes": 25, "source_key": key }).to_string();
        let mut answers = Vec::new();
        for headers in orders {
            answers.push(site.ask(&Method::POST, "/api/v1/entries", headers, &body).await);
        }
        assert_eq!(answers.iter().map(|answer| answer.0).collect::<Vec<_>>(), [201, 200, 200], "{key}");
        assert!(answers.iter().all(|answer| answer.2 == answers[0].2), "{key}");
    }
    assert_eq!(entries().await, before + 2);
}
