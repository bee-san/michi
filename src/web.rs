//! The pages (docs/UI.md). They are one HTML file and a few scripts that call
//! the API like any device, so the API stays the one source of truth. The files
//! in src/web/ are built into the program as they are: there is no build step.

use std::collections::HashMap;
use std::sync::LazyLock;

use axum::Router;
use axum::extract::{Path, RawQuery};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;

use crate::api::App;
use crate::devices::token_hash;

/// The addresses of the pages. app.js has the same list.
const PAGES: &[&str] = &["/", "/shelf", "/goals", "/achievements", "/history", "/charts", "/settings"];

const SCRIPT: &str = "text/javascript; charset=utf-8";

macro_rules! files {
    ($($name:literal: $kind:expr,)+) => {
        &[$(($name, $kind, include_str!(concat!("web/", $name)))),+]
    };
}

/// Name, type and text of everything under /assets/.
const FILES: &[(&str, &str, &str)] = files! {
    "achievements.js": SCRIPT,
    "anki.js": SCRIPT,
    "app.css": "text/css; charset=utf-8",
    "app.js": SCRIPT,
    "asks.js": SCRIPT,
    "badges.js": SCRIPT,
    "chart.js": SCRIPT,
    "charts.js": SCRIPT,
    "covers.js": SCRIPT,
    "days.js": SCRIPT,
    "dialogs.js": SCRIPT,
    "goals.js": SCRIPT,
    "habits.js": SCRIPT,
    "history.js": SCRIPT,
    "kanji.js": SCRIPT,
    "kit.js": SCRIPT,
    "now.js": SCRIPT,
    "parts.js": SCRIPT,
    "plans.js": SCRIPT,
    "recaps.js": SCRIPT,
    "road.js": SCRIPT,
    "settings.js": SCRIPT,
    "shelf.js": SCRIPT,
    "signs.js": SCRIPT,
    "speed.js": SCRIPT,
    "squares.js": SCRIPT,
    "theme.js": SCRIPT,
    "timezone.js": SCRIPT,
    "titles.js": SCRIPT,
    "today.js": SCRIPT,
    "wall.js": SCRIPT,
    "words.js": SCRIPT,
    "letters.js": SCRIPT,
    "lines.js": SCRIPT,
    "wrapped.js": SCRIPT,
    "wrapped-art.js": SCRIPT,
    "year.js": SCRIPT,
    "zones.js": SCRIPT,
    "icon.svg": "image/svg+xml",
    "michi.webmanifest": "application/manifest+json",
};

/// LINE Seed JP: its letters in both weights, and then the bold weight for Japanese,
/// a few signs to a file. scripts/fonts.py makes all of them, and signs.js, which says
/// which signs are in which file.
const FONTS: &[(&str, &str, &[u8])] = &[
    ("seed2-400.woff2", "font/woff2", include_bytes!("web/fonts/seed2-400.woff2")),
    ("seed2-800.woff2", "font/woff2", include_bytes!("web/fonts/seed2-800.woff2")),
];

/// The Japanese files one after the other, `seed2-800-0.woff2` first.
static JAPANESE: LazyLock<Vec<&[u8]>> = LazyLock::new(|| {
    let mut rest: &[u8] = include_bytes!("web/fonts/japanese.bin");
    let lengths = include_str!("web/fonts/japanese.txt").split_whitespace();
    lengths
        .map(|length| rest.split_off(..length.parse().expect("it is a length")).expect("it is that long"))
        .collect()
});

/// What a phone puts on its home screen, and a browser on a tab. All of them are
/// drawn from icon.svg by scripts/icons.mjs.
macro_rules! icons {
    ($($name:literal)+) => {
        &[$(($name, include_bytes!(concat!("web/icons/", $name)))),+]
    };
}
const ICONS: &[(&str, &[u8])] = icons! {
    "tab-16.png" "tab-32.png" "tab-48.png" "home-180.png" "home-192.png" "home-512.png" "mask-512.png" "mono-512.png"
};

/// Only Michi's own files run, and no other site can put a page in a frame.
/// Titles come from other apps, so nothing in one may ever run as a script.
const POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; \
     font-src 'self'; connect-src 'self'; manifest-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

pub fn pages() -> Router<App> {
    let pages = PAGES.iter().fold(Router::new(), |router, page| {
        router.route(
            page,
            get(move |RawQuery(query): RawQuery| async move { page_file(&PAGE[view_of(page, query)]) }),
        )
    });
    pages
        .route("/assets/{name}", get(asset))
        .route("/assets/v/{version}/{name}", get(kept_asset))
        .route("/assets/icons/{name}", get(icon))
        .route("/assets/fonts/{name}", get(font))
}

const INDEX: &str = include_str!("web/index.html");

/// Changes with every file, so that a browser never mixes two versions.
static VERSION: LazyLock<String> = LazyLock::new(|| {
    let all: String = FILES.iter().map(|file| file.2).chain([INDEX]).collect();
    token_hash(&all)[..16].into()
});

