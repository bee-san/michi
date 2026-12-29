//! Titles: what is put together, what they can say about them, and that none of
//! it changes an entry.

use std::cell::Cell;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, header};
use chrono::{DateTime, Duration, Utc};
use michi::api::{self, App};
use michi::model::{Entry, Hidden, Source, new_id};
use michi::{db, devices};
use rusqlite::Connection;
use serde_json::{Value, json};
use tower::ServiceExt;

thread_local! {
    static NOW: Cell<DateTime<Utc>> = const { Cell::new(DateTime::UNIX_EPOCH) };
}

fn at(text: &str) -> DateTime<Utc> {
    text.parse().unwrap()
}

const NOVEL: usize = 1;
const READING: usize = 2;
const WATCHING: usize = 3;
const LISTENING: usize = 4;

struct Site {
    app: App,
    token: String,
}

impl Site {
    fn new() -> Self {
        let mut conn = Connection::open_in_memory().unwrap();
        db::prepare(&mut conn).unwrap();
        let token = devices::add(&conn, "Pixel").unwrap();
        let mut app = App::new(conn, "michi.example");
        app.clock = || NOW.get();
        NOW.set(at("2026-12-18T20:00:00Z"));
        Self { app, token }
    }

    async fn call(&self, method: &str, path: &str, body: Value) -> (u16, Value) {
        let body = if body.is_null() { Body::empty() } else { Body::from(body.to_string()) };
        let request = Request::builder()
            .method(method.parse::<Method>().unwrap())
            .uri(format!("/api/v1{path}"))
            .header(header::HOST, "michi.example")
            .header(header::AUTHORIZATION, format!("Bearer {}", self.token))
            .body(body)
            .unwrap();
        let response = api::router(self.app.clone()).oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        let body = to_bytes(response.into_body(), 1 << 24).await.unwrap();
        (status, serde_json::from_slice(&body).unwrap())
    }

    async fn ok(&self, method: &str, path: &str, body: Value) -> Value {
        let (status, json) = self.call(method, path, body).await;
        assert_eq!(status, 200, "{method} {path}: {json}");
        json
    }

    async fn get(&self, path: &str) -> Value {
        self.ok("GET", path, Value::Null).await
    }

    async fn refused(&self, method: &str, path: &str, body: Value) -> (u16, String) {
        let (status, json) = self.call(method, path, body.clone()).await;
        assert!(status >= 400, "{method} {path} {body}: {json}");
        (status, json["field"].as_str().unwrap_or("").to_owned())
    }

