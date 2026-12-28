//! Covers and facts: what is taken by itself, what is left to them, and what
//! leaves the server. The sites' answers were recorded on 26 December 2026
//! (tests/lookup_data). Nothing here goes on the network.

use std::io::Cursor;
use std::sync::{Arc, Mutex};

use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Request, header};
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use chrono::{DateTime, Duration, Utc};
use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use michi::api::{self, App};
use michi::lookup::{Ask, NoUse};
use michi::model::{Entry, Hidden, Source, new_id};
use michi::{colours, db, devices, pictures};
use rusqlite::Connection;
use serde_json::{Value, json};
use tower::ServiceExt;

const NOVEL: usize = 1;
const READING: usize = 2;
const WATCHING: usize = 3;
const LISTENING: usize = 4;

const TVMAZE: &str = "https://api.tvmaze.com";
const SUMMER_AT_JITEN: &str =
    "https://api.jiten.moe/api/media-deck/get-media-decks?titleFilter=Summer%20Pockets&limit=20";

fn at(text: &str) -> DateTime<Utc> {
    text.parse().unwrap()
}

fn picture(shade: u8) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    let picture = RgbImage::from_pixel(387, 548, Rgb([shade, 120, 200]));
    DynamicImage::ImageRgb8(picture).write_to(&mut bytes, ImageFormat::Png).unwrap();
    bytes.into_inner()
}

const JITEN: &str = "https://api.jiten.moe/api/media-deck/get-media-decks?";

/// What Jiten said, by the words that were searched for.
const JITEN_SAID: [(&str, &str); 11] = [
    ("Summer Pockets", include_str!("lookup_data/jiten-summer-pockets.json")),
    ("サマーポケッツ", include_str!("lookup_data/jiten-summer-pockets-ja.json")),
    ("AIR", include_str!("lookup_data/jiten-air.json")),
    ("月姫", include_str!("lookup_data/jiten-tsukihime.json")),
    ("ドラゴンクエストXI 過ぎ去りし時を求めて", include_str!("lookup_data/jiten-dragon-quest.json")),
    ("葬送のフリーレン", include_str!("lookup_data/jiten-frieren.json")),
    ("孤独のグルメ", include_str!("lookup_data/jiten-gourmet.json")),
    ("コンビニ人間", include_str!("lookup_data/jiten-konbini.json")),
    ("こころ", include_str!("lookup_data/jiten-kokoro.json")),
    ("涼宮ハルヒの憂鬱", include_str!("lookup_data/jiten-haruhi.json")),
    ("よつばと！", include_str!("lookup_data/jiten-yotsuba.json")),
];

/// The words of a search, without the %.
fn searched(url: &str) -> Option<String> {
    let words = url.strip_prefix(JITEN)?.strip_prefix("titleFilter=")?.strip_suffix("&limit=20")?;
    let mut bytes = vec![];
    let mut rest = words.bytes();
    while let Some(byte) = rest.next() {
        bytes.push(match byte {
            b'%' => {
                let code = [rest.next()?, rest.next()?];
                u8::from_str_radix(std::str::from_utf8(&code).ok()?, 16).ok()?
            }
            byte => byte,
        });
    }
    String::from_utf8(bytes).ok()
}

/// With Jiten. Without it, [`recorded`] has nothing from there, as for a title
/// it doesn't know.
fn with_jiten(ask: &Ask) -> Option<Vec<u8>> {
    let Some(query) = ask.url.strip_prefix(JITEN) else { return recorded(ask) };
    if let Some(words) = searched(&ask.url) {
        let said = JITEN_SAID.iter().find(|(name, _)| *name == words);
        return said.map(|(_, said)| said.as_bytes().to_vec()).or_else(|| recorded(ask));
    }
    // By its ID it sends the same as in a search.
    let id: i64 = query.strip_prefix("deckIds=")?.parse().ok()?;
    let all = JITEN_SAID.iter().flat_map(|(_, said)| {
        let said: Value = serde_json::from_str(said).unwrap();
        said["data"].as_array().unwrap().clone()
    });
    let found: Vec<_> = all.filter(|deck| deck["deckId"] == id).take(1).collect();
    Some(json!({ "data": found, "totalItems": found.len() }).to_string().into_bytes())
}

