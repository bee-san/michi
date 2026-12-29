//! The pages, their files and the health check. tests/api.rs has the
//! rest.

use axum::body::{Body, to_bytes};
use axum::http::request::Builder;
use axum::http::{Request, StatusCode, header};
use axum::response::Response;
use michi::{api, db};
use rusqlite::Connection;
use serde_json::{Value, json};
use tower::ServiceExt;

async fn answer(conn: Connection, request: Builder) -> Response {
    let request = request.header(header::HOST, "localhost").body(Body::empty()).unwrap();
    let app = api::App::new(conn, "michi.example");
    api::router(app).oneshot(request).await.unwrap()
}

async fn get(conn: Connection, path: &str) -> (StatusCode, String, Vec<u8>) {
    let response = answer(conn, Request::get(path)).await;
    let kind = response
        .headers()
        .get(header::CONTENT_TYPE)
        .map(|value| value.to_str().unwrap().to_owned())
        .unwrap_or_default();
    let status = response.status();
    (status, kind, to_bytes(response.into_body(), 1 << 20).await.unwrap().to_vec())
}

fn fresh() -> Connection {
    let mut conn = Connection::open_in_memory().unwrap();
    db::prepare(&mut conn).unwrap();
    conn
}

#[tokio::test]
async fn health_says_the_version_and_that_the_database_works() {
    for path in ["/health", "/api/v1/health"] {
        let (status, kind, body) = get(fresh(), path).await;
        assert_eq!((status, kind.as_str()), (StatusCode::OK, "application/json"));
        assert_eq!(
            serde_json::from_slice::<Value>(&body).unwrap(),
            json!({ "status": "ok", "version": env!("CARGO_PKG_VERSION"), "db": { "ok": true, "schema": 17 } })
        );
    }
}

#[tokio::test]
async fn health_is_503_when_the_database_is_broken_and_keeps_the_reason_to_itself() {
    let conn = fresh();
    conn.execute_batch("DROP TABLE zones").unwrap();
    let (status, _, body) = get(conn, "/health").await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap(),
        json!({ "status": "error", "version": env!("CARGO_PKG_VERSION"), "db": { "ok": false, "schema": null } })
    );
}

#[tokio::test]
async fn every_page_is_the_same_file_and_runs_only_its_own_scripts() {
    for path in ["/", "/shelf", "/goals", "/history", "/charts", "/settings"] {
        let response = answer(fresh(), Request::get(path)).await;
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        let policy = response.headers()[header::CONTENT_SECURITY_POLICY].to_str().unwrap();
        assert!(policy.contains("default-src 'none'") && !policy.contains("unsafe"), "{policy}");
    }
    let (status, kind, body) = get(fresh(), "/nothing").await;
    assert_eq!((status, kind.as_str()), (StatusCode::NOT_FOUND, "text/html; charset=utf-8"));
    assert!(String::from_utf8(body).unwrap().contains("/app.js\""));
}

/// The scripts that a page needs are named in it, so that they come at once. Each
/// address has the version in it and is kept, and one of another version is gone.
#[tokio::test]
async fn a_page_names_its_own_scripts_and_a_browser_keeps_them() {
    for (path, own, other) in [
        ("/", "today.js", "charts.js"),
        ("/shelf", "shelf.js", "titles.js"),
        ("/shelf?type=novel&title=1", "titles.js", "settings.js"),
        ("/charts", "charts.js", "settings.js"),
        ("/achievements", "achievements.js", "charts.js"),
    ] {
        let page = String::from_utf8(get(fresh(), path).await.2).unwrap();
        let early: Vec<&str> = page
            .split("<link rel=\"modulepreload\" href=\"")
            .skip(1)
            .map(|rest| rest.split('"').next().unwrap())
            .collect();
        for name in ["app.js", "kit.js", "signs.js", own] {
            assert_eq!(
                early.iter().filter(|link| link.ends_with(&format!("/{name}"))).count(),
                1,
                "{path}: {name}"
            );
        }
        assert!(!early.iter().any(|link| link.ends_with(&format!("/{other}"))), "{path}: {other}");
        assert!(!page.contains("<!-- scripts -->"));
        let own_files = page.split('"').filter(|part| part.starts_with("/assets/v/"));
        for link in own_files {
            let response = answer(fresh(), Request::get(link)).await;
            assert_eq!(response.status(), StatusCode::OK, "{link}");
            assert!(
                response.headers()[header::CACHE_CONTROL].to_str().unwrap().contains("immutable"),
                "{link}"
            );
        }
    }
    assert_eq!(get(fresh(), "/assets/v/0123456789abcdef/app.js").await.0, StatusCode::NOT_FOUND);
}