/// The scripts that one needs, itself first: those it imports, and theirs. Not the
/// ones it asks for later with `import()`.
fn scripts_of(name: &str, found: &mut Vec<&'static str>) {
    let Some((name, _, text)) = FILES.iter().find(|file| file.0 == name) else { return };
    if found.contains(name) {
        return;
    }
    found.push(name);
    for part in text.split(" from \"./").skip(1) {
        scripts_of(part.split('"').next().unwrap_or_default(), found);
    }
}

/// Each page with the addresses of its own files, which a browser keeps until they
/// change, and with all the scripts it is going to need, so that they come at once
/// and not one after the other. The last one is for an address without a page.
static PAGE: LazyLock<HashMap<&str, String>> = LazyLock::new(|| {
    let views = VIEWS.iter().map(|view| (view.2, made_page(&[view.0, view.2])));
    PAGES.iter().chain(&["/nothing"]).map(|page| (*page, made_page(&[page]))).chain(views).collect()
});

/// What has the address of a page and scripts of its own as well: the page, how a part
/// of its query begins, and the script.
const VIEWS: &[(&str, &str, &str)] = &[
    ("/shelf", "title=", "/titles"),
    ("/goals", "wrapped=", "/wrapped-art"),
    ("/charts", "show=anki", "/anki"),
    ("/charts", "show=words", "/words"),
    ("/charts", "show=kanji", "/kanji"),
];

fn view_of(page: &'static str, query: Option<String>) -> &'static str {
    let query = query.unwrap_or_default();
    let asked =
        |view: &&(&str, &str, &str)| view.0 == page && query.split('&').any(|part| part.starts_with(view.1));
    VIEWS.iter().find(asked).map_or(page, |view| view.2)
}

fn made_page(paths: &[&str]) -> String {
    let mut scripts = Vec::new();
    scripts_of("app.js", &mut scripts);
    for path in paths {
        let own = if *path == "/" { "today" } else { path.trim_start_matches('/') };
        scripts_of(&format!("{own}.js"), &mut scripts);
    }
    // What letters.js fetches as soon as there is a page.
    if paths != ["/nothing"] {
        scripts.push("signs.js");
    }
    let place = format!("/assets/v/{}/", *VERSION);
    let early: String =
        scripts.iter().map(|name| format!("<link rel=\"modulepreload\" href=\"{place}{name}\">\n")).collect();
    INDEX.replace("/assets/v/", &place).replace("<!-- scripts -->\n", &early)
}

fn page_file(page: &'static str) -> impl IntoResponse {
    ([(header::CONTENT_SECURITY_POLICY, POLICY), (header::CACHE_CONTROL, "no-cache")], Html(page))
}

/// The page itself says that there is nothing here, and links to the others.
pub async fn no_such_page() -> impl IntoResponse {
    (StatusCode::NOT_FOUND, page_file(&PAGE["/nothing"]))
}

const KEPT: (header::HeaderName, &str) = (header::CACHE_CONTROL, "max-age=31536000, immutable");

/// By its plain name a file is asked for each time, in case it has changed.
async fn asset(Path(name): Path<String>, headers: HeaderMap) -> Response {
    let Some((_, kind, text)) = FILES.iter().find(|file| file.0 == name) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let tag = format!("\"{}\"", *VERSION);
    let caching = [(header::ETAG, tag.as_str()), (header::CACHE_CONTROL, "no-cache")];
    if headers.get(header::IF_NONE_MATCH).is_some_and(|sent| sent.as_bytes() == tag.as_bytes()) {
        return (StatusCode::NOT_MODIFIED, caching).into_response();
    }
    (caching, [(header::CONTENT_TYPE, *kind)], *text).into_response()
}

/// With the version in its address a file never changes, so it is asked for once.
/// One of another version isn't here: a page that is still open then says that it
/// is out of date.
async fn kept_asset(Path((version, name)): Path<(String, String)>) -> Response {
    match FILES.iter().find(|file| file.0 == name) {
        Some((_, kind, text)) if version == *VERSION => {
            ([(header::CONTENT_TYPE, *kind), KEPT], *text).into_response()
        }
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn icon(Path(name): Path<String>) -> Response {
    match ICONS.iter().find(|icon| icon.0 == name) {
        Some((_, bytes)) => {
            ([(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, "max-age=86400")], *bytes)
                .into_response()
        }
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// A font never changes under its name, so a browser asks for it once. A new cut
/// of it needs new names.
async fn font(Path(name): Path<String>) -> Response {
    let number = name.strip_prefix("seed2-800-").and_then(|rest| rest.strip_suffix(".woff2"));
    let japanese = number.and_then(|number| JAPANESE.get(number.parse::<usize>().ok()?));
    let found = japanese.map(|bytes| ("font/woff2", *bytes));
    match found.or_else(|| FONTS.iter().find(|font| font.0 == name).map(|font| (font.1, font.2))) {
        Some((kind, bytes)) => ([(header::CONTENT_TYPE, kind), KEPT], bytes).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}