/// What the sites said to each request the tests make.
fn recorded(ask: &Ask) -> Option<Vec<u8>> {
    if ask.url.starts_with(JITEN) {
        return Some(br#"{"data":[],"totalItems":0,"pageSize":20,"currentOffset":0}"#.to_vec());
    }
    macro_rules! file {
        ($name:literal) => {
            include_bytes!(concat!("lookup_data/", $name, ".json")).to_vec()
        };
    }
    if [".jpg", ".jpg?default=false"].iter().any(|end| ask.url.ends_with(end)) {
        return Some(picture(40));
    }
    if ask.url == "https://api.vndb.org/kana/vn" {
        let body: Value = serde_json::from_str(ask.body.as_ref()?).unwrap();
        return match body["filters"][2].as_str()? {
            "Summer Pockets" => Some(file!("vndb-summer-pockets")),
            "AIR" => Some(file!("vndb-air")),
            "v20424" => Some(file!("vndb-v20424")),
            _ => Some(br#"{"more": false, "results": []}"#.to_vec()),
        };
    }
    if let Some(path) = ask.url.strip_prefix(TVMAZE) {
        return Some(match path {
            "/search/shows?q=Yuru%20Camp" => file!("tvmaze-yuru-camp"),
            "/search/shows?q=%E3%82%86%E3%82%8B%E3%82%AD%E3%83%A3%E3%83%B3%E2%96%B3" => {
                file!("tvmaze-yuru-camp-ja")
            }
            "/search/shows?q=%E5%AD%A4%E7%8B%AC%E3%81%AE%E3%82%B0%E3%83%AB%E3%83%A1"
            | "/search/shows?q=Kodoku%20no%20Gurume"
            | "/search/shows?q=The%20Solitary%20Gourmet" => file!("tvmaze-gourmet"),
            "/shows/53783?embed=akas" => file!("tvmaze-show-53783"),
            "/shows/33900?embed=akas" => file!("tvmaze-show-33900"),
            "/shows/27063?embed=akas" => file!("tvmaze-show-27063"),
            path if path.starts_with("/search") => b"[]".to_vec(),
            _ => return None,
        });
    }
    ask.url
        .starts_with("https://openlibrary.org/search.json?q=%E3%81%93%E3%81%93%E3%82%8D&")
        .then(|| file!("openlibrary-kokoro"))
}

struct Site {
    app: App,
    token: String,
    asked: Arc<Mutex<Vec<Ask>>>,
}

impl Site {
    fn new() -> Self {
        Self::with(|ask| recorded(ask).ok_or_else(|| anyhow::anyhow!("no answer for {ask:?}")))
    }

    fn jiten() -> Self {
        Self::with(|ask| with_jiten(ask).ok_or_else(|| anyhow::anyhow!("no answer for {ask:?}")))
    }

    fn with(answer: impl Fn(&Ask) -> anyhow::Result<Vec<u8>> + Send + Sync + 'static) -> Self {
        let mut conn = Connection::open_in_memory().unwrap();
        db::prepare(&mut conn).unwrap();
        let token = devices::add(&conn, "Pixel").unwrap();
        let mut app = App::new(conn, "michi.example");
        app.clock = || at("2026-12-18T20:00:00Z");
        let asked: Arc<Mutex<Vec<Ask>>> = Arc::default();
        let log = asked.clone();
        app.ask = Some(Arc::new(move |ask| {
            log.lock().unwrap().push(ask.clone());
            answer(ask)
        }));
        Self { app, token, asked }
    }

    async fn raw(&self, method: &str, path: &str, kind: &str, body: Vec<u8>) -> (u16, HeaderMap, Vec<u8>) {
        let path = if path.starts_with("/api") { path.to_owned() } else { format!("/api/v1{path}") };
        let request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::HOST, "michi.example")
            .header(header::AUTHORIZATION, format!("Bearer {}", self.token))
            .header(header::CONTENT_TYPE, kind)
            .body(Body::from(body))
            .unwrap();
        let response = api::router(self.app.clone()).oneshot(request).await.unwrap();
        let (status, headers) = (response.status().as_u16(), response.headers().clone());
        (status, headers, to_bytes(response.into_body(), 1 << 26).await.unwrap().to_vec())
    }

    async fn call(&self, method: &str, path: &str, body: Value) -> (u16, Value) {
        let body = if body.is_null() { vec![] } else { body.to_string().into_bytes() };
        let (status, _, body) = self.raw(method, path, "application/json", body).await;
        (status, serde_json::from_slice(&body).unwrap())
    }

    async fn ok(&self, method: &str, path: &str, body: Value) -> Value {
        let (status, json) = self.call(method, path, body).await;
        assert_eq!(status, 200, "{method} {path}: {json}");
        json
    }

    async fn upload(&self, path: &str, bytes: &[u8]) -> (u16, Value) {
        let mut body =
            b"--x\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a\"\r\n\r\n".to_vec();
        body.extend(bytes);
        body.extend(b"\r\n--x--\r\n");
        let (status, _, body) = self.raw("PUT", path, "multipart/form-data; boundary=x", body).await;
        (status, serde_json::from_slice(&body).unwrap())
    }

    async fn add(&self, kind: usize, title: &str, source: Source) {
        let title = title.to_owned();
        self.app
            .run(move |conn, now| {
                let start = now - Duration::hours(3);
                let entry = Entry {
                    id: new_id(),
                    activity_id: db::activities(conn)?[kind].id.clone(),
                    title,
                    start_at: start,
                    end_at: Some(start + Duration::minutes(50)),
                    utc_offset_min: 0,
                    seconds: Some(3000.0),
                    chars: 5000,
                    lines: 100,
                    cards_mined: 0,
                    source,
                    via: None,
                    device_id: None,
                    detail: None,
                    edited: false,
                    hidden: Hidden::No,
                    source_key: None,
                    updated_at: start,
                };
                Ok(db::insert_entry(conn, &entry)?)
            })
            .await
            .unwrap();
    }

    /// The title with everything, as its page has it.
    async fn title(&self, name: &str) -> Value {
        let all = self.ok("GET", "/titles", Value::Null).await;
        let all = all["titles"].as_array().unwrap();
        let title =
            all.iter().find(|title| title["title"] == name).unwrap_or_else(|| panic!("{name}: {all:?}"));
        let whole = self.ok("GET", &path(title, ""), Value::Null).await;
        assert_eq!(title["cover"], whole["cover"], "the list has the same cover");
        whole
    }

    async fn look_up(&self) -> u32 {
        let (done, answered) = self.app.look_up_new().await.unwrap();
        assert!(answered);
        done
    }

    fn asked(&self) -> Vec<Ask> {
        std::mem::take(&mut self.asked.lock().unwrap())
    }

    async fn count(&self, table: &'static str) -> i64 {
        let sql = format!("SELECT count(*) FROM {table}");
        self.app.run(move |conn, _| Ok(conn.query_row(&sql, [], |row| row.get(0))?)).await.unwrap()
    }
}

fn path(title: &Value, more: &str) -> String {
    format!("/titles/{}{more}", title["id"].as_str().unwrap())
}

fn size(jpeg: &[u8]) -> (u32, u32) {
    assert_eq!(image::guess_format(jpeg).unwrap(), ImageFormat::Jpeg);
    let picture = image::load_from_memory(jpeg).unwrap();
    (picture.width(), picture.height())
}

#[tokio::test]
async fn a_sure_match_brings_its_facts_and_cover() {
    let site = Site::new();
    site.add(NOVEL, "Summer Pockets", Source::Gsm).await;
    let before = site.title("Summer Pockets").await;
    assert_eq!(
        (&before["cover"], &before["facts"], &before["suggestions"]),
        (&Value::Null, &Value::Null, &json!(0))
    );

    assert_eq!(site.look_up().await, 1);
    let title = site.title("Summer Pockets").await;
    let facts = &title["facts"];
    assert_eq!(facts["type"], "Visual novel");
    assert_eq!(facts["released"], "2018-06-29");
    assert_eq!(facts["links"][0], json!({ "name": "VNDB", "url": "https://vndb.org/v20424" }));
    assert_eq!(facts["source"]["name"], "VNDB");
    assert_eq!(facts["source"]["url"], "https://vndb.org/v20424");
    assert_eq!(facts["source"]["licence"]["name"], "Open Database License");
    assert!(!facts["genres"].as_array().unwrap().is_empty());
    assert!(!facts["description"].as_str().unwrap().contains("[url"));
    assert_eq!(title["seconds"], before["seconds"]);

    let cover = &title["cover"];
    assert_eq!((&cover["width"], &cover["height"], &cover["own"]), (&json!(387), &json!(548), &json!(false)));
    assert_eq!(cover["source"]["id"], "vndb");
    for (name, wanted) in [("large", (387, 548)), ("small", (200, 283))] {
        let (status, headers, bytes) = site.raw("GET", cover[name].as_str().unwrap(), "", vec![]).await;
        assert_eq!((status, &headers[header::CONTENT_TYPE]), (200, &"image/jpeg".parse().unwrap()));
        assert!(headers[header::CACHE_CONTROL].to_str().unwrap().contains("immutable"));
        assert_eq!(size(&bytes), wanted);
    }
    // Without the tag, a device asks again each time.
    let (_, headers, _) = site.raw("GET", &path(&title, "/cover"), "", vec![]).await;
    assert!(headers[header::CACHE_CONTROL].to_str().unwrap().contains("no-cache"));

    // Two searches and one picture, once and for good.
    let asked = site.asked();
    assert_eq!(asked.len(), 3, "{asked:?}");
    assert_eq!(site.look_up().await, 0);
    assert!(site.asked().is_empty());
}

#[tokio::test]
async fn the_cover_is_wherever_the_title_is_named() {
    let site = Site::new();
    site.add(NOVEL, "Summer Pockets", Source::Gsm).await;
    site.add(LISTENING, "Nihongo con Teppei", Source::Timer).await;
    assert_eq!(site.ok("GET", "/today", Value::Null).await["entries"][0]["cover"], Value::Null);
    site.look_up().await;
    let title = site.title("Summer Pockets").await;
    let (id, cover) = (&title["id"], &title["cover"]);
    assert!(cover["small"].is_string());
    site.ok("PATCH", &path(&title, ""), json!({ "status": "finished" })).await;

    let today = site.ok("GET", "/today", Value::Null).await;
    let day = site.ok("GET", "/days/2026-12-18", Value::Null).await;
    let speed = site.ok("GET", "/stats/speed?from=2026-12-01&to=2026-12-18", Value::Null).await;
    let goals = site.ok("GET", "/goals", Value::Null).await;
    let milestones = site.ok("GET", "/milestones", Value::Null).await;
    let named = |list: &Value| {
        let is_it =
            |thing: &&Value| thing["title"] == "Summer Pockets" || thing["name"] == "Finished Summer Pockets";
        list.as_array().unwrap().iter().find(is_it).unwrap_or_else(|| panic!("{list}")).clone()
    };
    for thing in [
        named(&today["entries"]),
        named(&today["milestones_new"]),
        named(&day["entries"]),
        named(&speed["kinds"][0]["titles"]),
        named(&goals["milestones_new"]),
        named(&milestones["reached"]),
    ] {
        assert_eq!((&thing["title_id"], &thing["cover"]), (id, cover), "{thing}");
    }
    let on_today = named(&today["titles"]);
    assert_eq!((&on_today["cover"], &on_today["facts"]), (cover, &title["facts"]));
    // The other milestones aren't about a title.
    for milestone in milestones["reached"].as_array().unwrap() {
        let finished = milestone["key"].as_str().unwrap().starts_with("finished:");
        assert_eq!(milestone.get("cover").is_some(), finished, "{milestone}");
    }
}

#[tokio::test]
async fn only_the_name_leaves_the_server() {
    let site = Site::new();
    site.add(NOVEL, "Summer Pockets", Source::Gsm).await;
    site.look_up().await;
    let asked = site.asked();
    assert_eq!((asked[0].url.as_str(), &asked[0].body), (SUMMER_AT_JITEN, &None));
    let body: Value = serde_json::from_str(asked[1].body.as_ref().unwrap()).unwrap();
    assert_eq!(body["filters"], json!(["search", "=", "Summer Pockets"]));
    let mut fields: Vec<_> = body.as_object().unwrap().keys().map(String::as_str).collect();
    fields.sort_unstable();
    assert_eq!(fields, ["fields", "filters", "results", "sort"]);
    assert_eq!((asked[2].url.as_str(), &asked[2].body), ("https://t.vndb.org/cv/30/85430.jpg", &None));
}

/// VNDB has one “AIR”, but the game could be another one. TVmaze finds only
/// the drama for “Yuru Camp”, though the anime has that name too. Many books
/// are called こころ.
#[tokio::test]
async fn what_isnt_sure_is_left_to_them() {
    let site = Site::new();
    site.add(NOVEL, "AIR", Source::Lfg).await;
    site.add(WATCHING, "Yuru Camp, episode 5", Source::Telly).await;
    site.add(READING, "こころ", Source::Gromit).await;
    assert_eq!(site.look_up().await, 3);
    for (name, first, how_many) in
        [("AIR", "v36", 4), ("Yuru Camp", "53783", 1), ("こころ", "OL16087935W", 6)]
    {
        let title = site.title(name).await;
        assert_eq!((&title["cover"], &title["facts"]), (&Value::Null, &Value::Null), "{name}");
        assert_eq!(title["suggestions"], how_many, "{name}");
        let answer = site.ok("GET", &path(&title, "/suggestions"), Value::Null).await;
        let suggestion = &answer["suggestions"][0];
        assert_eq!(suggestion["id"], first);
        let (status, _, bytes) = site.raw("GET", suggestion["picture"].as_str().unwrap(), "", vec![]).await;
        assert_eq!((status, size(&bytes)), (200, (200, 283)));
    }
}

#[tokio::test]
async fn a_show_that_nothing_else_is_called_is_sure() {
    let site = Site::new();
    site.add(WATCHING, "孤独のグルメ, episode 1", Source::Telly).await;
    site.look_up().await;
    let title = site.title("孤独のグルメ").await;
    let facts = &title["facts"];
    assert_eq!((&facts["name"], &facts["japanese"]), (&json!("Kodoku no Gurume"), &json!("孤独のグルメ")));
    assert_eq!((&facts["type"], &facts["source"]["licence"]["name"]), (&json!("Drama"), &json!("CC BY-SA")));
    assert!(!facts["description"].as_str().unwrap().contains('<'));
    assert_eq!(title["cover"]["source"]["url"], "https://www.tvmaze.com/shows/27063/kodoku-no-gurume");
}

#[tokio::test]
async fn they_search_and_choose_and_it_stays() {
    let site = Site::new();
    site.add(WATCHING, "Yuru Camp, episode 5", Source::Telly).await;
    site.look_up().await;
    let title = site.title("Yuru Camp").await;
    let search = json!({ "search": "ゆるキャン△", "source": "tvmaze" });
    let found = site.ok("POST", &path(&title, "/suggestions"), search).await;
    let ids: Vec<_> = found["suggestions"].as_array().unwrap().iter().map(|found| &found["id"]).collect();
    assert_eq!(ids, ["33900", "53783"]);

    let chosen = site.ok("PUT", &path(&title, "/facts"), json!({ "source": "tvmaze", "id": "33900" })).await;
    assert_eq!((&chosen["facts"]["type"], &chosen["suggestions"]), (&json!("Anime"), &json!(0)));
    assert_eq!(chosen["facts"]["name"], "Laid-Back Camp △");
    assert_eq!(site.look_up().await, 0);
    assert_eq!(site.title("Yuru Camp").await["facts"], chosen["facts"]);

    // None of them after all.
    let none = site.ok("PUT", &path(&title, "/facts"), json!({ "source": null })).await;
    assert_eq!(
        (&none["facts"], &none["cover"], &none["suggestions"]),
        (&Value::Null, &Value::Null, &json!(0))
    );
    assert_eq!((site.look_up().await, site.count("covers").await), (0, 0));
}

#[tokio::test]
async fn their_own_picture_or_none_at_all_is_never_replaced() {
    let site = Site::new();
    site.add(NOVEL, "Summer Pockets", Source::Gsm).await;
    let title = site.title("Summer Pockets").await;
    let (status, own) = site.upload(&path(&title, "/cover"), &picture(200)).await;
    assert_eq!((status, &own["cover"]["own"], &own["cover"]["source"]), (200, &json!(true), &Value::Null));
    // The facts are still missing, so they come, and the cover doesn't.
    assert_eq!(site.look_up().await, 1);
    let after = site.title("Summer Pockets").await;
    assert_eq!((&after["cover"], &after["facts"]["type"]), (&own["cover"], &json!("Visual novel")));

    let none = site.ok("DELETE", &path(&title, "/cover"), Value::Null).await;
    assert_eq!((&none["cover"], &none["facts"]), (&Value::Null, &after["facts"]));
    assert_eq!((site.look_up().await, site.count("covers").await), (0, 0));
    let (status, _) = site.call("GET", &path(&title, "/cover"), Value::Null).await;
    assert_eq!(status, 404);
}

/// Today wears the colours of the cover, of the activity, or Michi's own.
#[tokio::test]
async fn a_page_can_wear_the_colours_of_a_title() {
    let site = Site::new();
    let today = || async { site.ok("GET", "/today", Value::Null).await };
    site.add(READING, "", Source::Timer).await;
    assert_eq!(today().await["colours"], json!(colours::own()), "a day without a title");

    site.add(NOVEL, "Summer Pockets", Source::Gsm).await;
    let title = site.title("Summer Pockets").await;
    assert_eq!(title["colours"], json!(colours::of_activity(1)), "a title without a cover");
    assert_eq!(today().await["colours"], title["colours"]);

    let (_, mine) = site.upload(&path(&title, "/cover"), &picture(20)).await;
    let cover = pictures::cover(&picture(20)).unwrap();
    assert_eq!(mine["colours"], json!(cover.colours), "their cover");
    let now = today().await;
    assert_eq!((&now["colours"], &now["titles"][0]["colours"]), (&mine["colours"], &mine["colours"]));
    assert_eq!(mine["colours"]["light"].as_object().unwrap().len(), 9);

    let (_, other) = site.upload(&path(&title, "/cover"), &picture(250)).await;
    assert_ne!(other["colours"], mine["colours"], "another cover");
    let none = site.ok("DELETE", &path(&title, "/cover"), Value::Null).await;
    assert_eq!(none["colours"], title["colours"], "and none again");
}

#[tokio::test]
async fn facts_can_be_fixed_hidden_and_given_back() {
    let site = Site::new();
    site.add(NOVEL, "Summer Pockets", Source::Gsm).await;
    site.look_up().await;
    let title = site.title("Summer Pockets").await;
    let facts = path(&title, "/facts");
    let before = site.ok("GET", &path(&title, ""), Value::Null).await["facts"].clone();
    assert_eq!(before["own"], json!([]));

    let fixes = json!({ "japanese": "サマポケ", "type": "Kinetic novel", "description": "" });
    let fixed = site.ok("PATCH", &facts, fixes).await["facts"].clone();
    assert_eq!(fixed["own"], json!(["description", "japanese", "type"]));
    assert_eq!((&fixed["japanese"], &fixed["type"]), (&json!("サマポケ"), &json!("Kinetic novel")));
    assert_eq!(fixed["description"], Value::Null);
    // The rest is still the source's, and so is the credit.
    assert_eq!((&fixed["released"], &fixed["source"]), (&before["released"], &before["source"]));

    // A list can be searched for theirs, and shows their type.
    let listed = site.title("Summer Pockets").await;
    assert_eq!(listed["type"], "Kinetic novel");
    assert!(listed["other_names"].as_array().unwrap().contains(&json!("サマポケ")));

    // They stay when other facts are chosen, and null brings the source's back.
    let chosen = site.ok("PUT", &facts, json!({ "source": "vndb", "id": "v20424" })).await;
    assert_eq!(chosen["facts"]["japanese"], "サマポケ");
    let null = json!({ "japanese": null, "type": null, "description": null });
    let back = site.ok("PATCH", &facts, null).await["facts"].clone();
    assert_eq!((&back["own"], &back["source"]["id"]), (&json!([]), &json!("vndb")));
    assert_ne!(back["japanese"], "サマポケ");

    for (body, says) in [
        (json!({}), "Nothing was sent"),
        (json!({ "genres": "x" }), "There is no field “genres”"),
        (json!({ "type": "x".repeat(41) }), "at most 40"),
        (json!({ "type": 3 }), "“type” is 3"),
    ] {
        let (status, answer) = site.call("PATCH", &facts, body).await;
        assert_eq!(status, 400);
        assert!(answer["error"].as_str().unwrap().contains(says), "{answer}");
    }
}

#[tokio::test]
async fn a_title_nobody_knows_can_have_facts_of_its_own() {
    let site = Site::new();
    site.add(READING, "Notes of a friend", Source::Added).await;
    let title = site.title("Notes of a friend").await;
    let whole = site.ok("PATCH", &path(&title, "/facts"), json!({ "author": "Mika" })).await;
    assert_eq!((&whole["facts"]["author"], &whole["facts"]["source"]), (&json!("Mika"), &Value::Null));
    let undone = site.ok("POST", &path(&title, "/facts/undo"), Value::Null).await;
    assert_eq!(undone["facts"], Value::Null);
}

#[tokio::test]
async fn what_they_chose_last_can_be_taken_back_and_brought_back() {
    let site = Site::new();
    site.add(NOVEL, "Summer Pockets", Source::Gsm).await;
    site.add(NOVEL, "AIR", Source::Gsm).await;
    site.look_up().await;
    let title = site.title("Summer Pockets").await;
    let whole = path(&title, "");
    let undo = path(&title, "/facts/undo");
    let (status, answer) = site.call("POST", &undo, Value::Null).await;
    assert_eq!(status, 409, "{answer}");

    let first = site.ok("GET", &whole, Value::Null).await;
    let small = |title: &Value| title["cover"]["small"].as_str().unwrap().replace("/api/v1", "");
    let bytes = site.raw("GET", &small(&first), "", vec![]).await.2;
    let other = site.ok("GET", &path(&site.title("AIR").await, ""), Value::Null).await;

    // Their own picture, no cover, no facts, a fix: each of them is one step.
    let (status, mine) = site.upload(&path(&title, "/cover"), &picture(200)).await;
    assert_eq!((status, &mine["cover"]["own"]), (200, &json!(true)));
    let same = |a: &Value, b: &Value| {
        for part in ["cover", "facts", "suggestions", "colours", "length", "seconds"] {
            assert_eq!(a[part], b[part], "{part}");
        }
    };
    same(&site.ok("POST", &undo, Value::Null).await, &first);
    assert_eq!(site.raw("GET", &small(&first), "", vec![]).await.2, bytes);
    same(&site.ok("POST", &undo, Value::Null).await, &mine);
    same(&site.ok("POST", &undo, Value::Null).await, &first);
    for (method, end, body) in [
        ("DELETE", "/cover", Value::Null),
        ("PUT", "/facts", json!({ "source": null })),
        ("PATCH", "/facts", json!({ "english": "Pockets of Summer" })),
    ] {
        let changed = site.ok(method, &path(&title, end), body).await;
        assert!(changed["cover"] != first["cover"] || changed["facts"] != first["facts"], "{method} {end}");
        same(&site.ok("POST", &undo, Value::Null).await, &first);
    }
    // Only the last step is kept: from none to chosen, and back to none.
    let none = site.ok("PUT", &path(&title, "/facts"), json!({ "source": null })).await;
    let chosen = json!({ "source": "vndb", "id": "v20424" });
    assert_ne!(site.ok("PUT", &path(&title, "/facts"), chosen).await["facts"], Value::Null);
    same(&site.ok("POST", &undo, Value::Null).await, &none);
    // Nothing of another title moves with it.
    same(&site.ok("GET", &path(&site.title("AIR").await, ""), Value::Null).await, &other);
}

#[tokio::test]
async fn a_cover_has_a_middle_size() {
    let site = Site::new();
    site.add(NOVEL, "Summer Pockets", Source::Gsm).await;
    site.look_up().await;
    let title = site.title("Summer Pockets").await;
    let mut sizes = vec![];
    for name in ["small", "medium", "large"] {
        let address = title["cover"][name].as_str().unwrap().replace("/api/v1", "");
        let (status, headers, bytes) = site.raw("GET", &address, "", vec![]).await;
        assert_eq!(status, 200);
        sizes.push((size(&bytes), headers[header::ETAG].clone()));
    }
    // The picture of the test is 387 × 548, so it is never made larger.
    assert_eq!((sizes[0].0, sizes[1].0, sizes[2].0), ((200, 283), (387, 548), (387, 548)));
    assert!(sizes[0].1 != sizes[1].1 && sizes[1].1 != sizes[2].1);
    let (status, answer) = site.call("GET", &path(&title, "/cover?size=huge"), Value::Null).await;
    assert!(
        status == 400 && answer["error"].as_str().unwrap().contains("small, medium or large"),
        "{answer}"
    );
}

#[tokio::test]
async fn a_marked_picture_waits_for_them() {
    let site = Site::with(|ask| {
        let answer = recorded(ask).unwrap();
        if !ask.url.contains("api.vndb.org") {
            return Ok(answer);
        }
        let mut answer: Value = serde_json::from_slice(&answer).unwrap();
        answer["results"][0]["image"]["sexual"] = json!(1.4);
        Ok(answer.to_string().into_bytes())
    });
    site.add(NOVEL, "Summer Pockets", Source::Gsm).await;
    site.look_up().await;
    assert_eq!(site.asked().len(), 2, "not even a small one is fetched");
    let title = site.title("Summer Pockets").await;
    assert_eq!((&title["cover"], &title["facts"]["type"]), (&Value::Null, &json!("Visual novel")));
    let answer = site.ok("GET", &path(&title, "/suggestions"), Value::Null).await;
    let [suggestion] = answer["suggestions"].as_array().unwrap().as_slice() else { panic!("{answer}") };
    assert_eq!((&suggestion["marked"], &suggestion["picture"]), (&json!("sexual"), &Value::Null));
    let chosen = site.ok("PUT", &path(&title, "/facts"), json!({ "source": "vndb", "id": "v20424" })).await;
    assert_eq!(chosen["cover"]["width"], 387);
}

#[tokio::test]
async fn nothing_is_asked_when_it_is_switched_off_or_not_about_a_title() {
    let site = Site::new();
    site.add(LISTENING, "Nihongo con Teppei", Source::Timer).await;
    site.add(NOVEL, "Letter to the bank - Word", Source::Auto).await;
    assert_eq!(site.look_up().await, 0);

    site.add(NOVEL, "Summer Pockets", Source::Gsm).await;
    let settings = site.ok("PATCH", "/settings", json!({ "look_up": false })).await;
    assert_eq!((&settings["look_up"], &settings["rollover_hour"]), (&json!(false), &json!(4)));
    assert_eq!(site.look_up().await, 0);
    let title = site.title("Summer Pockets").await;
    for (method, more, body) in
        [("POST", "/suggestions", json!({})), ("PUT", "/facts", json!({ "source": "vndb", "id": "v20424" }))]
    {
        let (status, answer) = site.call(method, &path(&title, more), body).await;
        assert_eq!(status, 409, "{answer}");
    }
    assert!(site.asked().is_empty());
    // Their own picture needs nobody.
    assert_eq!(site.upload(&path(&title, "/cover"), &picture(3)).await.0, 200);
    site.ok("PATCH", "/settings", json!({ "look_up": true })).await;
    assert_eq!(site.look_up().await, 1);
}

#[tokio::test]
async fn a_site_that_doesnt_answer_changes_nothing() {
    let site = Site::with(|_| anyhow::bail!("429 Too Many Requests"));
    for name in ["Summer Pockets", "Ao no Kanata", "Island Diary", "Little Busters", "Tokyo Necro"] {
        site.add(NOVEL, name, Source::Gsm).await;
    }
    assert_eq!(site.app.look_up_new().await.unwrap(), (0, false));
    assert_eq!(site.asked().len(), 3, "a round gives up after three");
    let title = site.title("Summer Pockets").await;
    let (status, answer) = site.call("POST", &path(&title, "/suggestions"), json!({})).await;
    assert_eq!((status, answer["error"].as_str().unwrap().contains("Jiten didn’t answer")), (502, true));
    // It is still to be looked up, so the next round asks again.
    assert_eq!(site.count("title_facts").await, 0);
}

#[tokio::test]
async fn wrong_requests_are_refused() {
    let site = Site::new();
    site.add(NOVEL, "Summer Pockets", Source::Gsm).await;
    let title = site.title("Summer Pockets").await;
    for (method, more, body, status, field) in [
        ("PUT", "/facts", json!({}), 400, "source"),
        ("PUT", "/facts", json!({ "source": "gsm", "id": "1" }), 400, "source"),
        ("PUT", "/facts", json!({ "source": "vndb" }), 400, "id"),
        ("PUT", "/facts", json!({ "source": "vndb", "id": "v1/../../x" }), 400, "id"),
        ("PUT", "/facts", json!({ "source": "vndb", "id": "v999" }), 400, "id"),
        ("PUT", "/facts", json!({ "source": "jiten", "id": "78,79" }), 400, "id"),
        ("PUT", "/facts", json!({ "source": "jiten", "id": "999" }), 400, "id"),
        ("POST", "/suggestions", json!({ "source": "anilist" }), 400, "source"),
        ("GET", "/cover?size=huge", Value::Null, 400, "size"),
        ("GET", "/cover", Value::Null, 404, ""),
        ("GET", "/suggestions/0/picture", Value::Null, 404, ""),
    ] {
        let (found, answer) = site.call(method, &path(&title, more), body).await;
        assert_eq!((found, answer["field"].as_str().unwrap_or("")), (status, field), "{more}: {answer}");
    }
    let (status, answer) = site.upload(&path(&title, "/cover"), b"<svg/>").await;
    assert_eq!((status, &answer["field"]), (400, &json!("file")));
    let (status, _) = site.upload(&path(&title, "/cover"), &vec![0; (10 << 20) + 5]).await;
    assert_eq!(status, 413);
    assert_eq!(site.call("GET", "/titles/0123456789abcdef/cover", Value::Null).await.0, 404);
    assert_eq!(site.count("title_facts").await, 0);
    // A podcast has no site of its own, so they have to name one.
    site.add(LISTENING, "Nihongo con Teppei", Source::Timer).await;
    let podcast = site.title("Nihongo con Teppei").await;
    let (status, answer) = site.call("POST", &path(&podcast, "/suggestions"), json!({})).await;
    assert_eq!((status, &answer["field"]), (400, &json!("source")));
}

#[tokio::test]
async fn joined_titles_share_a_cover_until_they_are_split() {
    let site = Site::new();
    site.add(NOVEL, "サマポケ", Source::Lfg).await;
    site.add(NOVEL, "Summer Pockets", Source::Gsm).await;
    site.look_up().await;
    let (whole, part) = (site.title("サマポケ").await, site.title("Summer Pockets").await);
    assert_eq!(whole["cover"], Value::Null);
    let joined = site.ok("POST", &path(&whole, "/join"), json!({ "title": part["id"] })).await;
    assert_eq!((&joined["cover"], &joined["facts"]), (&part["cover"], &part["facts"]));
    // The address of the whole leads to it as well.
    assert_eq!(site.raw("GET", &path(&whole, "/cover"), "", vec![]).await.0, 200);
    let (_, own) = site.upload(&path(&whole, "/cover"), &picture(220)).await;
    assert_eq!((&own["cover"]["own"], &own["facts"]), (&json!(true), &part["facts"]));
    let split = site.ok("POST", &path(&part, "/split"), json!({})).await;
    assert_eq!(split["cover"], part["cover"]);
}

/* ---------- What GSM has ---------- */

fn game(image: &str) -> Value {
    json!({
        "table": "games", "id": "g1", "title_original": "Summer Pockets", "title_romaji": "", "type": "Visual Novel",
        "title_english": "Summer Pockets EN", "description": "An island.", "release_date": "2018-06-29T00:00:00",
        "genres": "[\"Drama\", \"Romance\"]", "character_count": "920000", "vndb_id": "v20424", "image": image,
        "links": "[{\"url\": \"https://jiten.moe/decks/media/7/detail\", \"linkType\": 99}, \"javascript:alert(1)\"]",
    })
}

impl Site {
    async fn gsm(&self, game: Value) -> Value {
        let line = |id: &str, at: i64| json!({ "id": id, "timestamp": at, "chars": 20, "game_id": "g1" });
        let rows = [line("a", 1_797_600_000), line("b", 1_797_600_010), game];
        self.ok("POST", "/ingest/gsm", json!({ "rows": rows })).await
    }
}

#[tokio::test]
async fn what_gsm_has_comes_first() {
    let site = Site::new();
    let packed = format!("data:image/png;base64,{}", BASE64_STANDARD.encode(picture(90)));
    assert_eq!(site.gsm(game(&packed)).await["problems"], json!([]));
    let title = site.title("Summer Pockets").await;
    let facts = &title["facts"];
    assert_eq!(
        (&facts["description"], &facts["genres"]),
        (&json!("An island."), &json!(["Drama", "Romance"]))
    );
    assert_eq!((&facts["released"], &facts["characters"]), (&json!("2018-06-29"), &json!(920_000)));
    assert_eq!((&facts["english"], &facts["romaji"]), (&json!("Summer Pockets EN"), &Value::Null));
    let links: Vec<_> = facts["links"].as_array().unwrap().iter().map(|link| &link["name"]).collect();
    assert_eq!(links, ["vndb.org", "jiten.moe"], "and nothing that could run");
    assert_eq!(title["cover"]["source"]["name"], "GameSentenceMiner");
    assert_eq!((&title["length"], &title["length_source"]["id"]), (&json!(920_000), &json!("gsm")));
    assert_eq!(site.look_up().await, 0, "no site has to be asked");

    // The same again changes nothing, and another picture there comes here.
    site.gsm(game(&packed)).await;
    assert_eq!(site.title("Summer Pockets").await["cover"], title["cover"]);
    site.gsm(game(&BASE64_STANDARD.encode(picture(10)))).await;
    let newer = site.title("Summer Pockets").await;
    assert_ne!(newer["cover"], title["cover"]);

    // But not over what they chose here.
    let chosen = site.ok("PUT", &path(&title, "/facts"), json!({ "source": "vndb", "id": "v20424" })).await;
    site.gsm(game(&packed)).await;
    let after = site.title("Summer Pockets").await;
    assert_eq!((&after["cover"], &after["facts"]), (&chosen["cover"], &chosen["facts"]));
}

#[tokio::test]
async fn a_game_without_a_cover_in_gsm_gets_the_one_of_its_vndb_id() {
    let site = Site::new();
    let report = site.gsm(game("bm90IGEgcGljdHVyZQ==")).await;
    assert_eq!(report["added"], 1);
    assert!(report["problems"][0].as_str().unwrap().contains("Its cover can’t be used"), "{report}");
    assert_eq!(site.look_up().await, 1);
    let title = site.title("Summer Pockets").await;
    assert_eq!(
        (&title["facts"]["source"]["id"], &title["cover"]["source"]["id"]),
        (&json!("gsm"), &json!("vndb"))
    );
    let body = site.asked()[0].body.clone().unwrap();
    assert!(body.contains(r#"["id","=","v20424"]"#), "{body}");
}

/* ---------- What Jiten has ---------- */

#[tokio::test]
async fn jiten_says_how_long_a_novel_is_and_vndb_has_the_rated_cover() {
    let site = Site::jiten();
    site.add(NOVEL, "Summer Pockets", Source::Gsm).await;
    let before = site.title("Summer Pockets").await;
    assert_eq!((&before["length"], &before["length_source"]), (&Value::Null, &Value::Null));
    assert_eq!(site.look_up().await, 1);

    let title = site.title("Summer Pockets").await;
    let (facts, cover) = (&title["facts"], &title["cover"]);
    assert_eq!((&facts["type"], &facts["characters"]), (&json!("Visual novel"), &json!(732_095)));
    assert_eq!(facts["difficulty"], json!({ "level": 2, "name": "Average" }));
    assert_eq!((&facts["released"], &facts["genres"][0]), (&json!("2018-06-29"), &json!("Comedy")));
    assert_eq!(facts["source"]["url"], "https://jiten.moe/decks/media/78/detail");
    assert_eq!(facts["source"]["licence"]["name"], "CC BY-SA 4.0");
    // The picture is the one VNDB's readers have rated, with VNDB's credit.
    assert_eq!(cover["source"]["url"], "https://vndb.org/v20424");
    assert_eq!((&cover["source"]["id"], &title["suggestions"]), (&json!("vndb"), &json!(0)));

    // What is left, without typing anything.
    assert_eq!((&title["length"], &title["length_source"]), (&json!(732_095), &facts["source"]));
    assert_eq!((&title["left"]["percent"], &title["left"]["characters"]), (&json!(0), &json!(727_095)));
    // What they type always wins, and goes away again.
    let typed = site.ok("PATCH", &path(&title, ""), json!({ "length": 10_000 })).await;
    assert_eq!((&typed["length"], &typed["length_source"]), (&json!(10_000), &Value::Null));
    assert_eq!((&typed["left"]["percent"], &typed["facts"]), (&json!(50), facts));
    let again = site.ok("PATCH", &path(&title, ""), json!({ "length": null })).await;
    assert_eq!((&again["length"], &again["left"]), (&title["length"], &title["left"]));

    // Only the name went out, and then the ID at VNDB.
    let asked = site.asked();
    let urls: Vec<_> = asked.iter().map(|ask| ask.url.as_str()).collect();
    assert_eq!(urls, [SUMMER_AT_JITEN, "https://api.vndb.org/kana/vn", "https://t.vndb.org/cv/30/85430.jpg"]);
    assert_eq!((&asked[0].body, &asked[2].body), (&None, &None));
    assert!(asked[1].body.as_ref().unwrap().contains(r#"["id","=","v20424"]"#));
    assert_eq!(site.look_up().await, 0, "once for each title");
}

#[tokio::test]
async fn two_editions_with_one_name_are_hers_to_choose() {
    let site = Site::jiten();
    site.add(NOVEL, "サマーポケッツ", Source::Lfg).await;
    site.look_up().await;
    let title = site.title("サマーポケッツ").await;
    assert_eq!(
        (&title["cover"], &title["facts"], &title["length"]),
        (&Value::Null, &Value::Null, &Value::Null)
    );
    let answer = site.ok("GET", &path(&title, "/suggestions"), Value::Null).await;
    let found: Vec<_> = answer["suggestions"].as_array().unwrap().iter().collect();
    let ids: Vec<_> = found.iter().map(|found| (&found["id"], &found["facts"]["characters"])).collect();
    assert_eq!(ids, [(&json!("105400"), &json!(1_083_609)), (&json!("78"), &json!(732_095))], "and no anime");
    assert!(found.iter().all(|found| found["marked"].is_null() && found["picture"].is_string()));
    // Both are one novel on VNDB, so one question is enough for their marks.
    let to_vndb: Vec<_> = site.asked().into_iter().filter_map(|ask| ask.body).collect();
    let [body] = &to_vndb[..] else { panic!("{to_vndb:?}") };
    assert!(body.contains(r#""filters":["id","=","v20424"]"#), "{body}");

    let choice = json!({ "source": "jiten", "id": "105400" });
    let chosen = site.ok("PUT", &path(&title, "/facts"), choice).await;
    assert_eq!(
        (&chosen["facts"]["name"], &chosen["length"]),
        (&found[0]["facts"]["name"], &json!(1_083_609))
    );
    // The licence is for what Jiten counts, and not for its covers.
    let credit = &chosen["cover"]["source"];
    assert_eq!((&credit["id"], &credit["licence"]), (&json!("jiten"), &Value::Null));
    let urls: Vec<_> = site.asked().into_iter().map(|ask| ask.url).collect();
    assert_eq!(urls, [format!("{JITEN}deckIds=105400"), "https://cdn.jiten.moe/105400/cover.jpg".into()]);
}

/// A site where VNDB says something else about v20424.
#[tokio::test]
async fn with_explicit_covers_no_picture_waits() {
    let marked = [
        json!({ "sexual": 1.4 }),
        json!({ "votecount": 0 }),
        json!({ "violence": 1.4 }),
        json!({ "sexual": 1.4, "violence": 1.4 }),
    ];
    // Without the setting, all of them wait.
    for (image, explicit) in marked.iter().flat_map(|image| [(image, true), (image, false)]) {
        let change = image.clone();
        let site = Site::with(move |ask| {
            let answer = recorded(ask).unwrap();
            if !ask.url.contains("api.vndb.org") {
                return Ok(answer);
            }
            let mut answer: Value = serde_json::from_slice(&answer).unwrap();
            for (name, value) in change.as_object().unwrap() {
                answer["results"][0]["image"][name] = value.clone();
            }
            Ok(answer.to_string().into_bytes())
        });
        site.ok("PATCH", "/settings", json!({ "explicit_covers": explicit })).await;
        site.add(NOVEL, "Summer Pockets", Source::Gsm).await;
        site.look_up().await;
        assert_eq!(!site.title("Summer Pockets").await["cover"].is_null(), explicit, "{image}");
    }
}

fn rated(change: impl Fn(&mut Value) + Send + Sync + 'static) -> Site {
    Site::with(move |ask| {
        let answer = with_jiten(ask).unwrap();
        if !ask.url.contains("api.vndb.org") {
            return Ok(answer);
        }
        let mut answer: Value = serde_json::from_slice(&answer).unwrap();
        change(&mut answer["results"]);
        Ok(answer.to_string().into_bytes())
    })
}

#[tokio::test]
async fn a_picture_of_jiten_has_to_pass_the_marks_of_vndb() {
    let marked = |results: &mut Value| results[0]["image"]["sexual"] = json!(1.4);
    let gone = |results: &mut Value| *results = json!([]);
    let without = |results: &mut Value| results[0]["image"] = Value::Null;
    let sites = [(rated(marked), "sexual"), (rated(gone), "not rated"), (rated(without), "not rated")];
    for (site, mark) in sites {
        // One that is sure, and one that isn't.
        for name in ["Summer Pockets", "サマーポケッツ"] {
            site.add(NOVEL, name, Source::Gsm).await;
        }
        assert_eq!(site.look_up().await, 2);
        let asked = site.asked();
        assert!(asked.iter().all(|ask| !ask.url.ends_with(".jpg")), "{mark}: {asked:?}");
        for (name, how_many) in [("Summer Pockets", 1), ("サマーポケッツ", 2)] {
            let title = site.title(name).await;
            assert_eq!(title["cover"], Value::Null, "{mark}");
            let answer = site.ok("GET", &path(&title, "/suggestions"), Value::Null).await;
            let found = answer["suggestions"].as_array().unwrap();
            assert_eq!(found.len(), how_many);
            for found in found {
                assert_eq!((&found["marked"], &found["picture"]), (&json!(mark), &Value::Null));
            }
        }
        // The facts are right all the same, and they can take the picture.
        let title = site.title("Summer Pockets").await;
        assert_eq!(title["length"], 732_095);
        let choice = json!({ "source": "jiten", "id": "78" });
        let chosen = site.ok("PUT", &path(&title, "/facts"), choice).await;
        assert_eq!(chosen["cover"]["source"]["id"], "jiten");
    }
}

#[tokio::test]
async fn what_is_only_for_adults_isnt_cleared_by_vndb() {
    let site = Site::jiten();
    site.add(NOVEL, "月姫", Source::Gsm).await;
    let title = site.title("月姫").await;
    let answer = site.ok("POST", &path(&title, "/suggestions"), json!({})).await;
    let first = &answer["suggestions"][0];
    assert_eq!((&first["id"], &first["marked"]), (&json!("95427"), &json!("not rated")));
    assert!(site.asked().iter().all(|ask| !ask.url.contains("/95427/")));
}

#[tokio::test]
async fn when_vndb_is_silent_a_search_goes_on_without_pictures() {
    let site = Site::with(|ask| match ask.url.contains("vndb.org") {
        true => anyhow::bail!("VNDB answered 502"),
        false => Ok(with_jiten(ask).unwrap()),
    });
    site.add(NOVEL, "Summer Pockets", Source::Gsm).await;
    // By itself Michi waits for the mark, and asks again later.
    assert_eq!(site.app.look_up_new().await.unwrap(), (0, false));
    assert_eq!(site.count("title_facts").await, 0);
    let title = site.title("Summer Pockets").await;
    let answer = site.ok("POST", &path(&title, "/suggestions"), json!({})).await;
    let found: Vec<_> = answer["suggestions"].as_array().unwrap().iter().collect();
    // What fits the activity comes first, and only the novels need a mark.
    let marks: Vec<_> = found.iter().map(|found| (&found["id"], &found["marked"])).collect();
    let (unrated, fine) = (json!("not rated"), Value::Null);
    let wanted = [(&json!("78"), &unrated), (&json!("105400"), &unrated), (&json!("115728"), &fine)];
    assert_eq!(marks, wanted);
}

#[tokio::test]
async fn shows_have_a_cover_from_jiten_and_no_length() {
    let site = Site::jiten();
    site.add(WATCHING, "葬送のフリーレン, episode 12", Source::Telly).await;
    site.add(WATCHING, "孤独のグルメ, episode 1", Source::Telly).await;
    assert_eq!(site.look_up().await, 2);
    let title = site.title("葬送のフリーレン").await;
    assert_eq!((&title["facts"]["type"], &title["facts"]["characters"]), (&json!("Anime"), &Value::Null));
    assert_eq!((&title["length"], &title["left"]), (&Value::Null, &Value::Null), "subtitles are no length");
    assert_eq!(title["cover"]["source"]["url"], "https://jiten.moe/decks/media/40963/detail");
    // There is a drama and an anime, and TVmaze would have been sure of one.
    let title = site.title("孤独のグルメ").await;
    assert_eq!((&title["facts"], &title["cover"]), (&Value::Null, &Value::Null));
    let answer = site.ok("GET", &path(&title, "/suggestions"), Value::Null).await;
    let kinds: Vec<_> = (0..2).map(|at| &answer["suggestions"][at]["facts"]["type"]).collect();
    assert_eq!(kinds, ["Drama", "Anime"]);
    assert!(site.asked().iter().all(|ask| ask.url.contains("jiten.moe/")), "nobody else has to be asked");
}

#[tokio::test]
async fn some_books_are_sure_now() {
    let site = Site::jiten();
    for name in ["コンビニ人間", "こころ", "涼宮ハルヒの憂鬱", "よつばと！"] {
        site.add(READING, name, Source::Gromit).await;
    }
    assert_eq!(site.look_up().await, 4);
    let title = site.title("コンビニ人間").await;
    assert_eq!((&title["facts"]["type"], &title["length"]), (&json!("Novel"), &json!(63_545)));
    assert_eq!(title["cover"]["source"]["name"], "Jiten");
    // A short name, a light novel that is a manga too, and a short name again.
    for (name, id) in [("こころ", "124797"), ("涼宮ハルヒの憂鬱", "54707"), ("よつばと！", "96859")]
    {
        let title = site.title(name).await;
        assert_eq!((&title["cover"], &title["facts"]), (&Value::Null, &Value::Null), "{name}");
        let answer = site.ok("GET", &path(&title, "/suggestions"), Value::Null).await;
        assert_eq!(answer["suggestions"][0]["id"], id);
    }
    // All volumes together are no length of the one they are reading.
    let title = site.title("よつばと！").await;
    let choice = json!({ "source": "jiten", "id": "96859" });
    let chosen = site.ok("PUT", &path(&title, "/facts"), choice).await;
    let facts = &chosen["facts"];
    assert_eq!((&facts["characters"], &facts["volumes"]), (&json!(167_600), &json!(15)));
    assert_eq!((&chosen["length"], &chosen["left"]), (&Value::Null, &Value::Null));
    assert_eq!(facts["difficulty"]["name"], "Beginner");
}

#[tokio::test]
async fn a_game_that_vndb_doesnt_have_gets_its_cover() {
    let site = Site::jiten();
    let name = "ドラゴンクエストXI 過ぎ去りし時を求めて";
    site.add(NOVEL, name, Source::Gsm).await;
    site.look_up().await;
    let title = site.title(name).await;
    assert_eq!((&title["facts"]["type"], &title["length"]), (&json!("Video game"), &json!(926_593)));
    assert_eq!(title["cover"]["source"]["id"], "jiten");
    let urls: Vec<_> = site.asked().into_iter().map(|ask| ask.url).collect();
    assert_eq!(urls.len(), 2, "{urls:?}");
    assert_eq!(urls[1], "https://cdn.jiten.moe/331/cover.jpg");
}

#[tokio::test]
async fn a_video_game_goes_to_games_and_a_visual_novel_stays() {
    let site = Site::jiten();
    let name = "ドラゴンクエストXI 過ぎ去りし時を求めて";
    site.call("POST", "/activities", json!({ "name": "Games" })).await;
    site.add(NOVEL, name, Source::Lfg).await;
    site.add(NOVEL, "Summer Pockets", Source::Gsm).await;
    let old = site.title(name).await;
    site.look_up().await;
    let title = site.title(name).await;
    assert_eq!((&title["activity"], &title["seconds"]), (&json!("Games"), &old["seconds"]));
    assert_eq!(title["cover"]["source"]["id"], "jiten");
    assert_eq!(site.title("Summer Pockets").await["activity"], "Visual novels");
    assert_eq!(site.look_up().await, 0, "it isn't looked up twice");

    // They take it back, and it stays where they put it.
    site.ok("POST", &path(&old, "/split"), json!({})).await;
    site.look_up().await;
    assert_eq!(site.title(name).await["activity"], "Visual novels");
}

#[tokio::test]
async fn a_name_from_toggl_is_looked_up() {
    let site = Site::jiten();
    site.add(READING, "コンビニ人間", Source::Toggl).await;
    assert_eq!(site.look_up().await, 1);
    assert_eq!(site.title("コンビニ人間").await["cover"]["source"]["id"], "jiten");
}

/// Its API can change on any day.
#[tokio::test]
async fn without_a_jiten_that_michi_understands_the_others_go_on() {
    let changed: [fn() -> anyhow::Result<Vec<u8>>; 3] = [
        || Ok(br#"{"items": []}"#.to_vec()),
        || Ok(b"<html>We have moved</html>".to_vec()),
        || Err(NoUse("Jiten answered 404".into()).into()),
    ];
    for answer in changed {
        let site = Site::with(move |ask| match ask.url.starts_with(JITEN) {
            true => answer(),
            false => Ok(recorded(ask).unwrap()),
        });
        site.add(NOVEL, "Summer Pockets", Source::Gsm).await;
        assert_eq!(site.look_up().await, 1);
        let title = site.title("Summer Pockets").await;
        assert_eq!((&title["facts"]["source"]["id"], &title["length"]), (&json!("vndb"), &Value::Null));
    }
    // One that is only busy is asked again later, or the length would never come.
    let site = Site::with(|ask| match ask.url.starts_with(JITEN) {
        true => anyhow::bail!("Jiten answered 429 and gets a rest of 60 seconds"),
        false => Ok(recorded(ask).unwrap()),
    });
    site.add(NOVEL, "Summer Pockets", Source::Gsm).await;
    assert_eq!(site.app.look_up_new().await.unwrap(), (0, false));
    assert_eq!((site.asked().len(), site.count("title_facts").await), (1, 0));
}

#[tokio::test]
async fn a_picture_that_is_gone_isnt_asked_for_again() {
    let site = Site::with(|ask| match ask.url.ends_with(".jpg") {
        true => Err(NoUse("Jiten answered 404".into()).into()),
        false => Ok(with_jiten(ask).unwrap()),
    });
    site.add(READING, "コンビニ人間", Source::Gromit).await;
    assert_eq!(site.look_up().await, 1);
    let title = site.title("コンビニ人間").await;
    assert_eq!((&title["cover"], &title["length"]), (&Value::Null, &json!(63_545)));
    assert_eq!(site.look_up().await, 0);
}

#[tokio::test]
async fn the_address_that_gsm_has_leads_to_the_cover() {
    let site = Site::jiten();
    let mut game = game("");
    game["vndb_id"] = json!("");
    game["character_count"] = json!("0");
    game["links"] = json!(r#"[{"url": "https://jiten.moe/decks/media/331/detail", "linkType": 99}]"#);
    site.gsm(game).await;
    assert_eq!(site.look_up().await, 1);
    let title = site.title("Summer Pockets").await;
    let sources = (&title["facts"]["source"]["id"], &title["cover"]["source"]["id"]);
    assert_eq!(sources, (&json!("gsm"), &json!("jiten")));
    assert_eq!(title["length"], Value::Null, "the facts are GSM's, and it doesn't know");
    let urls: Vec<_> = site.asked().into_iter().map(|ask| ask.url).collect();
    assert_eq!(urls, [format!("{JITEN}deckIds=331"), "https://cdn.jiten.moe/331/cover.jpg".into()]);
}

#[tokio::test]
async fn jiten_isnt_asked_either_when_it_is_switched_off_or_not_about_a_title() {
    let site = Site::jiten();
    site.add(NOVEL, "Summer Pockets", Source::Auto).await;
    site.add(READING, "コンビニ人間", Source::Auto).await;
    // “Netflix” is no title, whoever says it.
    site.add(WATCHING, "Netflix", Source::Telly).await;
    site.add(READING, "Graded Readers", Source::Toggl).await;
    assert_eq!(site.look_up().await, 0);
    site.ok("PATCH", "/settings", json!({ "look_up": false })).await;
    site.add(READING, "こころ", Source::Gromit).await;
    assert_eq!(site.look_up().await, 0);
    let title = site.title("こころ").await;
    for (method, more, body) in [
        ("POST", "/suggestions", json!({ "source": "jiten" })),
        ("PUT", "/facts", json!({ "source": "jiten", "id": "124797" })),
    ] {
        assert_eq!(site.call(method, &path(&title, more), body).await.0, 409);
    }
    assert!(site.asked().is_empty());
}