    async fn add(&self, kind: usize, title: &str, source: Source, start: &str, minutes: i64, chars: i64) {
        let (start, title) = (at(start), title.to_owned());
        self.app
            .run(move |conn, _| {
                let entry = Entry {
                    id: new_id(),
                    activity_id: db::activities(conn)?[kind].id.clone(),
                    title,
                    start_at: start,
                    end_at: Some(start + Duration::minutes(minutes)),
                    utc_offset_min: 0,
                    seconds: Some(minutes as f64 * 60.0),
                    chars,
                    lines: 0,
                    cards_mined: i64::from(chars > 0),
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

    /// The titles by name, with a field of each.
    async fn all(&self, field: &str) -> Vec<(String, Value)> {
        let answer = self.get("/titles").await;
        let titles = answer["titles"].as_array().unwrap();
        titles
            .iter()
            .map(|title| (title["title"].as_str().unwrap().to_owned(), title[field].clone()))
            .collect()
    }

    /// The address of a title.
    async fn path(&self, name: &str) -> String {
        format!("/titles/{}", self.id(name).await)
    }

    async fn id(&self, name: &str) -> String {
        let all = self.all("id").await;
        let (_, id) =
            all.iter().find(|(title, _)| title == name).unwrap_or_else(|| panic!("{name}: {all:?}"));
        id.as_str().unwrap().to_owned()
    }

    /// Every entry, as it is in the database.
    async fn entries(&self) -> String {
        self.app.run(|conn, _| Ok(format!("{:?}", db::rows_that_count(conn)?))).await.unwrap()
    }

    /// Key, name and day of each milestone for a finished title, and if it is new.
    async fn finished(&self) -> Vec<(String, String, bool)> {
        let answer = self.get("/milestones").await;
        let reached = answer["reached"].as_array().unwrap().iter();
        reached
            .filter(|milestone| milestone["key"].as_str().unwrap().starts_with("finished:"))
            .map(|milestone| {
                let text = |field: &str| milestone[field].as_str().unwrap().to_owned();
                (text("name"), text("reached_at"), milestone["new"].as_bool().unwrap())
            })
            .collect()
    }
}

/// A novel from two apps, a show, and things that aren't titles.
async fn some() -> Site {
    let site = Site::new();
    site.add(NOVEL, "Summer Pockets", Source::Gsm, "2026-12-10T18:00:00Z", 60, 10_000).await;
    site.add(NOVEL, "Summer Pockets", Source::Lfg, "2026-12-12T18:00:00Z", 60, 14_000).await;
    site.add(NOVEL, "サマーポケッツ", Source::Added, "2026-12-14T18:00:00Z", 30, 4000).await;
    site.add(READING, "こころ", Source::Gromit, "2026-12-01T18:00:00Z", 20, 3000).await;
    site.add(WATCHING, "Yuru Camp, episode 4", Source::Telly, "2026-12-15T18:00:00Z", 24, 3000).await;
    site.add(WATCHING, "Yuru Camp, episode 5", Source::Telly, "2026-12-16T18:00:00Z", 24, 3000).await;
    site.add(READING, "", Source::Added, "2026-12-16T20:00:00Z", 30, 0).await;
    site.add(0, "A deck", Source::Anki, "2026-12-16T08:00:00Z", 30, 0).await;
    site
}

#[tokio::test]
async fn a_new_log_has_no_titles() {
    let site = Site::new();
    assert_eq!(site.get("/titles").await, json!({ "titles": [], "only_cards": [] }));
    assert_eq!(site.refused("GET", "/titles/0123456789abcdef", Value::Null).await.0, 404);
}

#[tokio::test]
async fn titles_come_from_entries_and_a_show_is_one_title() {
    let site = some().await;
    let names: Vec<_> = site.all("sessions").await;
    let expected = [("Yuru Camp", 2), ("サマーポケッツ", 1), ("Summer Pockets", 2), ("こころ", 1)];
    assert_eq!(names, expected.map(|(name, sessions)| (name.to_owned(), json!(sessions))));

    let title = site.get(&site.path("Summer Pockets").await).await;
    for (field, value) in [
        ("activity", json!("Visual novels")),
        ("seconds", json!(7200)),
        ("characters", json!(24_000)),
        ("cards_mined", json!(2)),
        ("speed", json!(12_000)),
        ("days", json!(2)),
        ("first_day", json!("2026-12-10")),
        ("last_day", json!("2026-12-12")),
        ("status", Value::Null),
        ("length", Value::Null),
        ("left", Value::Null),
        ("by", json!("day")),
        ("from", json!("2026-12-10")),
        ("to", json!("2026-12-12")),
    ] {
        assert_eq!(title[field], value, "{field}");
    }
    assert_eq!(title["names"][0]["sources"], json!(["gsm", "lfg"]));
    let rows = title["rows"].as_array().unwrap();
    let speeds: Vec<_> = rows.iter().map(|row| &row["speed"]).collect();
    assert_eq!(speeds, [&json!(10_000), &Value::Null, &json!(14_000)]);
    assert_eq!(rows.iter().map(|row| row["seconds"].as_i64().unwrap()).sum::<i64>(), 7200);

    // What is watched has no speed, and 20 minutes are too few for one.
    let speeds = site.all("speed").await;
    assert_eq!((&speeds[0].1, &speeds[3].1), (&Value::Null, &Value::Null));
}

#[tokio::test]
async fn time_counts_once_here_too_and_a_night_is_split() {
    let site = Site::new();
    site.add(NOVEL, "Clannad", Source::Gsm, "2026-12-10T03:00:00Z", 120, 20_000).await;
    // A timer that ran along has the minutes, and the title keeps its session.
    site.add(READING, "Notes", Source::Added, "2026-12-10T04:30:00Z", 30, 0).await;
    site.add(READING, "Covered", Source::Auto, "2026-12-10T03:10:00Z", 10, 0).await;
    let title = site.get(&site.path("Clannad").await).await;
    assert_eq!(
        (&title["seconds"], &title["days"], &title["speed"]),
        (&json!(5400), &json!(2), &json!(10_000))
    );
    assert_eq!(title["first_day"], "2026-12-09");
    let sessions = site.get(&format!("{}/sessions", site.path("Clannad").await)).await;
    let session = &sessions["sessions"][0];
    assert_eq!(
        (&session["day"], &session["seconds"], &session["counted"]),
        (&json!("2026-12-09"), &json!(7200), &json!(5400))
    );
    assert_eq!(site.all("id").await.len(), 2);
}

#[tokio::test]
async fn rows_and_sessions_can_be_cut_to_some_days() {
    let site = some().await;
    let path = site.path("Summer Pockets").await;
    let weeks = site.get(&format!("{path}?by=week&from=2026-12-01&to=2026-12-20")).await;
    let rows: Vec<_> = weeks["rows"].as_array().unwrap().iter().map(|row| &row["characters"]).collect();
    assert_eq!(rows, [&json!(0), &json!(24_000), &json!(0)]);
    assert_eq!(weeks["characters"], 24_000);

    let sessions = site.get(&format!("{path}/sessions?most=1")).await;
    assert_eq!(
        (&sessions["sessions_in_all"], sessions["sessions"].as_array().unwrap().len()),
        (&json!(2), 1)
    );
    assert_eq!(
        (&sessions["sessions"][0]["day"], &sessions["sessions"][0]["speed"]),
        (&json!("2026-12-12"), &json!(14_000))
    );
    // The ones after `whole` have only what a picture needs, with the same numbers.
    let long = site.get(&format!("{path}/sessions")).await;
    let short = site.get(&format!("{path}/sessions?whole=1")).await;
    assert_eq!((&short["sessions_in_all"], &short["sessions"][0]), (&json!(2), &long["sessions"][0]));
    let (second, all) = (short["sessions"][1].as_object().unwrap(), &long["sessions"][1]);
    let mut names: Vec<_> = second.keys().map(String::as_str).collect();
    names.sort_unstable();
    assert_eq!(names, ["characters", "counted", "day", "id", "start"]);
    assert!(second.iter().all(|(name, value)| *value == all[name]), "{second:?} {all}");

    let sessions = site.get(&format!("{path}/sessions?from=2026-12-10&to=2026-12-11")).await;
    assert_eq!(
        (&sessions["sessions_in_all"], &sessions["sessions"][0]["day"]),
        (&json!(1), &json!("2026-12-10"))
    );

    for (query, field) in [
        ("?by=year", "by"),
        ("?from=2026-12-20&to=2026-12-01", "to"),
        ("?by=day&from=2020-01-01", "from"),
        ("/sessions?most=0", "most"),
        ("/sessions?whole=0", "whole"),
        ("/sessions?whole=x", "whole"),
        ("/sessions?most=1001", "most"),
        ("/sessions?most=x", "most"),
    ] {
        assert_eq!(
            site.refused("GET", &format!("{path}{query}"), Value::Null).await,
            (400, field.into()),
            "{query}"
        );
    }
    assert_eq!(site.refused("GET", "/titles?search=x", Value::Null).await, (400, "search".into()));
}

#[tokio::test]
async fn names_can_be_joined_and_split_and_no_entry_changes() {
    let site = some().await;
    let (entries, before) = (site.entries().await, site.get("/titles").await);
    let (main, other, kokoro) =
        (site.id("Summer Pockets").await, site.id("サマーポケッツ").await, site.id("こころ").await);
    let join = |to: &str, title: &str| (format!("/titles/{to}/join"), json!({ "title": title }));

    // こころ goes into サマーポケッツ, and both into Summer Pockets.
    let (path, body) = join(&other, &kokoro);
    site.ok("POST", &path, body).await;
    let (path, body) = join(&main, &other);
    let joined = site.ok("POST", &path, body.clone()).await;
    assert_eq!((&joined["id"], &joined["title"]), (&json!(main), &json!("Summer Pockets")));
    assert_eq!(
        (&joined["seconds"], &joined["characters"], &joined["sessions"]),
        (&json!(110 * 60 + 3600), &json!(31_000), &json!(4))
    );
    let names: Vec<_> = joined["names"].as_array().unwrap().iter().map(|name| &name["title"]).collect();
    assert_eq!(names, ["Summer Pockets", "サマーポケッツ", "こころ"]);
    assert_eq!(site.all("id").await.len(), 2);
    // The ID of a part leads to the whole.
    assert_eq!(site.get(&format!("/titles/{kokoro}")).await["id"], json!(main));

    assert_eq!(site.refused("POST", &path, body).await, (409, "title".into()));
    for (body, status) in [(json!({}), 400), (json!({ "title": "x" }), 404)] {
        assert_eq!(site.refused("POST", &path, body).await, (status, "title".into()));
    }
    let split = |id: &str| format!("/titles/{id}/split");
    assert_eq!(site.refused("POST", &split(&main), Value::Null).await.0, 409);
    assert_eq!(site.refused("POST", &split("x"), Value::Null).await.0, 404);

    // Split off, it takes with it what was joined to it before.
    let alone = site.ok("POST", &split(&other), Value::Null).await;
    assert_eq!((&alone["id"], &alone["names"].as_array().unwrap().len()), (&json!(other), &2));
    site.ok("POST", &split(&kokoro), Value::Null).await;
    assert_eq!(site.get("/titles").await, before);
    assert_eq!(site.entries().await, entries);
}

#[tokio::test]
async fn what_was_said_about_a_part_holds_for_the_whole_until_something_else_is() {
    let site = some().await;
    let (main, other) = (site.path("Summer Pockets").await, site.path("サマーポケッツ").await);
    site.ok("PATCH", &other, json!({ "status": "paused", "day": "2026-12-15", "length": 50_000 })).await;
    let id = other.rsplit('/').next().unwrap();
    let joined = site.ok("POST", &format!("{main}/join"), json!({ "title": id })).await;
    assert_eq!((&joined["status"], &joined["length"]), (&json!("paused"), &json!(50_000)));
    let changed = site.ok("PATCH", &main, json!({ "status": "reading", "length": 60_000 })).await;
    assert_eq!((&changed["status"], &changed["length"]), (&json!("reading"), &json!(60_000)));
    // Split off, the part still has its own.
    let alone = site.ok("POST", &format!("{other}/split"), Value::Null).await;
    assert_eq!((&alone["status"], &alone["length"]), (&json!("paused"), &json!(50_000)));
    // Taken away from the whole, nothing of a part comes through.
    site.ok("POST", &format!("{main}/join"), json!({ "title": id })).await;
    let none = site.ok("PATCH", &main, json!({ "status": null, "length": null })).await;
    assert_eq!(
        (&none["status"], &none["status_day"], &none["length"]),
        (&Value::Null, &Value::Null, &Value::Null)
    );
}

#[tokio::test]
async fn a_status_has_a_day_and_refuses_what_makes_no_sense() {
    let site = some().await;
    let path = site.path("Summer Pockets").await;
    let status = async |body: Value| {
        let title = site.ok("PATCH", &path, body).await;
        (
            title["status"].as_str().unwrap_or("-").to_owned(),
            title["status_day"].as_str().unwrap_or("-").to_owned(),
        )
    };
    let is = |status: &str, day: &str| (status.to_owned(), day.to_owned());
    assert_eq!(
        status(json!({ "status": "reading", "day": "2026-12-10" })).await,
        is("reading", "2026-12-10")
    );
    assert_eq!(status(json!({ "status": "reading" })).await, is("reading", "2026-12-10"));
    assert_eq!(status(json!({ "status": "paused" })).await, is("paused", "2026-12-18"));
    assert_eq!(status(json!({ "day": "2026-12-13" })).await, is("paused", "2026-12-13"));
    assert_eq!(status(json!({ "length": 90_000 })).await, is("paused", "2026-12-13"));
    assert_eq!(status(json!({ "status": null })).await, is("-", "-"));
    for (body, field) in [
        (json!({ "status": "done" }), "status"),
        (json!({ "status": "finished", "day": "2026-12-19" }), "day"),
        (json!({ "status": null, "day": "2026-12-10" }), "day"),
        (json!({ "day": "2026-12-10" }), "status"),
        (json!({ "length": 0 }), "length"),
        (json!({ "length": 1.5 }), "length"),
        (json!({ "title": "x" }), "title"),
        (json!({}), ""),
    ] {
        assert_eq!(site.refused("PATCH", &path, body.clone()).await, (400, field.into()), "{body}");
    }
    let title = site.get(&path).await;
    assert_eq!((&title["status"], &title["length"]), (&Value::Null, &json!(90_000)));
}

#[tokio::test]
async fn finishing_a_title_is_a_milestone() {
    let site = some().await;
    let path = site.path("Summer Pockets").await;
    let set = async |status: &str, day: Option<&str>| {
        site.ok("PATCH", &path, json!({ "status": status, "day": day })).await
    };
    let one = |time: &str, new| vec![("Finished Summer Pockets".to_owned(), time.to_owned(), new)];

    set("finished", None).await;
    assert_eq!(site.finished().await, one("2026-12-18T20:00:00+00:00", true));
    let new = site.get("/today").await["milestones_new"].clone();
    assert!(new.as_array().unwrap().iter().any(|milestone| milestone["name"] == "Finished Summer Pockets"));
    // The day was wrong: it ended with the last thing done that day.
    set("finished", Some("2026-12-12")).await;
    assert_eq!(site.finished().await, one("2026-12-12T19:00:00+00:00", true));
    // And it was a slip.
    set("reading", None).await;
    assert_eq!(site.finished().await, []);

    // Reading it once more, after more than a day, takes nothing away.
    set("finished", Some("2026-12-14")).await;
    NOW.set(at("2026-12-20T20:00:00Z"));
    set("reading", None).await;
    assert_eq!(site.finished().await, one("2026-12-14T18:30:00+00:00", true));
    set("finished", None).await;
    assert_eq!(site.finished().await, one("2026-12-14T18:30:00+00:00", true));
    set("dropped", None).await;
    assert_eq!(site.finished().await, one("2026-12-14T18:30:00+00:00", true));

    // Finished under one name, it isn't finished again as a part of another.
    let other = site.path("サマーポケッツ").await;
    let id = path.rsplit('/').next().unwrap();
    site.ok("POST", &format!("{other}/join"), json!({ "title": id })).await;
    site.ok("PATCH", &other, json!({ "status": "finished" })).await;
    assert_eq!(site.finished().await.len(), 1);

    // Long ago is no news.
    site.ok("PATCH", &site.path("こころ").await, json!({ "status": "finished", "day": "2026-12-01" })).await;
    let kokoro = ("Finished こころ".to_owned(), "2026-12-01T18:20:00+00:00".to_owned(), false);
    assert_eq!(site.finished().await.pop(), Some(kokoro));
}

/// The names of the titles Today opens with.
async fn on_today(site: &Site) -> Vec<String> {
    let today = site.get("/today").await;
    let titles = today["titles"].as_array().unwrap().iter();
    titles.map(|title| title["title"].as_str().unwrap().to_owned()).collect()
}

#[tokio::test]
async fn today_opens_with_the_title_they_are_on() {
    let site = some().await;
    // Nothing today: the last one, with its last session.
    let today = site.get("/today").await;
    let [title] = today["titles"].as_array().unwrap().as_slice() else { panic!("{today}") };
    assert_eq!((&title["title"], &title["sessions"]), (&json!("Yuru Camp"), &json!(2)));
    assert_eq!(title["session"]["title"], "Yuru Camp, episode 5");
    assert_eq!(title["session"]["day"], "2026-12-16");
    assert_eq!((&title["session"]["counted"], &title["session"]["speed"]), (&json!(1440), &Value::Null));
    // All of it is what the page of the title has.
    let page = site.get(&site.path("Yuru Camp").await).await;
    for (field, value) in title.as_object().unwrap().iter().filter(|(field, _)| *field != "session") {
        assert_eq!(&page[field], value, "{field}");
    }

    // One that is put aside makes room for the one before it, and a podcast never fills it.
    site.ok("PATCH", &site.path("Yuru Camp").await, json!({ "status": "finished" })).await;
    assert_eq!(on_today(&site).await, ["サマーポケッツ"]);
    site.add(LISTENING, "Nihongo con Teppei", Source::Timer, "2026-12-17T12:00:00Z", 30, 0).await;
    assert_eq!(on_today(&site).await, ["サマーポケッツ"]);
    for name in ["サマーポケッツ", "Summer Pockets", "こころ"] {
        site.ok("PATCH", &site.path(name).await, json!({ "status": "paused" })).await;
    }
    assert_eq!(on_today(&site).await, [""; 0]);

    // Today's own come whatever their status is, the last one first, and a podcast after them.
    site.add(READING, "こころ", Source::Gromit, "2026-12-18T09:00:00Z", 20, 3000).await;
    site.add(NOVEL, "Summer Pockets", Source::Gsm, "2026-12-18T13:00:00Z", 60, 9000).await;
    site.add(LISTENING, "Nihongo con Teppei", Source::Timer, "2026-12-18T17:00:00Z", 30, 0).await;
    assert_eq!(on_today(&site).await, ["Summer Pockets", "こころ", "Nihongo con Teppei"]);
    // Unless it is running.
    let podcast = json!({ "activity": "listening", "title": "Nihongo con Teppei" });
    assert_eq!(site.call("POST", "/timer/start", podcast).await.0, 201);
    assert_eq!(on_today(&site).await, ["Nihongo con Teppei", "Summer Pockets", "こころ"]);
    let today = site.get("/today").await;
    assert_eq!(today["titles"][0]["session"]["end"], Value::Null);
    assert_eq!(today["timer"]["title_id"], today["titles"][0]["id"]);

    // A title from long ago isn't where they are.
    let site = Site::new();
    site.add(NOVEL, "Summer Pockets", Source::Gsm, "2026-12-03T18:00:00Z", 60, 9000).await;
    assert_eq!(on_today(&site).await, [""; 0]);
    site.add(NOVEL, "AIR", Source::Gsm, "2026-12-04T18:00:00Z", 60, 9000).await;
    assert_eq!(on_today(&site).await, ["AIR"]);
}

#[tokio::test]
async fn entries_say_which_title_they_are_a_part_of() {
    let site = some().await;
    let whole = site.path("Summer Pockets").await;
    let part = site.id("サマーポケッツ").await;
    site.ok("POST", &format!("{whole}/join"), json!({ "title": part })).await;
    let id = site.id("Summer Pockets").await;
    let joined = site.get("/days/2026-12-14").await;
    assert_eq!(joined["entries"][0]["title"], "サマーポケッツ");
    assert_eq!(joined["entries"][0]["title_id"], id.as_str());
    // Anki and entries without a title are a part of none.
    let day = site.get("/days/2026-12-16").await;
    let ids: Vec<_> = day["entries"].as_array().unwrap().iter().map(|entry| &entry["title_id"]).collect();
    assert_eq!(ids, [&Value::Null, &json!(site.id("Yuru Camp").await), &Value::Null]);
    let speed = site.get("/stats/speed?from=2026-12-01&to=2026-12-18").await;
    let novels = speed["kinds"].as_array().unwrap().iter().find(|kind| kind["activity"] == "Visual novels");
    for title in novels.unwrap()["titles"].as_array().unwrap() {
        assert_eq!(title["title_id"], id.as_str(), "{title}");
    }
}

#[tokio::test]
async fn what_is_left_goes_by_their_own_speed() {
    let site = some().await;
    let left = async |name: &str, length: i64| {
        site.ok("PATCH", &site.path(name).await, json!({ "length": length })).await["left"].clone()
    };
    assert_eq!(
        left("Summer Pockets", 84_000).await,
        json!({
            "percent": 28, "characters": 60_000, "seconds": 18_000, "speed": 12_000,
            "text": "60,000 characters to go: about 5 h, at 12,000 characters an hour.",
        })
    );
    // 20 minutes of こころ and nothing else in that kind: no speed, no guess.
    assert_eq!(
        left("こころ", 170_000).await,
        json!({ "percent": 1, "characters": 167_000, "seconds": null, "speed": null, "text": "167,000 characters to go." })
    );
    // With an hour of other books, their speed stands in.
    site.add(READING, "雪国", Source::Gromit, "2026-12-17T18:00:00Z", 100, 15_000).await;
    let kokoro = left("こころ", 170_000).await;
    assert_eq!((&kokoro["seconds"], &kokoro["speed"]), (&json!(66_800), &json!(9000)));
    assert!(kokoro["text"].as_str().unwrap().ends_with(" an hour."), "{kokoro}");
    // Longer than they typed.
    assert_eq!(left("Summer Pockets", 20_000).await["text"], "All of its characters are read.");
    let path = site.path("Summer Pockets").await;
    assert_eq!(site.ok("PATCH", &path, json!({ "status": "finished" })).await["left"], Value::Null);
    // Without characters nothing can be said.
    site.add(READING, "Paper book", Source::Added, "2026-12-17T20:00:00Z", 60, 0).await;
    assert_eq!(left("Paper book", 100_000).await, Value::Null);
}

#[tokio::test]
async fn a_title_can_be_filed_under_another_activity_and_what_comes_later_follows() {
    let site = Site::new();
    site.call("POST", "/activities", json!({ "name": "Games" })).await;
    site.add(NOVEL, "Zelda", Source::Lfg, "2026-12-10T10:00:00Z", 60, 600).await;
    site.add(NOVEL, "Clannad", Source::Lfg, "2026-12-10T12:00:00Z", 30, 300).await;
    let (old, before) = (site.path("Zelda").await, site.entries().await);
    site.ok("PATCH", &old, json!({ "status": "paused" })).await;

    let zelda = site.ok("PATCH", &old, json!({ "activity": "Games" })).await;
    assert_eq!((&zelda["activity"], &zelda["title"]), (&json!("Games"), &json!("Zelda")));
    assert_eq!((&zelda["seconds"], &zelda["status"]), (&json!(3600), &json!("paused")));
    assert_eq!(site.entries().await, before, "no entry changes");
    // Its old address still opens it.
    assert_eq!(site.get(&old).await["id"], zelda["id"]);

    // The day counts it as a game, and so does a session that comes later.
    site.add(NOVEL, "Zelda", Source::Lfg, "2026-12-10T14:00:00Z", 60, 600).await;
    let day = site.get("/days/2026-12-10").await;
    let time: Vec<_> = day["activities"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| (a["name"].clone(), a["seconds"].clone()))
        .collect();
    assert!(time.contains(&(json!("Games"), json!(7200))), "{time:?}");
    assert!(time.contains(&(json!("Visual novels"), json!(1800))), "{time:?}");
    assert_eq!(day["seconds"], 9000);
    assert_eq!(site.get(&old).await["seconds"], 7200);

    // The same again changes nothing, and splitting takes it back.
    site.ok("PATCH", &old, json!({ "activity": "Games" })).await;
    site.ok("POST", &format!("{old}/split"), json!({})).await;
    let back = site.get(&old).await;
    assert_eq!((&back["activity"], &back["seconds"]), (&json!("Visual novels"), &json!(7200)));
}

#[tokio::test]
async fn a_title_can_have_another_name_and_go_back_and_forth() {
    let site = Site::new();
    site.call("POST", "/activities", json!({ "name": "Games" })).await;
    site.add(NOVEL, "Switch game 01", Source::Lfg, "2026-12-10T10:00:00Z", 60, 600).await;
    site.add(NOVEL, "Zelda", Source::Lfg, "2026-12-11T10:00:00Z", 30, 300).await;
    let (id, zelda) = (site.path("Switch game 01").await, site.path("Zelda").await);

    // Under the name of another title it is a part of that one.
    let both = site.ok("PATCH", &id, json!({ "name": "Zelda" })).await;
    assert_eq!((&both["title"], &both["seconds"]), (&json!("Zelda"), &json!(5400)));
    // All of it moves, and back again.
    let games = site.ok("PATCH", &zelda, json!({ "activity": "Games" })).await;
    assert_eq!((&games["activity"], &games["seconds"]), (&json!("Games"), &json!(5400)));
    let novels = site.ok("PATCH", &id, json!({ "activity": "Visual novels" })).await;
    assert_eq!((&novels["activity"], &novels["seconds"]), (&json!("Visual novels"), &json!(5400)));
    assert_eq!(site.all("id").await.len(), 1);

    for (body, field) in [
        (json!({ "name": "" }), "name"),
        (json!({ "activity": "Anki" }), "activity"),
        (json!({ "activity": "No such" }), "activity"),
        (json!({ "name": "A", "status": "paused" }), "status"),
    ] {
        assert_eq!(site.refused("PATCH", &id, body.clone()).await.1, field, "{body}");
    }
    assert_eq!(site.get(&id).await["title"], "Zelda");
}

#[tokio::test]
async fn a_site_or_a_kind_of_thing_is_no_title() {
    let site = Site::new();
    for (kind, title) in
        [(WATCHING, "Netflix"), (WATCHING, "Subbed anime #"), (WATCHING, "Ponyo"), (READING, "Manga [deep]")]
    {
        site.add(kind, title, Source::Toggl, "2026-12-10T10:00:00Z", 60, 0).await;
    }
    let mut general = site.all("general").await;
    general.sort_by(|a, b| a.0.cmp(&b.0));
    let general: Vec<_> =
        general.into_iter().filter(|(_, is)| *is == json!(true)).map(|(name, _)| name).collect();
    assert_eq!(general, ["Manga [deep]", "Netflix", "Subbed anime #"]);
}

#[tokio::test]
async fn a_joined_name_is_one_title_in_every_list() {
    let site = Site::new();
    site.add(NOVEL, "千恋＊万花", Source::Gsm, "2026-12-10T10:00:00Z", 60, 6000).await;
    site.add(NOVEL, "Senren Banka", Source::Lfg, "2026-12-11T10:00:00Z", 60, 6000).await;
    let (main, other) = (site.path("千恋＊万花").await, site.id("Senren Banka").await);
    site.ok("POST", &format!("{main}/join"), json!({ "title": other })).await;
    let speed = site.get("/stats/speed?by=month").await;
    let titles = speed["kinds"][0]["titles"].as_array().unwrap().clone();
    assert_eq!(titles.len(), 1, "{titles:?}");
    assert_eq!((&titles[0]["title"], &titles[0]["seconds"]), (&json!("千恋＊万花"), &json!(7200)));
    let summary = site.get("/stats/summary?range=all").await;
    assert_eq!(summary["titles"].as_array().unwrap().len(), 1, "{}", summary["titles"]);
}