/// The pictures for a tab and a home screen are there, and as large as they say.
#[tokio::test]
async fn every_icon_is_served_in_its_size() {
    let named =
        include_str!("../src/web/index.html").to_owned() + include_str!("../src/web/michi.webmanifest");
    let mut icons = 0;
    for file in std::fs::read_dir("src/web/icons").unwrap() {
        let name = file.unwrap().file_name().into_string().unwrap();
        icons += 1;
        assert!(named.contains(&format!("/assets/icons/{name}")), "{name} is named nowhere");
        let (status, kind, body) = get(fresh(), &format!("/assets/icons/{name}")).await;
        assert_eq!((status, kind.as_str()), (StatusCode::OK, "image/png"), "{name}");
        let size: u32 = name.trim_end_matches(".png").rsplit('-').next().unwrap().parse().unwrap();
        assert_eq!(body[16..24], [size.to_be_bytes(), size.to_be_bytes()].concat(), "{name}");
    }
    assert_eq!(icons, named.matches("/assets/icons/").count());
    assert_eq!(get(fresh(), "/assets/icons/other.png").await.0, StatusCode::NOT_FOUND);
}

/// A file that is in the folder but not in the list would be missing only in
/// a browser.
#[tokio::test]
async fn every_file_of_the_pages_is_served() {
    let mut files = 0;
    for file in std::fs::read_dir("src/web").unwrap() {
        let file = file.unwrap();
        let name = file.file_name().into_string().unwrap();
        if name == "index.html" || file.path().is_dir() {
            continue;
        }
        files += 1;
        let (status, kind, body) = get(fresh(), &format!("/assets/{name}")).await;
        assert_eq!(status, StatusCode::OK, "{name}");
        assert_eq!(kind.contains("javascript"), name.ends_with(".js"), "{name}: {kind}");
        assert_eq!(body, std::fs::read(format!("src/web/{name}")).unwrap(), "{name}");
    }
    assert!(files > 10);
    assert_eq!(get(fresh(), "/assets/nothing.js").await.0, StatusCode::NOT_FOUND);
}

/// Each file of the font is there under the name that app.css has or letters.js makes, and
/// is kept. No sign is in two of them.
#[tokio::test]
async fn every_file_of_the_font_is_served() {
    let signs = include_str!("../src/web/signs.js").split('"').nth(1).unwrap();
    let mut all: Vec<char> = signs.chars().filter(|sign| *sign != ' ').collect();
    let many = all.len();
    all.sort_unstable();
    all.dedup();
    assert_eq!((all.len(), many), (many, 8090));
    assert!(include_str!("../src/web/letters.js").contains("url(/assets/fonts/seed2-800-${n}.woff2)"));
    let japanese: String =
        (0..signs.split(' ').count()).map(|n| format!("url(/assets/fonts/seed2-800-{n}.woff2)")).collect();
    let lengths: Vec<usize> = include_str!("../src/web/fonts/japanese.txt")
        .split_whitespace()
        .map(|length| length.parse().unwrap())
        .collect();
    assert_eq!(japanese.matches("url(").count(), lengths.len());
    assert_eq!(
        std::fs::metadata("src/web/fonts/japanese.bin").unwrap().len(),
        lengths.iter().sum::<usize>() as u64
    );
    let mut files = 0;
    for sheet in [include_str!("../src/web/app.css"), &japanese] {
        for part in sheet.split("url(").skip(1).filter(|part| part.contains(".woff2)")) {
            let path = part.split(')').next().unwrap();
            let response = answer(fresh(), Request::get(path)).await;
            assert_eq!(response.status(), StatusCode::OK, "{path}");
            assert_eq!(response.headers()[header::CONTENT_TYPE], "font/woff2");
            assert!(response.headers()[header::CACHE_CONTROL].to_str().unwrap().contains("immutable"));
            let body = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
            assert_eq!(&body[..4], b"wOF2", "{path}");
            files += 1;
        }
    }
    assert_eq!(files, lengths.len() + 2);
    for name in ["other.woff2", "seed2-800-9999.woff2", "seed2-800-x.woff2"] {
        assert_eq!(get(fresh(), &format!("/assets/fonts/{name}")).await.0, StatusCode::NOT_FOUND);
    }
}

#[tokio::test]
async fn a_file_the_browser_has_already_isnt_sent_again() {
    let first = answer(fresh(), Request::get("/assets/app.css")).await;
    let tag = first.headers()[header::ETAG].clone();
    let again = answer(fresh(), Request::get("/assets/app.css").header(header::IF_NONE_MATCH, tag)).await;
    assert_eq!(again.status(), StatusCode::NOT_MODIFIED);
    let old = answer(fresh(), Request::get("/assets/app.css").header(header::IF_NONE_MATCH, "\"old\"")).await;
    assert_eq!(old.status(), StatusCode::OK);
}
