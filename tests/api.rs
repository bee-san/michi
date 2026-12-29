//! The API, asked the way a device asks it. tests/docs.rs has the same over a
//! real connection, with curl, and tests/access.rs who may ask.

use std::cell::Cell;

use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, Method, Request, header};
use chrono::{DateTime, Utc};
use michi::api::{self, App};
use michi::error::Error;
use michi::ingest::{Batch, Payload, Reader, Report};
use michi::model::{Entry, Hidden, IngestSource, Source, new_id};
use michi::{db, devices};
use rusqlite::Connection;
use serde_json::{Value, json};
use tower::ServiceExt;

thread_local! {
    /// What the server thinks the time is. Every test has a thread of its own,
    /// and the server asks for the time on it.
    static NOW: Cell<DateTime<Utc>> = const { Cell::new(DateTime::UNIX_EPOCH) };
}

fn at(text: &str) -> DateTime<Utc> {
    text.parse().unwrap()
}

/// Friday, 20:00 in London.
const FRIDAY: &str = "2026-12-18T20:00:00Z";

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
        let site = Self { app, token };
        site.set_time(FRIDAY);
        site
    }

    fn set_time(&self, now: &str) {
        NOW.set(at(now));
    }

    async fn ask(&self, request: Request<Body>) -> (u16, HeaderMap, Value) {
        let response = api::router(self.app.clone()).oneshot(request).await.unwrap();
        let (status, headers) = (response.status().as_u16(), response.headers().clone());
        let body = to_bytes(response.into_body(), 1 << 24).await.unwrap();
        let json = serde_json::from_slice(&body)
            .unwrap_or_else(|_| panic!("{status} isn't JSON: {}", String::from_utf8_lossy(&body)));
        (status, headers, json)
    }

    fn request(&self, method: Method, path: &str) -> axum::http::request::Builder {
        Request::builder()
            .method(method)
            .uri(format!("/api/v1{path}"))
            .header(header::HOST, "michi.example")
            .header(header::AUTHORIZATION, format!("Bearer {}", self.token))
    }

    async fn call(&self, method: Method, path: &str, body: Value) -> (u16, Value) {
        let body = if body.is_null() { Body::empty() } else { Body::from(body.to_string()) };
        let (status, _, json) = self.ask(self.request(method, path).body(body).unwrap()).await;
        (status, json)
    }

    async fn get(&self, path: &str) -> Value {
        let (status, json) = self.call(Method::GET, path, Value::Null).await;
        assert_eq!(status, 200, "{path}: {json}");
        json
    }

    async fn post(&self, path: &str, body: Value) -> (u16, Value) {
        self.call(Method::POST, path, body).await
    }

    /// Adds time and gives back the ID.
    async fn add(&self, activity: &str, start: &str, end: &str) -> String {
        let (status, json) =
            self.post("/entries", json!({ "activity": activity, "start": start, "end": end })).await;
        assert_eq!(status, 201, "{json}");
        json["id"].as_str().unwrap().to_owned()
    }

    async fn set_goal(&self, goal: Value) -> Value {
        let (status, json) = self.call(Method::PUT, "/goals", json!({ "goals": [goal] })).await;
        assert_eq!(status, 200, "{json}");
        json
    }

    async fn sql(&self, sql: &'static str) {
        self.app.run(move |conn, _| Ok(conn.execute_batch(sql)?)).await.unwrap();
    }

    async fn number(&self, sql: &'static str) -> i64 {
        self.app.run(move |conn, _| Ok(conn.query_row(sql, [], |row| row.get(0))?)).await.unwrap()
    }

    /// Puts an entry in as a source would have.
    async fn add_from(&self, source: Source, start: &str, end: &str, seconds: f64, chars: i64) {
        let entry = entry_of(source, start, end, seconds, chars);
        self.app
            .run(move |conn, _| {
                let activity_id = db::activities(conn)?[1].id.clone();
                Ok(db::insert_entry(conn, &Entry { activity_id, ..entry })?)
            })
            .await
            .unwrap();
    }
}

fn entry_of(source: Source, start: &str, end: &str, seconds: f64, chars: i64) -> Entry {
    Entry {
        id: new_id(),
        activity_id: String::new(),
        title: "Summer Pockets".into(),
        start_at: at(start),
        end_at: Some(at(end)),
        utc_offset_min: 0,
        seconds: Some(seconds),
        chars,
        lines: 0,
        cards_mined: 0,
        source,
        via: None,
        device_id: None,
        detail: None,
        edited: false,
        hidden: Hidden::No,
        source_key: None,
        updated_at: at(end),
    }
}

#[tokio::test]
async fn a_call_notes_when_the_device_was_seen_once_a_minute() {
    let site = Site::new();
    let seen = async || site.app.run(|conn, _| Ok(devices::devices(conn)?[0].last_seen_at)).await.unwrap();
    assert_eq!(seen().await, None);
    for (now, expected) in [
        ("2026-12-18T20:00:00Z", "2026-12-18T20:00:00Z"),
        ("2026-12-18T20:00:59Z", "2026-12-18T20:00:00Z"),
        ("2026-12-18T20:01:00Z", "2026-12-18T20:01:00Z"),
    ] {
        site.set_time(now);
        site.get("/activities").await;
        assert_eq!(seen().await, Some(at(expected)), "{now}");
    }
}

#[tokio::test]
async fn wrong_addresses_and_methods_are_refused_in_json() {
    let site = Site::new();
    let (status, json) = site.call(Method::GET, "/nothing/here", Value::Null).await;
    assert_eq!(status, 404);
    assert!(json["error"].as_str().unwrap().contains("/nothing/here"), "{json}");

    for (method, path, allow) in [
        (Method::DELETE, "/today", "GET,HEAD"),
        (Method::GET, "/entries", "POST"),
        (Method::POST, "/health", "GET,HEAD"),
        (Method::POST, "/ingest/status", "GET,HEAD"),
    ] {
        let (status, headers, json) =
            site.ask(site.request(method.clone(), path).body(Body::empty()).unwrap()).await;
        assert_eq!(status, 405, "{method} {path}: {json}");
        assert_eq!(headers[header::ALLOW], allow, "{path}");
        assert!(json["error"].as_str().unwrap().contains(method.as_str()), "{json}");
    }
}

#[tokio::test]
async fn an_unexpected_failure_says_nothing_about_the_inside() {
    let site = Site::new();
    site.sql("DROP TABLE anki_days").await;
    let (status, json) = site.call(Method::GET, "/today", Value::Null).await;
    assert_eq!(status, 500);
    assert_eq!(json.as_object().unwrap().len(), 1);
    let error = json["error"].as_str().unwrap();
    assert!(error.contains("Try again") && !error.contains("anki_days"), "{error}");
}

#[tokio::test]
async fn a_new_database_answers_everything_with_nothing() {
    let site = Site::new();
    let week = json!({
        "from": "2026-12-14", "seconds": 0, "target": null, "percent": null, "left": null,
        "a_day": null, "text": null, "days_at_goal": 0, "same_point_last_week": 0, "pace": null,
    });
    let streak = json!({
        "days": 0, "includes_today": false, "longest": 0, "at_goal_last_30": 0, "goal_days_last_30": { "set": 0, "reached": 0 }, "rest_today": false,
        "text": "Today can start a streak.",
    });
    let today = site.get("/today").await;
    assert_eq!(
        today,
        json!({
            "day": "2026-12-18",
            "now": "2026-12-18T20:00:00+00:00",
            "ends_at": "2026-12-19T04:00:00+00:00",
            "first_day": null,
            "seconds": 0,
            "goal": null,
            "plans": [],
            "week": week,
            "streak": streak,
            "steps": null,
            "cards": 0,
            "characters": 0,
            "cards_mined": 0,
            "activities": [],
            "colours": michi::colours::own(),
            "titles": [],
            "entries": [],
            "timer": null,
            "milestones_new": [],
            "achievements_new": [],
        })
    );
    assert_eq!(
        site.get("/goals").await,
        json!({
            "day": "2026-12-18", "goals": [], "plans": [], "heading": [], "rest_days": [], "week": week, "streak": streak,
            "best_day": null, "best_week": null, "milestones_new": [], "earlier": [],
        })
    );
    let milestones = site.get("/milestones").await;
    assert_eq!(milestones["reached"], json!([]));
    let next: Vec<_> = milestones["next"].as_array().unwrap().iter().map(|next| &next["key"]).collect();
    assert_eq!(next, ["streak:3", "hours:10", "cards:1000", "characters:100000"]);
    let all = site.get("/stats/summary?range=all").await;
    assert_eq!(
        (&all["from"], &all["to"], &all["days"]),
        (&json!("2026-12-18"), &json!("2026-12-18"), &json!(1))
    );
    assert_eq!((&all["best_day"], &all["previous"]), (&Value::Null, &Value::Null));
    assert_eq!(site.get("/history?from=2026-12-17&to=2026-12-18").await["days"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn today_shows_the_goal_the_week_the_streak_and_the_entries() {
    let site = Site::new();
    // A goal of an hour from the 14th, and two hours from today.
    site.set_time("2026-12-10T12:00:00Z");
    site.add("Reading", "2026-12-10T10:00:00Z", "2026-12-10T10:30:00Z").await;
    site.set_time("2026-12-14T12:00:00Z");
    site.set_goal(json!({ "kind": "daily_minutes", "target": 60 })).await;
    site.set_goal(json!({ "kind": "weekly_minutes", "target": 600 })).await;
    site.set_time(FRIDAY);
    for day in ["15", "16", "17"] {
        let time = |hour| format!("2026-12-{day}T{hour}:00:00Z");
        site.add("Watching", &time("18"), &time("19")).await;
    }
    site.set_goal(json!({ "kind": "daily_minutes", "target": 120 })).await;
    site.add("Reading", "2026-12-18T09:00:00Z", "2026-12-18T10:35:00Z").await;
    site.sql("INSERT INTO anki_days VALUES ('2026-12-18', 210, 140, 1500, 0.9, 12, 800, '')").await;
    site.sql("INSERT INTO day_chars VALUES ('2026-12-18', 'tidepool', 2600, 90)").await;

    let today = site.get("/today").await;
    assert_eq!(today["seconds"], 95 * 60);
    assert_eq!(
        today["goal"],
        json!({
            "kind": "daily_minutes", "target": 120, "reached": false, "reached_at": null, "left": 25,
            "text": "25 min to go.",
        })
    );
    // Today isn't there yet, which doesn't end the streak.
    assert_eq!(
        today["streak"],
        json!({
            "days": 3, "includes_today": false, "longest": 3, "at_goal_last_30": 4, "goal_days_last_30": { "set": 5, "reached": 3 }, "rest_today": false,
            "text": "3 days in a row. Today can make it 4.",
        })
    );
    assert_eq!((&today["cards"], &today["characters"]), (&json!(140), &json!(2600)));
    // The 10th is a Thursday, so it was before this point of last week.
    assert_eq!(
        today["week"],
        json!({
            "from": "2026-12-14", "seconds": (180 + 95) * 60, "target": 600, "percent": 45,
            "left": 325, "a_day": 109, "text": "5 h 25 min to go. 1 h 49 min a day gets there by Sunday.",
            "days_at_goal": 3, "same_point_last_week": 1800,
            "pace": { "kind": "ahead", "text": "4 h 5 min ahead of this point last week." },
        })
    );

    site.add("Anki", "2026-12-18T17:30:00Z", "2026-12-18T18:30:00Z").await;
    let today = site.get("/today").await;
    assert_eq!(
        today["goal"],
        json!({
            "kind": "daily_minutes", "target": 120, "reached": true,
            "reached_at": "2026-12-18T17:55:00+00:00", "left": 0, "text": "Goal reached.",
        })
    );
    assert_eq!(
        today["streak"],
        json!({
            "days": 4, "includes_today": true, "longest": 4, "at_goal_last_30": 5,
            "goal_days_last_30": { "set": 5, "reached": 4 }, "rest_today": false,
            "text": "4 days in a row.",
        })
    );
    let names: Vec<_> =
        today["activities"].as_array().unwrap().iter().map(|a| (&a["name"], &a["seconds"])).collect();
    assert_eq!(names, [(&json!("Anki"), &json!(3600)), (&json!("Reading"), &json!(5700))]);
    let entries = today["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0]["start"], "2026-12-18T09:00:00+00:00");
    assert_eq!((&entries[0]["counted"], &entries[0]["source"]), (&json!(5700), &json!("added")));
}

#[tokio::test]
async fn a_day_starts_at_four_and_an_entry_across_it_is_split() {
    let site = Site::new();
    // In British Summer Time, 04:00 is 03:00 UTC.
    site.set_time("2026-07-10T02:30:00Z");
    assert_eq!(site.get("/today").await["day"], "2026-07-09");
    site.set_time("2026-07-10T09:00:00Z");
    let id = site.add("Reading", "2026-07-10T03:30:00+01:00", "2026-07-10T04:15:00+01:00").await;
    for (day, seconds) in [("2026-07-09", 1800), ("2026-07-10", 900)] {
        let day = site.get(&format!("/days/{day}")).await;
        assert_eq!(day["seconds"], seconds);
        assert_eq!(day["entries"][0]["id"], id);
        assert_eq!(day["entries"][0]["seconds"], 2700);
        assert_eq!(day["entries"][0]["counted"], seconds);
        assert_eq!(day["entries"][0]["start"], "2026-07-10T03:30:00+01:00");
    }
}

#[tokio::test]
async fn an_entry_from_another_country_uses_its_own_clock() {
    let site = Site::new();
    // 03:30 in Tokyo is still the 16th there. In London it was 18:30 on the 16th.
    site.add("Reading", "2026-12-17T03:30:00+09:00", "2026-12-17T04:30:00+09:00").await;
    let seconds = async |day: &str| site.get(&format!("/days/{day}")).await["seconds"].clone();
    assert_eq!((seconds("2026-12-16").await, seconds("2026-12-17").await), (json!(1800), json!(1800)));

    // A Z says when and not where, so it was in London: 03:30 in summer.
    site.add("Reading", "2026-07-10T02:30:00Z", "2026-07-10T02:40:00Z").await;
    assert_eq!(seconds("2026-07-09").await, 600);
    assert_eq!(site.get("/days/2026-07-09").await["entries"][0]["start"], "2026-07-10T03:30:00+01:00");

    // The clocks went back in this night. The entry started in summer time.
    site.add("Reading", "2026-10-24T23:30:00Z", "2026-10-25T04:30:00Z").await;
    assert_eq!(
        (seconds("2026-10-24").await, seconds("2026-10-25").await),
        (json!(4 * 3600 + 1800), json!(1800))
    );
}

#[tokio::test]
async fn a_minute_in_two_entries_counts_once() {
    let site = Site::new();
    // The window rules saw 10:00 to 12:00. GSM knows 10:30 to 11:30, with 45
    // minutes of reading in it.
    site.add_from(Source::Auto, "2026-12-18T10:00:00Z", "2026-12-18T12:00:00Z", 7200.0, 0).await;
    site.add_from(Source::Gsm, "2026-12-18T10:30:00Z", "2026-12-18T11:30:00Z", 2700.0, 9800).await;
    let today = site.get("/today").await;
    assert_eq!(today["seconds"], 3600 + 2700);
    let counted: Vec<_> = today["entries"].as_array().unwrap().iter().map(|e| e["counted"].clone()).collect();
    assert_eq!(counted, [json!(3600), json!(2700)]);
    assert_eq!(today["characters"], 9800);

    // Two entries added by hand share the time, and beat the rest.
    site.add("Reading", "2026-12-18T11:00:00Z", "2026-12-18T11:30:00Z").await;
    site.add("Listening", "2026-12-18T11:00:00Z", "2026-12-18T11:30:00Z").await;
    let today = site.get("/today").await;
    assert_eq!(today["seconds"], 3600 + 1350 + 1800);
    let by_name = |name: &str| {
        today["activities"].as_array().unwrap().iter().find(|a| a["name"] == name).unwrap()["seconds"].clone()
    };
    assert_eq!((by_name("Reading"), by_name("Listening")), (json!(900), json!(900)));

    // Three that share a goal of two hours reach it, thirds of seconds or not.
    let site = Site::new();
    site.set_goal(json!({ "kind": "daily_minutes", "target": 1 })).await;
    for activity in ["Anki", "Reading", "Listening"] {
        let (start, end) = ("2026-12-18T09:00:00.100Z", "2026-12-18T09:01:00.100Z");
        site.add(activity, start, end).await;
    }
    let today = site.get("/today").await;
    assert_eq!((&today["seconds"], &today["goal"]["reached"]), (&json!(60), &json!(true)));
    let shares = today["activities"].as_array().unwrap().iter().map(|a| a["seconds"].as_i64().unwrap());
    assert_eq!(shares.sum::<i64>(), 60);
}

#[tokio::test]
async fn hidden_entries_dont_count() {
    let site = Site::new();
    site.add_from(Source::Gsm, "2026-12-18T10:00:00Z", "2026-12-18T11:00:00Z", 3600.0, 500).await;
    site.sql("UPDATE entries SET hidden = 1").await;
    let today = site.get("/today").await;
    assert_eq!(
        (&today["seconds"], &today["characters"], &today["entries"]),
        (&json!(0), &json!(0), &json!([]))
    );
}

#[tokio::test]
async fn a_changed_goal_starts_today_and_leaves_the_past_alone() {
    let site = Site::new();
    site.set_time("2026-12-16T12:00:00Z");
    site.set_goal(json!({ "kind": "daily_minutes", "target": 30 })).await;
    site.add("Reading", "2026-12-16T09:00:00Z", "2026-12-16T09:45:00Z").await;
    site.set_time(FRIDAY);
    site.add("Reading", "2026-12-18T09:00:00Z", "2026-12-18T09:45:00Z").await;
    site.set_goal(json!({ "kind": "daily_minutes", "target": 90 })).await;
    // Twice in one day is fine, and keeps only the last.
    let goals = site.set_goal(json!({ "kind": "daily_minutes", "target": 60 })).await;
    assert_eq!(
        goals["goals"],
        json!([{
            "kind": "daily_minutes", "activity": null, "activity_id": null, "target": 60,
            "from": "2026-12-18", "done": 45, "left": 15, "reached": false, "a_day": null,
            "text": "15 min to go.",
        }])
    );
    assert_eq!(
        goals["earlier"],
        json!([{
            "kind": "daily_minutes", "activity": null, "activity_id": null, "target": 30,
            "from": "2026-12-16", "to": "2026-12-17",
        }])
    );
    let history = site.get("/history?from=2026-12-15&to=2026-12-18").await;
    let reached: Vec<_> = history["days"].as_array().unwrap().iter().map(|day| day["goal"].clone()).collect();
    assert_eq!(
        reached,
        [
            Value::Null,
            json!({ "target": 30, "reached": true }),
            json!({ "target": 30, "reached": false }),
            json!({ "target": 60, "reached": false }),
        ]
    );

    // Ending it today leaves only the days before.
    let goals = site.set_goal(json!({ "kind": "daily_minutes", "target": null })).await;
    assert_eq!((goals["goals"].clone(), goals["earlier"].as_array().unwrap().len()), (json!([]), 1));
}

#[tokio::test]
async fn every_kind_of_goal_shows_how_far_it_is() {
    let site = Site::new();
    site.add("Reading", "2026-12-17T09:00:00Z", "2026-12-17T11:00:00Z").await;
    site.add("Watching", "2026-12-18T09:00:00Z", "2026-12-18T09:30:30Z").await;
    site.sql("INSERT INTO anki_days VALUES ('2026-12-18', 210, 140, 1500, 0.9, 12, 800, '')").await;
    let (status, json) = site
        .call(
            Method::PUT,
            "/goals",
            json!({ "goals": [
                { "kind": "daily_characters", "target": 5000 },
                { "kind": "weekly_minutes", "target": 150, "activity": "Reading" },
                { "kind": "weekly_minutes", "target": 150 },
                { "kind": "daily_minutes", "target": 60 },
                { "kind": "weekly_days", "target": 5 },
                { "kind": "daily_cards", "target": 100 },
            ]}),
        )
        .await;
    assert_eq!(status, 200, "{json}");
    let found: Vec<_> = json["goals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| json!([g["kind"], g["activity"], g["done"], g["left"], g["reached"]]))
        .collect();
    assert_eq!(
        found,
        [
            json!(["daily_minutes", null, 30, 30, false]),
            json!(["weekly_minutes", null, 150, 0, true]),
            json!(["weekly_minutes", "Reading", 120, 30, false]),
            // Yesterday had no goal, so its two hours were enough.
            json!(["weekly_days", null, 1, 4, false]),
            json!(["daily_cards", null, 140, 0, true]),
            json!(["daily_characters", null, 0, 5000, false]),
        ]
    );
}

#[tokio::test]
async fn bad_goals_are_refused_and_none_of_the_list_is_kept() {
    let site = Site::new();
    for (goal, field) in [
        (json!({ "kind": "daily_minutes" }), "target"),
        (json!({ "kind": "daily_minutes", "target": 0 }), "target"),
        (json!({ "kind": "daily_minutes", "target": 1441 }), "target"),
        (json!({ "kind": "daily_minutes", "target": 60.5 }), "target"),
        (json!({ "kind": "daily_minutes", "target": "60" }), "target"),
        (json!({ "kind": "weekly_days", "target": 8 }), "target"),
        (json!({ "kind": "hourly", "target": 8 }), "kind"),
        (json!({ "target": 8 }), "kind"),
        (json!({ "kind": "daily_cards", "target": 8, "activity": "Anki" }), "activity"),
        (json!({ "kind": "daily_minutes", "target": 8, "activity": "Knitting" }), "activity"),
        (json!({ "kind": "daily_minutes", "target": 8, "from": "2026-01-01" }), "from"),
        (json!(5), "goals"),
    ] {
        let body = json!({ "goals": [{ "kind": "weekly_minutes", "target": 600 }, goal] });
        let (status, json) = site.call(Method::PUT, "/goals", body).await;
        assert_eq!((status, &json["field"]), (400, &json!(field)), "{goal}: {json}");
    }
    assert_eq!(site.call(Method::PUT, "/goals", json!({})).await.1["field"], "goals");
    assert_eq!(site.get("/goals").await["goals"], json!([]));
}

#[tokio::test]
async fn history_has_a_row_for_each_day() {
    let site = Site::new();
    site.add("Reading", "2026-12-16T09:00:00Z", "2026-12-16T09:45:00Z").await;
    site.add_from(Source::Gsm, "2026-12-16T10:00:00Z", "2026-12-16T11:00:00Z", 3600.0, 9800).await;
    site.sql("INSERT INTO anki_days VALUES ('2026-12-16', 210, 140, 1500, 0.9, 12, 800, '')").await;
    let history = site.get("/history?from=2026-12-15&to=2026-12-17").await;
    let days = history["days"].as_array().unwrap();
    assert_eq!(
        days.iter().map(|d| d["day"].as_str().unwrap()).collect::<Vec<_>>(),
        ["2026-12-15", "2026-12-16", "2026-12-17"]
    );
    assert_eq!(days[0]["seconds"], 0);
    assert_eq!(days[1]["seconds"], 6300);
    assert_eq!((&days[1]["cards"], &days[1]["characters"]), (&json!(140), &json!(9800)));
    assert_eq!(days[1]["sources"], json!(["added", "anki", "gsm"]));
    assert_eq!(days[1]["activities"][0]["name"], "Visual novels");

    for (query, field) in [
        ("", "from"),
        ("?from=2026-12-01", "to"),
        ("?from=2026-12-18&to=2026-12-01", "to"),
        ("?from=2025-01-01&to=2026-12-18", "from"),
        ("?from=2026-13-01&to=2026-12-18", "from"),
        ("?from=2026-1-1&to=2026-12-18", "from"),
        ("?from=9999-01-01&to=9999-12-18", "from"),
        ("?from=2026-12-01&to=2026-12-18&day=2", "day"),
    ] {
        let (status, json) = site.call(Method::GET, &format!("/history{query}"), Value::Null).await;
        assert_eq!((status, &json["field"]), (400, &json!(field)), "{query}: {json}");
    }
    // 400 days are fine, and so are the first and last day there is.
    assert_eq!(
        site.get("/history?from=2025-11-14&to=2026-12-18").await["days"].as_array().unwrap().len(),
        400
    );
    site.get("/history?from=2000-01-01&to=2000-01-02").await;
    site.get("/history?from=2100-12-30&to=2100-12-31").await;
    assert_eq!(site.call(Method::GET, "/days/yesterday", Value::Null).await.1["field"], "day");
}

#[tokio::test]
async fn a_summary_compares_with_the_period_before() {
    let site = Site::new();
    // Last week: an hour on Monday, two on Friday evening, one on Saturday.
    site.add("Reading", "2026-12-07T09:00:00Z", "2026-12-07T10:00:00Z").await;
    site.add("Reading", "2026-12-11T19:00:00Z", "2026-12-11T21:00:00Z").await;
    site.add("Reading", "2026-12-12T09:00:00Z", "2026-12-12T10:00:00Z").await;
    // This week: three hours on Tuesday, two on Friday.
    site.add("Watching", "2026-12-15T09:00:00Z", "2026-12-15T12:00:00Z").await;
    site.add("Reading", "2026-12-18T09:00:00Z", "2026-12-18T11:00:00Z").await;

    let week = site.get("/stats/summary?range=week").await;
    assert_eq!(
        (&week["from"], &week["to"], &week["days"]),
        (&json!("2026-12-14"), &json!("2026-12-20"), &json!(5))
    );
    assert_eq!((&week["seconds"], &week["average"]["seconds"]), (&json!(18000), &json!(3600)));
    assert_eq!(week["best_day"], json!({ "day": "2026-12-15", "seconds": 10800 }));
    assert_eq!((&week["days_with_time"], &week["days_at_goal"]), (&json!(2), &json!(2)));
    let previous = &week["previous"];
    assert_eq!((&previous["from"], &previous["to"]), (&json!("2026-12-07"), &json!("2026-12-13")));
    assert_eq!(previous["seconds"], 14400);
    // Friday 20:00 last week was half way through the evening.
    assert_eq!(previous["seconds_at_same_point"], 7200);

    // The titles add up to the whole.
    let titles = week["titles"].as_array().unwrap();
    assert_eq!((titles.len(), &week["titles_in_all"]), (2, &json!(2)));
    assert_eq!((&titles[0]["activity"], &titles[0]["seconds"]), (&json!("Watching"), &json!(10800)));
    assert_eq!((&titles[1]["activity"], &titles[1]["last_day"]), (&json!("Reading"), &json!("2026-12-18")));

    // Days of their own choice, next to as many before them.
    let days = site.get("/stats/summary?from=2026-12-12&to=2026-12-15").await;
    assert_eq!((&days["range"], &days["seconds"], &days["days"]), (&json!("days"), &json!(14400), &json!(4)));
    let previous = &days["previous"];
    assert_eq!((&previous["from"], &previous["to"]), (&json!("2026-12-08"), &json!("2026-12-11")));
    assert_eq!((&previous["seconds"], &previous["seconds_at_same_point"]), (&json!(7200), &Value::Null));

    // A week that is over is compared as a whole.
    let week = site.get("/stats/summary?range=week&anchor=2026-12-13").await;
    assert_eq!((&week["seconds"], &week["days"]), (&json!(14400), &json!(7)));
    assert_eq!(week["previous"]["seconds_at_same_point"], Value::Null);

    for (range, from, to, before) in [
        ("day", "2026-12-18", "2026-12-18", "2026-12-17"),
        ("month", "2026-12-01", "2026-12-31", "2026-11-01"),
        ("year", "2026-01-01", "2026-12-31", "2025-01-01"),
    ] {
        let json = site.get(&format!("/stats/summary?range={range}")).await;
        assert_eq!((&json["from"], &json["to"]), (&json!(from), &json!(to)), "{range}");
        assert_eq!(json["previous"]["from"], before, "{range}");
    }
    let all = site.get("/stats/summary?range=all").await;
    assert_eq!((&all["from"], &all["seconds"]), (&json!("2026-12-07"), &json!(32400)));
    // The 31st of March has no day like it in February.
    site.set_time("2027-03-31T12:00:00Z");
    assert_eq!(site.get("/stats/summary?range=month").await["previous"]["seconds_at_same_point"], 0);
    // A period that hasn't begun.
    let later = site.get("/stats/summary?range=month&anchor=2027-05-01").await;
    assert_eq!((&later["days"], &later["average"]["seconds"]), (&json!(0), &json!(0)));

    for (query, field) in [
        ("", "range"),
        ("?range=decade", "range"),
        ("?range=week&anchor=today", "anchor"),
        ("?range=week&x=1", "x"),
        ("?range=week&from=2026-12-01", "range"),
        ("?from=2026-12-01", "to"),
        ("?from=2026-12-02&to=2026-12-01", "to"),
    ] {
        let (status, json) = site.call(Method::GET, &format!("/stats/summary{query}"), Value::Null).await;
        assert_eq!((status, &json["field"]), (400, &json!(field)), "{query}: {json}");
    }
}

#[tokio::test]
async fn activities_can_be_added_renamed_recoloured_and_archived() {
    let site = Site::new();
    let all = site.get("/activities").await;
    assert_eq!(all["activities"].as_array().unwrap().len(), 6);

    let (status, podcasts) = site.post("/activities", json!({ "name": " Podcasts " })).await;
    assert_eq!(status, 201);
    assert_eq!(
        (&podcasts["name"], &podcasts["colour"], &podcasts["position"], &podcasts["builtin"]),
        (&json!("Podcasts"), &json!(6), &json!(6), &Value::Null)
    );
    let path = format!("/activities/{}", podcasts["id"].as_str().unwrap());
    let (status, changed) =
        site.call(Method::PATCH, &path, json!({ "name": "podcasts", "colour": 2, "archived": true })).await;
    assert_eq!(status, 200);
    assert_eq!(
        (&changed["name"], &changed["colour"], &changed["archived"]),
        (&json!("podcasts"), &json!(2), &json!(true))
    );
    let (_, changed) = site.call(Method::PATCH, &path, json!({ "archived": false })).await;
    assert_eq!((&changed["name"], &changed["archived"]), (&json!("podcasts"), &json!(false)));

    // A renamed one still answers to its built-in key.
    let reading = all["activities"][2]["id"].as_str().unwrap();
    site.call(Method::PATCH, &format!("/activities/{reading}"), json!({ "name": "Books" })).await;
    let (status, entry) = site.post("/entries", json!({ "activity": "reading", "minutes": 5 })).await;
    assert_eq!((status, &entry["activity"]), (201, &json!("Books")));

    for (body, status, field) in [
        (json!({}), 400, json!("name")),
        (json!({ "name": " " }), 400, json!("name")),
        (json!({ "name": "x".repeat(61) }), 400, json!("name")),
        (json!({ "name": "ANKI" }), 409, json!("name")),
        (json!({ "name": "News", "colour": 8 }), 400, json!("colour")),
        (json!({ "name": "News", "color": 1 }), 400, json!("color")),
    ] {
        let (found, json) = site.post("/activities", body.clone()).await;
        assert_eq!((found, &json["field"]), (status, &field), "{body}: {json}");
    }
    assert_eq!(site.call(Method::PATCH, &path, json!({ "name": "Anki" })).await.0, 409);
    assert_eq!(site.call(Method::PATCH, &path, json!({ "archived": 1 })).await.1["field"], "archived");
    assert_eq!(site.call(Method::PATCH, &path, json!({})).await.0, 400);
    assert_eq!(site.call(Method::PATCH, "/activities/nothing", json!({ "colour": 1 })).await.0, 404);
}

#[tokio::test]
async fn time_can_be_added_in_four_ways() {
    let site = Site::new();
    let (start, end) = ("2026-12-18T13:05:00+00:00", "2026-12-18T14:00:00+00:00");
    for body in [
        json!({ "start": start, "end": end }),
        json!({ "start": start, "minutes": 55 }),
        json!({ "end": end, "minutes": 55 }),
    ] {
        let mut body = body;
        body["activity"] = "Visual novels".into();
        body["title"] = "サマーポケッツ".into();
        body["characters"] = 9800.into();
        let (status, entry) = site.post("/entries", body).await;
        assert_eq!(status, 201, "{entry}");
        assert_eq!(
            (&entry["start"], &entry["end"], &entry["seconds"]),
            (&json!(start), &json!(end), &json!(3300))
        );
        assert_eq!((&entry["title"], &entry["characters"]), (&json!("サマーポケッツ"), &json!(9800)));
        assert_eq!((&entry["source"], &entry["deleted"]), (&json!("added"), &json!(false)));
    }
    let (_, entry) = site.post("/entries", json!({ "activity": "study", "minutes": 25 })).await;
    assert_eq!(
        (&entry["start"], &entry["end"]),
        (&json!("2026-12-18T19:35:00+00:00"), &json!("2026-12-18T20:00:00+00:00"))
    );
    let devices = "SELECT count(*) FROM entries JOIN devices ON devices.id = device_id WHERE name = 'Pixel'";
    assert_eq!(site.number(devices).await, 4);
}

#[tokio::test]
async fn sending_an_entry_again_adds_nothing() {
    let site = Site::new();
    let body = json!({ "activity": "Reading", "minutes": 25, "source_key": "telly:episode:12" });
    let (status, first) = site.post("/entries", body.clone()).await;
    assert_eq!((status, &first["source_key"]), (201, &json!("telly:episode:12")));
    site.set_time("2026-12-18T21:00:00Z");
    let (status, again) = site.post("/entries", body.clone()).await;
    assert_eq!((status, &again), (200, &first));
    assert_eq!(site.number("SELECT count(*) FROM entries").await, 1);
    // A device's key can't take the place of a source's.
    assert_eq!(site.number("SELECT count(*) FROM entries WHERE source_key = 'telly:episode:12'").await, 0);

    // It doesn't bring back what was deleted, or undo a change.
    let path = format!("/entries/{}", first["id"].as_str().unwrap());
    site.call(Method::PATCH, &path, json!({ "title": "Mine" })).await;
    site.call(Method::DELETE, &path, Value::Null).await;
    let (status, again) = site.post("/entries", body).await;
    assert_eq!((status, &again["title"], &again["deleted"]), (200, &json!("Mine"), &json!(true)));
    assert_eq!(site.get("/today").await["seconds"], 0);
}

#[tokio::test]
async fn entries_that_make_no_sense_are_refused() {
    let site = Site::new();
    let (nine, ten) = ("2026-12-18T09:00:00Z", "2026-12-18T10:00:00Z");
    for (body, field) in [
        (json!({ "minutes": 5 }), "activity"),
        (json!({ "activity": "Knitting", "minutes": 5 }), "activity"),
        (json!({ "activity": 5, "minutes": 5 }), "activity"),
        (json!({ "activity": "Reading" }), "minutes"),
        (json!({ "activity": "Reading", "start": nine }), "end"),
        (json!({ "activity": "Reading", "end": ten }), "start"),
        (json!({ "activity": "Reading", "start": nine, "end": ten, "minutes": 60 }), "minutes"),
        (json!({ "activity": "Reading", "minutes": 0 }), "minutes"),
        (json!({ "activity": "Reading", "minutes": 1441 }), "minutes"),
        (json!({ "activity": "Reading", "minutes": 2.5 }), "minutes"),
        (json!({ "activity": "Reading", "start": ten, "end": nine }), "end"),
        (json!({ "activity": "Reading", "start": nine, "end": nine }), "end"),
        (json!({ "activity": "Reading", "start": "2026-12-16T09:00:00Z", "end": ten }), "end"),
        (json!({ "activity": "Reading", "start": nine, "end": "2026-12-18T20:06:00Z" }), "end"),
        (json!({ "activity": "Reading", "start": "2026-12-18T19:30:00Z", "minutes": 60 }), "minutes"),
        (json!({ "activity": "Reading", "start": "2026-12-18T09:00:00", "end": ten }), "start"),
        (json!({ "activity": "Reading", "start": "0000-01-01T00:00:00+10:00", "minutes": 5 }), "start"),
        (json!({ "activity": "Reading", "start": "2026-12-18T09:00:00+23:00", "end": ten }), "start"),
        (json!({ "activity": "Reading", "start": 1_797_584_400, "end": ten }), "start"),
        (json!({ "activity": "Reading", "minutes": 5, "title": "x".repeat(501) }), "title"),
        (json!({ "activity": "Reading", "minutes": 5, "characters": -1 }), "characters"),
        (json!({ "activity": "Reading", "minutes": 5, "source_key": "" }), "source_key"),
        (json!({ "activity": "Reading", "minutes": 5, "minuts": 6 }), "minuts"),
    ] {
        let (status, json) = site.post("/entries", body.clone()).await;
        assert_eq!((status, &json["field"]), (400, &json!(field)), "{body}: {json}");
    }
    assert_eq!(
        site.post("/entries", json!({ "activity": "Reading", "minutes": 0 })).await.1["error"],
        "“minutes” is 0. Send a whole number from 1 to 1440."
    );
    for body in ["{", "[]", "minutes=5"] {
        let request = site.request(Method::POST, "/entries").body(Body::from(body)).unwrap();
        let (status, _, json) = site.ask(request).await;
        assert_eq!(status, 400, "{body}: {json}");
    }
    assert_eq!(site.number("SELECT count(*) FROM entries").await, 0);
    // A clock that is a little fast is fine.
    let (status, _) = site
        .post("/entries", json!({ "activity": "Reading", "end": "2026-12-18T20:04:00Z", "minutes": 5 }))
        .await;
    assert_eq!(status, 201);
}

#[tokio::test]
async fn an_entry_can_be_changed_deleted_and_brought_back() {
    let site = Site::new();
    let id = site.add("Reading", "2026-12-18T09:00:00Z", "2026-12-18T10:00:00Z").await;
    let path = format!("/entries/{id}");
    let change = async |body: Value| site.call(Method::PATCH, &path, body).await;

    let (status, entry) = change(json!({ "title": "こころ", "activity": "Study", "characters": 400 })).await;
    assert_eq!(status, 200, "{entry}");
    assert_eq!(
        (&entry["title"], &entry["activity"], &entry["characters"], &entry["edited"], &entry["seconds"]),
        (&json!("こころ"), &json!("Study"), &json!(400), &json!(true), &json!(3600))
    );
    for (body, start, end) in [
        (json!({ "minutes": 30 }), "09:00", "09:30"),
        (json!({ "start": "2026-12-18T08:50:00Z" }), "08:50", "09:30"),
        (json!({ "end": "2026-12-18T09:20:00Z" }), "08:50", "09:20"),
        (json!({ "end": "2026-12-18T11:00:00Z", "minutes": 20 }), "10:40", "11:00"),
        (json!({ "start": "2026-12-18T10:00:00Z", "minutes": 5 }), "10:00", "10:05"),
    ] {
        let (status, entry) = change(body.clone()).await;
        assert_eq!(status, 200, "{body}: {entry}");
        let time = |field: &str| entry[field].as_str().unwrap()[11..16].to_owned();
        assert_eq!((time("start").as_str(), time("end").as_str()), (start, end), "{body}");
    }
    assert_eq!(site.get("/today").await["seconds"], 300);
    assert_eq!(change(json!({ "start": "2026-12-18T12:00:00Z" })).await.1["field"], "start");
    assert_eq!(change(json!({ "source": "gsm" })).await.1["field"], "source");
    assert_eq!(change(json!({})).await.0, 400);

    // Deleting twice is the same as once.
    for _ in 0..2 {
        let (status, entry) = site.call(Method::DELETE, &path, Value::Null).await;
        assert_eq!((status, &entry["deleted"]), (200, &json!(true)));
    }
    assert_eq!(site.get("/today").await["entries"], json!([]));
    assert_eq!(change(json!({ "minutes": 5 })).await.0, 409);
    let (status, entry) = site.post(&format!("{path}/restore"), Value::Null).await;
    assert_eq!((status, &entry["deleted"]), (200, &json!(false)));
    assert_eq!(site.get("/today").await["seconds"], 300);

    for (method, path) in
        [(Method::PATCH, "/entries/x"), (Method::DELETE, "/entries/x"), (Method::POST, "/entries/x/restore")]
    {
        assert_eq!(site.call(method, path, Value::Null).await.0, 404, "{path}");
    }
}

#[tokio::test]
async fn renaming_an_entry_keeps_the_time_its_source_counted() {
    let site = Site::new();
    site.add_from(Source::Gsm, "2026-12-18T10:00:00Z", "2026-12-18T11:00:00Z", 2700.0, 9800).await;
    let id = site.get("/today").await["entries"][0]["id"].as_str().unwrap().to_owned();
    let (_, entry) = site.call(Method::PATCH, &format!("/entries/{id}"), json!({ "title": "Kanon" })).await;
    assert_eq!((&entry["seconds"], &entry["source"]), (&json!(2700), &json!("gsm")));
}

#[tokio::test]
async fn one_timer_runs_at_a_time_and_counts_as_it_goes() {
    let site = Site::new();
    assert_eq!(site.post("/timer/stop", Value::Null).await.0, 409);
    assert_eq!(site.post("/timer/start", json!({})).await.1["field"], "activity");
    let (status, timer) =
        site.post("/timer/start", json!({ "activity": "Listening", "title": "Podcast" })).await;
    assert_eq!((status, &timer["end"], &timer["seconds"]), (201, &Value::Null, &json!(0)));
    let path = format!("/entries/{}", timer["id"].as_str().unwrap());
    let (status, json) = site.post("/timer/start", json!({ "activity": "Reading" })).await;
    assert_eq!(status, 409);
    assert!(json["error"].as_str().unwrap().contains("Stop it first"), "{json}");

    site.set_time("2026-12-18T20:10:00Z");
    let today = site.get("/today").await;
    assert_eq!((&today["seconds"], &today["timer"]["seconds"]), (&json!(600), &json!(600)));
    assert_eq!(today["entries"][0]["end"], Value::Null);
    // They had started five minutes earlier.
    assert_eq!(site.call(Method::PATCH, &path, json!({ "minutes": 5 })).await.0, 409);
    assert_eq!(site.call(Method::PATCH, &path, json!({ "start": "2026-12-18T21:00:00Z" })).await.0, 400);
    let (status, _) = site.call(Method::PATCH, &path, json!({ "start": "2026-12-18T19:55:00Z" })).await;
    assert_eq!(status, 200);

    // Deleted by mistake, but another one has started since.
    site.call(Method::DELETE, &path, Value::Null).await;
    assert_eq!(site.get("/today").await["timer"], Value::Null);
    let (_, other) = site.post("/timer/start", json!({ "activity": "Reading" })).await;
    assert_eq!(site.post(&format!("{path}/restore"), Value::Null).await.0, 409);
    site.call(Method::DELETE, &format!("/entries/{}", other["id"].as_str().unwrap()), Value::Null).await;
    assert_eq!(site.post(&format!("{path}/restore"), Value::Null).await.0, 200);

    assert_eq!(site.post("/timer/stop", json!({ "minutes": 5 })).await.1["field"], "minutes");
    let (status, entry) = site.post("/timer/stop", Value::Null).await;
    assert_eq!((status, &entry["seconds"], &entry["source"]), (200, &json!(900), &json!("timer")));
    assert_eq!(site.get("/today").await["timer"], Value::Null);
}

#[tokio::test]
async fn sources_without_a_reader_say_so_and_leave_no_run() {
    let mut site = Site::new();
    // As it was before there were any.
    site.app.readers = |_| None;
    for source in ["telly", "lfg", "gsm", "bsm", "gromit", "tidepool"] {
        let (status, json) = site.post(&format!("/ingest/{source}"), json!({ "rows": [] })).await;
        assert_eq!(status, 501, "{source}: {json}");
        assert!(json["error"].as_str().unwrap().contains(source), "{json}");
    }
    let (status, json) = site.post("/ingest/netflix", json!({ "rows": [] })).await;
    assert_eq!(status, 404);
    assert!(json["error"].as_str().unwrap().contains("telly"), "{json}");
    let status = site.get("/ingest/status").await;
    let expected: Vec<_> = ["anki", "gsm", "telly", "lfg", "gromit", "tidepool", "bsm"]
        .map(|source| {
            // Nobody has said where Anki's collection is, and that is what to do next.
            let detail = (source == "anki").then_some(
                "Not connected yet. Set MICHI_ANKI_DIR on the server to the folder with Anki’s collection, \
                 then start Michi again.",
            );
            json!({ "source": source, "status": "never", "checked_at": null, "detail": detail, "last_run": null })
        })
        .to_vec();
    assert_eq!(status["sources"], json!(expected));
}

/// A reader for what all of them share: rows of {id, minutes}, as JSON or in
/// a table.
fn little_reader(source: IngestSource) -> Option<Reader> {
    fn read(conn: &Connection, batch: &Batch) -> Result<Report, Error> {
        let mut report = Report::default();
        let rows: Vec<(i64, i64)> = match &batch.payload {
            Payload::Nothing => return Err(Error::field("rows", "Nothing was sent. Send rows.")),
            Payload::Rows(rows) => rows
                .iter()
                .map(|row| (row["id"].as_i64().unwrap(), row["minutes"].as_i64().unwrap()))
                .collect(),
            Payload::File(path) => Connection::open(path)?
                .prepare("SELECT id, minutes FROM watched")?
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
                .collect::<rusqlite::Result<_>>()?,
            Payload::Copy(_) => unreachable!("only Anki is copied"),
        };
        let activity_id = db::activities(conn)?[3].id.clone();
        for (id, minutes) in rows {
            if minutes < 0 {
                report.problems.push(format!("Row {id} lasts less than no time. It was left out."));
                continue;
            }
            let start = at("2026-12-18T09:00:00.000123456Z") + chrono::Duration::hours(id);
            let entry = Entry {
                activity_id: activity_id.clone(),
                start_at: start,
                end_at: Some(start + chrono::Duration::minutes(minutes)),
                seconds: Some(minutes as f64 * 60.0),
                device_id: batch.device_id.clone(),
                source_key: Some(format!("telly:episode:{id}")),
                updated_at: batch.now,
                ..entry_of(Source::Telly, FRIDAY, FRIDAY, 0.0, 0)
            };
            report.put(conn, &entry)?;
        }
        Ok(report)
    }
    (source == IngestSource::Telly).then_some(read as Reader)
}

#[tokio::test]
async fn reading_a_source_twice_adds_nothing_and_leaves_their_changes_alone() {
    let mut site = Site::new();
    site.app.readers = little_reader;
    let send = async |rows: Value| site.post("/ingest/telly", json!({ "rows": rows })).await;
    let rows = json!([{ "id": 1, "minutes": 24 }, { "id": 2, "minutes": 24 }, { "id": 3, "minutes": 24 }]);
    assert_eq!(
        send(rows.clone()).await,
        (200, json!({ "added": 3, "updated": 0, "skipped": 0, "problems": [], "note": null }))
    );
    assert_eq!(
        send(rows).await.1,
        json!({ "added": 0, "updated": 0, "skipped": 3, "problems": [], "note": null })
    );

    // One they renamed, one they deleted, and all three changed at the source.
    let ids: Vec<_> = site.get("/today").await["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| format!("/entries/{}", entry["id"].as_str().unwrap()))
        .collect();
    site.call(Method::PATCH, &ids[0], json!({ "title": "K-On!" })).await;
    site.call(Method::DELETE, &ids[1], Value::Null).await;
    let rows = json!([
        { "id": 1, "minutes": 30 }, { "id": 2, "minutes": 30 }, { "id": 3, "minutes": 30 }, { "id": 4, "minutes": -1 },
    ]);
    let (_, json) = send(rows).await;
    assert_eq!((&json["added"], &json["updated"], &json["skipped"]), (&json!(0), &json!(1), &json!(2)));
    assert_eq!(json["problems"], json!(["Row 4 lasts less than no time. It was left out."]));
    let today = site.get("/today").await;
    let kept: Vec<_> = today["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| (e["title"].clone(), e["seconds"].clone()))
        .collect();
    assert_eq!(kept, [(json!("K-On!"), json!(1440)), (json!("Summer Pockets"), json!(1800))]);

    let status = site.get("/ingest/status").await;
    let telly = &status["sources"][2];
    assert_eq!((&telly["source"], &telly["status"]), (&json!("telly"), &json!("ok")));
    assert_eq!((&telly["last_run"]["updated"], &telly["last_run"]["ok"]), (&json!(1), &json!(true)));
    assert_eq!(site.number("SELECT count(*) FROM ingest_runs").await, 3);
}

fn multipart(name: &str, file: &[u8]) -> (String, Vec<u8>) {
    let head = format!(
        "--XX\r\nContent-Disposition: form-data; name=\"note\"\r\n\r\nhello\r\n\
         --XX\r\nContent-Disposition: form-data; name=\"{name}\"; filename=\"a.sqlite\"\r\n\r\n"
    );
    ("multipart/form-data; boundary=XX".into(), [head.as_bytes(), file, b"\r\n--XX--\r\n"].concat())
}

#[tokio::test]
async fn a_source_can_be_sent_as_its_file() {
    let mut site = Site::new();
    site.app.readers = little_reader;
    let upload = async |name: &str, file: &[u8]| {
        let (kind, body) = multipart(name, file);
        let request = site.request(Method::POST, "/ingest/telly").header(header::CONTENT_TYPE, kind);
        let (status, _, json) = site.ask(request.body(Body::from(body)).unwrap()).await;
        (status, json)
    };
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("telly.sqlite");
    Connection::open(&path)
        .unwrap()
        .execute_batch("CREATE TABLE watched (id, minutes); INSERT INTO watched VALUES (1, 24), (2, 24)")
        .unwrap();
    let file = std::fs::read(&path).unwrap();
    assert_eq!(
        upload("file", &file).await,
        (200, json!({ "added": 2, "updated": 0, "skipped": 0, "problems": [], "note": null }))
    );
    assert_eq!(upload("file", &file).await.1["skipped"], 2);

    // Nothing here is a run: the reader never saw it.
    for (name, file) in [("data", file.as_slice()), ("file", b"hello"), ("file", b"")] {
        let (status, json) = upload(name, file).await;
        assert_eq!((status, &json["field"]), (400, &json!("file")), "{json}");
    }
    let mut large = b"SQLite format 3\0".to_vec();
    large.resize((50 << 20) + 1, 0);
    assert_eq!(upload("file", &large).await.0, 413);
    large.resize(51 << 20, 0);
    assert_eq!(upload("file", &large).await.0, 413);
    assert_eq!(site.number("SELECT count(*) FROM ingest_runs").await, 2);
}

#[tokio::test]
async fn a_run_that_fails_leaves_a_note_and_nothing_else() {
    let mut site = Site::new();
    site.app.readers = little_reader;
    let (status, json) = site.post("/ingest/telly", Value::Null).await;
    assert_eq!((status, &json["error"]), (400, &json!("Nothing was sent. Send rows.")));
    let telly = site.get("/ingest/status").await["sources"][2].clone();
    assert_eq!((&telly["status"], &telly["last_run"]["ok"]), (&json!("error"), &json!(false)));
    assert_eq!(telly["last_run"]["error"], "Nothing was sent. Send rows.");

    // The first row went in before the second one broke.
    site.sql("CREATE TRIGGER broken BEFORE INSERT ON entries WHEN new.source_key LIKE '%:2' BEGIN SELECT raise(FAIL, 'secret'); END").await;
    let rows = json!({ "rows": [{ "id": 1, "minutes": 24 }, { "id": 2, "minutes": 24 }] });
    let (status, json) = site.post("/ingest/telly", rows).await;
    assert_eq!(status, 500);
    assert!(!json.to_string().contains("secret"), "{json}");
    assert_eq!(site.number("SELECT count(*) FROM entries").await, 0);

    assert_eq!(site.post("/ingest/telly", json!({ "rows": 5 })).await.1["field"], "rows");
    assert_eq!(site.post("/ingest/telly", json!({ "row": [] })).await.1["field"], "row");
}

#[tokio::test]
async fn learnfromgames_desktop_rows_add_a_session_and_its_cards() {
    let site = Site::new();
    let rows = json!([
        { "id": "b1", "timestamp": 1797609600, "line_text": "夏の海は、とても青いね。", "game_id": "q", "game_name": "Quest" },
        { "id": "b2", "timestamp": 1797609605, "line_text": "夏の海は、とても青いね。", "game_id": "q", "game_name": "Quest", "note_ids": "[\"501\"]" },
        { "table": "cards", "id": 1, "line_id": "b2", "state": "added", "created_at": 1797609608000_i64 }
    ]);
    let (status, json) = site.post("/ingest/bsm", json!({ "rows": rows })).await;
    assert_eq!((status, &json["added"]), (200, &json!(1)), "{json}");
    let day = site.get("/days/2026-12-18").await;
    let entry = &day["entries"][0];
    assert_eq!(
        (
            &entry["activity"],
            &entry["title"],
            &entry["seconds"],
            &entry["characters"],
            &entry["lines"],
            &entry["cards_mined"]
        ),
        (&json!("Visual novels"), &json!("Quest"), &json!(5), &json!(20), &json!(2), &json!(1))
    );
    let status = site.get("/ingest/status").await;
    let bsm = status["sources"].as_array().unwrap().iter().find(|row| row["source"] == "bsm").unwrap();
    assert_eq!((&bsm["status"], &bsm["last_run"]["added"]), (&json!("ok"), &json!(1)));
}

#[tokio::test]
async fn a_body_over_a_megabyte_is_refused() {
    let mut site = Site::new();
    site.app.readers = little_reader;
    for path in ["/entries", "/ingest/telly"] {
        let (status, json) = site.post(path, json!({ "title": "x".repeat(1 << 20) })).await;
        assert_eq!(status, 413, "{path}");
        assert!(json["error"].as_str().unwrap().contains("1 MB"), "{json}");
        let (status, _) = site.post(path, json!({ "title": "x".repeat((1 << 20) - 100) })).await;
        assert_eq!(status, 400, "{path}");
    }
}

/// The keys of milestones in an answer.
fn keys(milestones: &Value) -> Vec<&str> {
    milestones.as_array().unwrap().iter().map(|milestone| milestone["key"].as_str().unwrap()).collect()
}

/// A goal of an hour since the 12th, and reading on these days of December.
async fn with_days(days: std::ops::RangeInclusive<u32>) -> Site {
    let site = Site::new();
    site.set_time("2026-12-12T09:00:00Z");
    site.set_goal(json!({ "kind": "daily_minutes", "target": 60 })).await;
    site.set_time(FRIDAY);
    for day in days {
        let time = |hour| format!("2026-12-{day}T{hour}:00:00Z");
        site.add("Reading", &time("10"), &time("11")).await;
    }
    site
}

#[tokio::test]
async fn a_milestone_is_reached_once_and_is_new_until_a_page_has_shown_it() {
    let site = with_days(12..=17).await;
    let new = async |path| site.get(path).await["milestones_new"].clone();
    assert_eq!(keys(&new("/today").await), ["day_at_goal", "streak:3"]);

    let id = site.add("Reading", "2026-12-18T10:00:00Z", "2026-12-18T11:30:00Z").await;
    let today = new("/today").await;
    assert_eq!(keys(&today), ["day_at_goal", "streak:3", "streak:7"]);
    assert_eq!(
        today[2],
        json!({
            "key": "streak:7", "name": "7 days in a row", "day": "2026-12-18",
            "reached_at": "2026-12-18T11:00:00+00:00",
        })
    );
    // Asking doesn't make it old, and it is there only once.
    assert_eq!(new("/goals").await, today);
    assert_eq!(site.number("SELECT count(*) FROM milestones").await, 3);

    let seen = async |body: Value| site.post("/milestones/seen", body).await;
    for keys in [json!(["streak:7", "streak:14"]), json!([7]), json!("streak:7"), Value::Null] {
        let (status, json) = seen(json!({ "keys": keys })).await;
        assert_eq!((status, &json["field"]), (400, &json!("keys")), "{keys}: {json}");
    }
    assert_eq!(new("/today").await, today);
    let (status, json) = seen(json!({ "keys": ["streak:7", "streak:3"] })).await;
    assert_eq!(status, 200, "{json}");
    assert_eq!(json["reached"][0]["key"], "streak:7");
    assert_eq!((&json["reached"][0]["new"], &json["reached"][2]["new"]), (&json!(false), &json!(true)));
    assert_eq!(
        json["next"][0],
        json!({ "key": "streak:14", "name": "14 days in a row", "target": 14, "done": 7, "left": 7 })
    );
    assert_eq!(keys(&new("/today").await), ["day_at_goal"]);

    // The day is gone, and so is its streak. The milestone stays, and doing it
    // again doesn't bring it a second time.
    site.call(Method::DELETE, &format!("/entries/{id}"), Value::Null).await;
    assert_eq!(site.get("/today").await["streak"]["days"], 6);
    assert_eq!(keys(&site.get("/milestones").await["reached"]), ["streak:7", "streak:3", "day_at_goal"]);
    site.set_time("2026-12-18T23:00:00Z");
    site.add("Reading", "2026-12-18T21:00:00Z", "2026-12-18T22:30:00Z").await;
    assert_eq!(keys(&new("/today").await), ["day_at_goal"]);
    let reached = site.get("/milestones").await["reached"][0].clone();
    assert_eq!(reached["reached_at"], "2026-12-18T11:00:00+00:00");
}

#[tokio::test]
async fn a_running_timer_brings_no_milestone_until_it_is_stopped() {
    let site = with_days(16..=17).await;
    site.get("/today").await;
    site.set_time("2026-12-18T10:00:00Z");
    site.post("/timer/start", json!({ "activity": "Reading" })).await;
    site.set_time("2026-12-18T11:30:00Z");
    let today = site.get("/today").await;
    assert_eq!((&today["streak"]["days"], &today["goal"]["reached"]), (&json!(3), &json!(true)));
    assert_eq!(keys(&today["milestones_new"]), ["day_at_goal"]);
    site.post("/timer/stop", Value::Null).await;
    let today = site.get("/today").await;
    assert_eq!(keys(&today["milestones_new"]), ["day_at_goal", "streak:3"]);
    assert_eq!(today["milestones_new"][1]["reached_at"], "2026-12-18T11:00:00+00:00");
}

#[tokio::test]
async fn imported_history_dates_milestones_but_they_are_no_news() {
    let site = Site::new();
    site.add_from(Source::Gsm, "2026-12-17T08:00:00Z", "2026-12-17T20:00:00Z", 43_200.0, 120_000).await;
    let today = site.get("/today").await;
    assert_eq!(keys(&today["milestones_new"]), ["hours:10", "characters:100000"]);

    // Older reading arrives, with ten hours of its own: the date moves back.
    site.add_from(Source::Gsm, "2024-05-01T08:00:00Z", "2024-05-01T20:00:00Z", 43_200.0, 9_000).await;
    site.add_from(Source::Gsm, "2024-05-03T08:00:00Z", "2024-05-03T20:00:00Z", 43_200.0, 500_000).await;
    let milestones = site.get("/milestones").await["reached"].clone();
    assert_eq!(keys(&milestones), ["characters:500000", "characters:100000", "hours:10"]);
    assert_eq!((&milestones[2]["day"], &milestones[1]["day"]), (&json!("2024-05-01"), &json!("2024-05-03")));
    assert_eq!(milestones[2]["reached_at"], "2024-05-01T19:00:00+01:00");
    // What was new stays new. What was found two years late isn't.
    let new: Vec<_> = milestones.as_array().unwrap().iter().map(|milestone| &milestone["new"]).collect();
    assert_eq!(new, [false, true, true]);
}

#[tokio::test]
async fn the_rows_of_a_series_add_up_to_the_stretch_they_cover() {
    let site = Site::new();
    // A Sunday, the Monday after, and today.
    site.add("Reading", "2026-12-13T10:00:00Z", "2026-12-13T11:00:00Z").await;
    site.add("Anki", "2026-12-14T10:00:00Z", "2026-12-14T10:30:00Z").await;
    site.add("Reading", "2026-12-18T10:00:00Z", "2026-12-18T10:20:00Z").await;
    site.app
        .run(|conn, _| {
            Ok(conn.execute_batch(
                "INSERT INTO anki_days VALUES ('2026-12-13', 60, 50, 400, 0.9, 5, 700, '');
                 INSERT INTO anki_days VALUES ('2026-12-14', 60, 40, 400, 0.9, 5, 710, '');",
            )?)
        })
        .await
        .unwrap();

    let week = site.get("/stats/series?by=week&from=2026-12-12&to=2026-12-20").await;
    let rows = week["rows"].as_array().unwrap();
    let of = |key: &str| rows.iter().map(|row| row[key].clone()).collect::<Vec<_>>();
    assert_eq!(of("from"), ["2026-12-12", "2026-12-14"]);
    assert_eq!(of("to"), ["2026-12-13", "2026-12-20"]);
    assert_eq!(of("seconds"), [3600, 3000]);
    assert_eq!(of("cards"), [50, 40]);
    assert_eq!(of("known_cards"), [700, 710]);
    assert_eq!(rows[1]["activities"][0]["name"], "Anki");

    let days = site.get("/stats/series?by=day&from=2026-12-12&to=2026-12-20").await;
    let known: Vec<_> = days["rows"].as_array().unwrap().iter().map(|row| &row["known_cards"]).collect();
    // Unknown before the first review, then kept, and unknown again tomorrow.
    let (no, yes) = (Value::Null, json!(710));
    assert_eq!(known, [&no, &json!(700), &yes, &yes, &yes, &yes, &yes, &no, &no]);

    // Without days, everything there is.
    let all = site.get("/stats/series").await;
    assert_eq!((&all["from"], &all["to"]), (&json!("2026-12-13"), &json!("2026-12-18")));

    for (path, field) in [
        ("/stats/series?by=hour", "by"),
        ("/stats/series?from=2026-12-18&to=2026-12-17", "to"),
        ("/stats/series?from=2020-01-01&to=2026-12-17", "from"),
    ] {
        let (status, json) = site.call(Method::GET, path, Value::Null).await;
        assert_eq!((status, &json["field"]), (400, &json!(field)), "{path}: {json}");
    }
}

#[tokio::test]
async fn a_series_can_say_what_the_time_went_into() {
    let site = Site::new();
    for (title, start, end) in [
        ("こころ", "2026-12-16T10:00:00Z", "2026-12-16T11:00:00Z"),
        ("Summer Pockets", "2026-12-16T12:00:00Z", "2026-12-16T12:30:00Z"),
        ("Summer Pockets", "2026-12-18T10:00:00Z", "2026-12-18T12:00:00Z"),
        ("", "2026-12-18T13:00:00Z", "2026-12-18T13:10:00Z"),
        // Outside of what is asked for.
        ("吾輩は猫である", "2026-12-10T10:00:00Z", "2026-12-10T19:00:00Z"),
    ] {
        site.post("/entries", json!({ "activity": "Reading", "title": title, "start": start, "end": end }))
            .await;
    }
    let path = "/stats/series?by=day&from=2026-12-16&to=2026-12-18";
    let all = site.get(&format!("{path}&titles=10")).await;
    let names = |answer: &Value| -> Vec<Value> {
        answer["titles"].as_array().unwrap().iter().map(|title| title["title"].clone()).collect()
    };
    assert_eq!(names(&all), ["Summer Pockets", "こころ"]);
    assert_eq!((&all["titles"][0]["seconds"], &all["titles_in_all"]), (&json!(9000), &json!(2)));
    let rows: Vec<_> = all["rows"].as_array().unwrap().iter().map(|row| row["titles"].clone()).collect();
    assert_eq!(rows, [json!([1800, 3600]), json!([0, 0]), json!([7200, 0])]);
    // Time without a title is in the row, and in no title.
    assert_eq!(all["rows"][2]["seconds"], 7800);

    let one = site.get(&format!("{path}&titles=1")).await;
    assert_eq!((names(&one), &one["titles_in_all"]), (vec![json!("Summer Pockets")], &json!(2)));
    assert_eq!(one["rows"][0]["titles"], json!([1800]));

    let without = site.get(path).await;
    assert_eq!((without.get("titles"), without["rows"][0].get("titles")), (None, None));
    for wrong in ["0", "51", "-1", "all"] {
        let (status, json) = site.call(Method::GET, &format!("{path}&titles={wrong}"), Value::Null).await;
        assert_eq!((status, &json["field"]), (400, &json!("titles")), "{wrong}: {json}");
    }
}

#[tokio::test]
async fn only_days_that_had_a_goal_can_be_at_goal() {
    let site = Site::new();
    for day in ["15", "17", "18"] {
        site.add("Reading", &format!("2026-12-{day}T10:00:00Z"), &format!("2026-12-{day}T10:30:00Z")).await;
    }
    let none = site.get("/stats/summary?from=2026-12-14&to=2026-12-18").await;
    assert_eq!(none["days_at_goal"], 3, "a minute is enough for a streak");
    assert_eq!(none["goal_days"], json!({ "set": 0, "reached": 0 }));
    assert_eq!(site.get("/today").await["streak"]["goal_days_last_30"], json!({ "set": 0, "reached": 0 }));

    // From today on there is one. The days before stay without.
    site.call(Method::PUT, "/goals", json!({ "goals": [{ "kind": "daily_minutes", "target": 20 }] })).await;
    let some = site.get("/stats/summary?range=week").await;
    assert_eq!(some["goal_days"], json!({ "set": 1, "reached": 1 }));
}

#[tokio::test]
async fn speeds_are_in_the_stats_and_in_a_day_but_not_in_today() {
    let site = Site::new();
    let empty = site.get("/stats/speed").await;
    assert_eq!((&empty["kinds"], &empty["to"]), (&json!([]), &json!("2026-12-18")));
    assert_eq!(site.get("/days/2026-12-18").await["speed"], json!([]));

    // An hour at 9,000, and 20 minutes at 12,000 a week before.
    site.add_from(Source::Gsm, "2026-12-18T10:00:00Z", "2026-12-18T11:30:00Z", 3600.0, 9000).await;
    site.add_from(Source::Gsm, "2026-12-11T10:00:00Z", "2026-12-11T10:20:00Z", 1200.0, 4000).await;
    let day = site.get("/days/2026-12-18").await;
    assert_eq!(day["entries"][0]["speed"], 9000);
    assert_eq!(
        (&day["speed"][0]["activity"], &day["speed"][0]["speed"]),
        (&json!("Visual novels"), &json!(9000))
    );
    assert_eq!(day["speed"].as_array().unwrap().len(), 1);
    let today = site.get("/today").await;
    assert!(today.get("speed").is_none() && today["entries"][0].get("speed").is_none());

    let answer = site.get("/stats/speed?by=week&from=2026-12-07&to=2026-12-27").await;
    assert_eq!((&answer["by"], &answer["trend_days"]), (&json!("week"), &json!(91)));
    let kind = &answer["kinds"][0];
    assert_eq!(
        (&kind["seconds"], &kind["characters"], &kind["speed"]),
        (&json!(4800), &json!(13_000), &json!(9750))
    );
    assert_eq!((&kind["faster"], &kind["hours"]), (&Value::Null, &json!([])));
    let of =
        |key: &str| kind["rows"].as_array().unwrap().iter().map(|row| row[key].clone()).collect::<Vec<_>>();
    // 20 minutes are too few for a week, and next week hasn't come.
    assert_eq!(of("seconds"), [1200, 3600, 0]);
    assert_eq!(of("speed"), [Value::Null, json!(9000), Value::Null]);
    assert_eq!(of("trend"), [Value::Null, json!(9750), Value::Null]);
    assert_eq!(kind["titles"][0]["title"], "Summer Pockets");
    // For days, ten minutes are enough.
    let days = site.get("/stats/speed?from=2026-12-11&to=2026-12-11").await;
    assert_eq!(days["kinds"][0]["rows"][0]["speed"], 12_000);
    // A time without any reading has no kinds.
    assert_eq!(site.get("/stats/speed?from=2026-12-12&to=2026-12-13").await["kinds"], json!([]));

    for (path, field) in [
        ("/stats/speed?by=hour", "by"),
        ("/stats/speed?from=2026-12-18&to=2026-12-17", "to"),
        ("/stats/speed?from=2020-01-01&to=2026-12-17", "from"),
    ] {
        let (status, json) = site.call(Method::GET, path, Value::Null).await;
        assert_eq!((status, &json["field"]), (400, &json!(field)), "{path}: {json}");
    }
}

#[tokio::test]
async fn habits_have_each_day_of_a_year_and_say_nothing_from_too_little() {
    let site = Site::new();
    let empty = site.get("/stats/habits?year=2026").await;
    assert_eq!((&empty["from"], &empty["to"]), (&json!("2026-12-18"), &json!("2026-12-18")));
    assert_eq!(empty["when"], Value::Null);
    assert!(empty["bests"].as_object().unwrap().values().all(Value::is_null), "{empty}");
    let year = &empty["year"];
    assert_eq!((&year["first_year"], &year["last_year"]), (&json!(2026), &json!(2026)));
    assert_eq!(year["steps"], json!({ "seconds": null, "characters": null, "cards": null }));
    let days = year["days"].as_array().unwrap();
    assert_eq!((days.len(), &days[351]["day"]), (352, &json!("2026-12-18")), "up to today");

    // Seven days, and the fifth is the longest.
    for day in 1..=7 {
        let minutes = if day == 5 { 50 } else { 20 + day };
        let end = format!("2026-12-{day:02}T10:{minutes}:00Z");
        site.add_from(Source::Gsm, &format!("2026-12-{day:02}T10:00:00Z"), &end, 1200.0, 1000 * day).await;
    }
    site.call(Method::PUT, "/goals", json!({ "goals": [{ "kind": "daily_minutes", "target": 5 }] })).await;
    site.add("Reading", "2026-12-18T10:00:00Z", "2026-12-18T11:00:00Z").await;
    let some = site.get("/stats/habits?year=2026&from=2026-01-01&to=2026-12-31").await;
    let bests = &some["bests"];
    let of = |best: &str, key: &str| bests[best][key].clone();
    assert_eq!((of("time", "day"), of("time", "seconds")), (json!("2026-12-18"), json!(3600)));
    assert_eq!((of("characters", "day"), of("characters", "characters")), (json!("2026-12-07"), json!(7000)));
    assert_eq!((of("session", "day"), of("session", "counted")), (json!("2026-12-18"), json!(3600)));
    assert_eq!(of("session", "activity"), "Reading");
    assert_eq!((of("week", "from"), of("week", "to")), (json!("2026-11-30"), json!("2026-12-06")));
    // No cards, and too few months, and days for a habit.
    assert_eq!([&bests["cards"], &bests["month"], &some["when"]], [&Value::Null; 3]);
    let days = &some["year"]["days"];
    assert_eq!((&days[339]["day"], &days[339]["characters"]), (&json!("2026-12-06"), &json!(6000)));
    // A day before the goal had none to reach.
    assert_eq!((&days[339]["at_goal"], &days[351]["at_goal"]), (&json!([]), &json!(["seconds"])));

    assert!(site.get("/stats/habits").await.get("year").is_none(), "days only of a year that is asked for");
    assert_eq!(site.get("/stats/habits?year=2027").await["year"]["days"], json!([]));
    for (path, field) in [
        ("/stats/habits?year=last", "year"),
        ("/stats/habits?year=0", "year"),
        ("/stats/habits?from=2026-12-18&to=2026-12-17", "to"),
        ("/stats/habits?by=week", "by"),
    ] {
        let (status, json) = site.call(Method::GET, path, Value::Null).await;
        assert_eq!((status, &json["field"]), (400, &json!(field)), "{path}: {json}");
    }
}

#[tokio::test]
async fn the_hours_of_a_day_add_up_to_it() {
    let site = Site::new();
    // From before the day starts, over two full hours.
    site.add("Reading", "2026-12-17T03:30:00Z", "2026-12-17T05:15:00Z").await;
    site.add("Anki", "2026-12-17T05:30:00Z", "2026-12-17T05:40:00Z").await;
    let day = site.get("/days/2026-12-17").await;
    let hours: Vec<_> = day["hours"]
        .as_array()
        .unwrap()
        .iter()
        .map(|hour| {
            (hour["hour"].as_i64().unwrap(), hour["start"].as_str().unwrap(), hour["seconds"].as_i64())
        })
        .collect();
    assert_eq!(
        hours,
        [(0, "2026-12-17T04:00:00+00:00", Some(3600)), (1, "2026-12-17T05:00:00+00:00", Some(1500))]
    );
    assert_eq!(day["seconds"], 5100);
}

#[tokio::test]
async fn another_rollover_hour_moves_time_to_the_evening_before() {
    let site = Site::new();
    assert_eq!(
        site.get("/settings").await,
        json!({ "rollover_hour": 4, "time_zone": "Europe/London", "look_up": true, "explicit_covers": false, "keep_lines": false, "achievements": true })
    );
    site.add("Reading", "2026-12-17T04:30:00Z", "2026-12-17T05:00:00Z").await;
    assert_eq!(site.get("/days/2026-12-17").await["seconds"], 1800);

    let (status, json) = site.call(Method::PATCH, "/settings", json!({ "rollover_hour": 5 })).await;
    assert_eq!((status, &json["rollover_hour"]), (200, &json!(5)));
    assert_eq!(site.get("/days/2026-12-17").await["seconds"], 0);
    assert_eq!(site.get("/days/2026-12-16").await["seconds"], 1800);

    for (body, field) in [
        (json!({ "rollover_hour": 24 }), json!("rollover_hour")),
        (json!({ "rollover_hour": "4" }), json!("rollover_hour")),
        (json!({ "rollover_hour": 6, "look_up": "no" }), json!("look_up")),
        // Either of the two would do, so none is named.
        (json!({}), Value::Null),
    ] {
        let (status, json) = site.call(Method::PATCH, "/settings", body.clone()).await;
        assert_eq!((status, &json["field"]), (400, &field), "{body}: {json}");
    }
    assert_eq!(site.get("/settings").await["rollover_hour"], 5);
}

#[tokio::test]
async fn devices_are_listed_without_their_tokens_and_can_be_revoked() {
    let mut site = Site::new();
    let tablet = site.app.run(|conn, _| Ok(devices::add(conn, "Tablet")?)).await.unwrap();
    let all = site.get("/devices").await;
    let device = &all["devices"][1];
    assert_eq!((&device["name"], &device["last_seen_at"]), (&json!("Tablet"), &Value::Null));
    assert_eq!(device["read_only"], false);
    for secret in [&site.token, &tablet, &devices::token_hash(&tablet)] {
        assert!(!all.to_string().contains(secret.as_str()));
    }

    let path = format!("/devices/{}/revoke", device["id"].as_str().unwrap());
    let (status, first) = site.post(&path, Value::Null).await;
    assert_eq!((status, &first["revoked_at"]), (200, &json!("2026-12-18T20:00:00+00:00")));
    // Again changes nothing, not even the time.
    site.set_time("2026-12-18T21:00:00Z");
    assert_eq!(site.post(&path, Value::Null).await, (200, first));
    assert_eq!(site.post("/devices/x/revoke", Value::Null).await.0, 404);

    site.get("/today").await;
    site.token = tablet;
    assert_eq!(site.call(Method::GET, "/today", Value::Null).await.0, 401);
}

#[tokio::test]
async fn a_deck_can_be_left_out_and_counted_again() {
    let site = Site::new();
    assert_eq!(site.get("/anki/decks").await, json!({ "decks": [] }));
    site.app
        .run(|conn, _| Ok(conn.execute("INSERT INTO anki_decks VALUES (7, '歴史', 12)", [])?))
        .await
        .unwrap();
    for counts in [false, true] {
        let deck = json!({ "id": 7, "name": "歴史", "cards": 12, "counts": counts });
        let answer = site.call(Method::PATCH, "/anki/decks/7", json!({ "counts": counts })).await;
        assert_eq!(answer, (200, deck.clone()));
        assert_eq!(site.get("/anki/decks").await["decks"][0], deck);
    }
    assert_eq!(site.call(Method::PATCH, "/anki/decks/8", json!({ "counts": false })).await.0, 404);
    assert_eq!(site.call(Method::PATCH, "/anki/decks/x", json!({ "counts": false })).await.0, 404);
    assert_eq!(site.call(Method::PATCH, "/anki/decks/7", json!({})).await.0, 400);
}

#[tokio::test]
async fn a_goal_with_an_end_is_added_changed_and_taken_away() {
    let site = Site::new();
    let send = json!({ "kind": "characters", "target": 100_000, "to": "2026-12-27" });
    let (status, plan) = site.post("/plans", send).await;
    assert_eq!((status, &plan["from"], &plan["a_day"]), (201, &json!("2026-12-18"), &json!(10_000)));
    assert_eq!(plan["text"], "10,000 characters a day gets there by 27 December.");
    let path = format!("/plans/{}", plan["id"].as_str().unwrap());
    let listed = site.get("/goals").await;
    assert_eq!(listed["plans"], json!([plan]));

    let (status, changed) =
        site.call(Method::PATCH, &path, json!({ "target": 50_000, "to": "2026-12-22" })).await;
    assert_eq!((status, &changed["a_day"], &changed["days_left"]), (200, &json!(10_000), &json!(5)));

    // After its end only a later one brings it back.
    site.set_time("2026-12-23T20:00:00Z");
    let over = site.get("/goals").await["plans"][0].clone();
    assert_eq!(
        (&over["state"], &over["text"]),
        (&json!("ended"), &json!("0 of 50,000 characters by 22 December."))
    );
    let (_, open) = site.call(Method::PATCH, &path, json!({ "to": "2026-12-31" })).await;
    assert_eq!((&open["state"], &open["days_left"]), (&json!("open"), &json!(9)));

    let (status, gone) = site.call(Method::DELETE, &path, Value::Null).await;
    assert_eq!((status, gone), (200, open));
    assert_eq!(site.get("/goals").await["plans"], json!([]));
    for method in [Method::PATCH, Method::DELETE] {
        assert_eq!(site.call(method, &path, json!({ "to": "2026-12-31" })).await.0, 404);
    }
}

#[tokio::test]
async fn a_plan_that_makes_no_sense_is_refused_with_what_to_send() {
    let site = Site::new();
    let refused = [
        (json!({ "target": 5, "to": "2027-01-01" }), "kind"),
        (json!({ "kind": "hours", "target": 5, "to": "2027-01-01" }), "kind"),
        (json!({ "kind": "cards", "to": "2027-01-01" }), "target"),
        (json!({ "kind": "cards", "target": 0, "to": "2027-01-01" }), "target"),
        (json!({ "kind": "cards", "target": 5 }), "to"),
        (json!({ "kind": "cards", "target": 5, "to": "2026-12-17" }), "to"),
        (json!({ "kind": "cards", "target": 5, "from": "2027-02-01", "to": "2027-01-01" }), "to"),
        (json!({ "kind": "cards", "target": 5, "activity": "anki", "to": "2027-01-01" }), "activity"),
        (json!({ "kind": "cards", "target": 5, "title_id": "x", "to": "2027-01-01" }), "title_id"),
        (json!({ "kind": "title", "to": "2027-01-01" }), "title_id"),
        (json!({ "kind": "title", "title_id": "nothing", "to": "2027-01-01" }), "title_id"),
        (json!({ "kind": "title", "title_id": "x", "target": 5, "to": "2027-01-01" }), "target"),
        (json!({ "kind": "title", "title_id": "x", "from": "2026-12-01", "to": "2027-01-01" }), "from"),
        (json!({ "kind": "title", "title": "AIR", "to": "2027-01-01" }), "activity"),
        (json!({ "kind": "title", "title": "AIR", "activity": "anki", "to": "2027-01-01" }), "activity"),
        (json!({ "kind": "title", "title": "AIR", "title_id": "x", "to": "2027-01-01" }), "title"),
        (
            json!({ "kind": "title", "title": "AIR", "activity": "reading", "unit": "pages", "to": "2027-01-01" }),
            "unit",
        ),
        (
            json!({ "kind": "title", "title": "AIR", "activity": "watching", "length": 20_000, "to": "2027-01-01" }),
            "length",
        ),
        (json!({ "kind": "cards", "target": 5, "length": 5, "to": "2027-01-01" }), "length"),
        // No words from Anki.
        (json!({ "kind": "known_words", "target": 5, "to": "2027-01-01" }), "kind"),
    ];
    for (body, field) in refused {
        let (status, json) = site.post("/plans", body.clone()).await;
        assert!((400..=404).contains(&status) && json["field"] == field, "{body}: {status} {json}");
    }
    assert_eq!(site.number("SELECT count(*) FROM plans").await, 0);
    assert_eq!(site.number("SELECT count(*) FROM titles").await, 0);
}

#[tokio::test]
async fn a_title_is_to_be_finished_by_a_day() {
    let site = Site::new();
    let read = |start: &str, characters: i64| json!({ "activity": "visual_novels", "title": "Summer Pockets", "start": start, "minutes": 60, "characters": characters });
    site.post("/entries", read("2026-12-17T12:00:00Z", 10_000)).await;
    let id = site.get("/titles").await["titles"][0]["id"].as_str().unwrap().to_owned();
    let (status, plan) =
        site.post("/plans", json!({ "kind": "title", "title_id": id, "to": "2026-12-27" })).await;
    assert_eq!((status, &plan["title"], &plan["a_day"]), (201, &json!("Summer Pockets"), &Value::Null));
    assert!(plan["text"].as_str().unwrap().starts_with("How long it is isn’t known."), "{plan}");

    // Once its length is known, so is the rest.
    let title = format!("/titles/{id}");
    site.call(Method::PATCH, &title, json!({ "length": 60_000 })).await;
    site.post("/entries", read("2026-12-18T12:00:00Z", 2_000)).await;
    let plan = site.get("/goals").await["plans"][0].clone();
    assert_eq!(
        (&plan["done"], &plan["left"], &plan["a_day"]),
        (&json!(12_000), &json!(48_000), &json!(5_000))
    );
    assert_eq!(plan["today"], json!({ "done": 2_000, "left": 3_000 }));

    // They say when it is finished, not the count.
    site.post("/entries", read("2026-12-18T14:00:00Z", 90_000)).await;
    let plan = site.get("/goals").await["plans"][0].clone();
    assert_eq!((&plan["state"], &plan["percent"]), (&json!("open"), &json!(100)));
    site.call(Method::PATCH, &title, json!({ "status": "finished" })).await;
    let plan = site.get("/goals").await["plans"][0].clone();
    assert_eq!(
        (&plan["state"], &plan["text"]),
        (&json!("reached"), &json!("Finished on 18 December, 9 days early."))
    );
    let (status, json) =
        site.post("/plans", json!({ "kind": "title", "title_id": id, "to": "2026-12-27" })).await;
    assert_eq!((status, &json["field"]), (400, &json!("title_id")));
}

/// Time with a title, with its characters.
fn sat(activity: &str, title: &str, start: &str, minutes: i64, characters: i64) -> Value {
    json!({ "activity": activity, "title": title, "start": start, "minutes": minutes, "characters": characters })
}

#[tokio::test]
async fn a_title_they_have_not_started_is_found_once_it_comes() {
    let site = Site::new();
    let wish = json!({ "kind": "title", "title": "CLANNAD", "activity": "Visual novels", "length": 100_000, "to": "2026-12-27" });
    let (status, plan) = site.post("/plans", wish.clone()).await;
    assert_eq!((status, &plan["title"], &plan["started"]), (201, &json!("CLANNAD"), &json!(false)));
    assert_eq!(plan["text"], "10,000 characters a day gets there by 27 December.");
    assert_eq!(plan["today"], json!({ "done": 0, "left": 10_000 }));
    // It is no title of the log yet, and the goal isn't there twice.
    assert_eq!(site.get("/titles").await["titles"], json!([]));
    assert_eq!(site.post("/plans", wish).await.0, 409);

    // An older show with the same name isn't it, and neither is another novel.
    site.post("/entries", sat("watching", "Clannad", "2026-12-18T10:00:00Z", 24, 0)).await;
    site.post("/entries", sat("visual_novels", "AIR", "2026-12-18T11:00:00Z", 24, 900)).await;
    assert_eq!(site.get("/today").await["plans"][0]["started"], false);
    // Its app writes the name in another way.
    site.post("/entries", sat("visual_novels", "Clannad ", "2026-12-18T12:00:00Z", 60, 4_000)).await;
    let today = site.get("/today").await;
    let plan = &today["plans"][0];
    assert_eq!(
        (&plan["title"], &plan["started"], &plan["done"]),
        (&json!("Clannad"), &json!(true), &json!(4_000))
    );
    assert_eq!(plan["today"], json!({ "done": 4_000, "left": 6_000 }));
    assert_eq!(site.get("/goals").await["plans"], today["plans"]);
}

#[tokio::test]
async fn one_that_came_under_another_name_can_be_chosen() {
    let site = Site::new();
    let wish = json!({ "kind": "title", "title": "CLANNAD", "activity": "visual_novels", "unit": "minutes", "length": 600, "to": "2026-12-27" });
    let (_, plan) = site.post("/plans", wish).await;
    site.post("/entries", sat("visual_novels", "クラナド", "2026-12-18T12:00:00Z", 90, 0)).await;
    assert_eq!(site.get("/today").await["plans"][0]["done"], 0);
    let id = site.get("/titles").await["titles"][0]["id"].clone();
    let path = format!("/plans/{}", plan["id"].as_str().unwrap());
    let (status, plan) = site.call(Method::PATCH, &path, json!({ "title_id": id })).await;
    assert_eq!((status, &plan["title"], &plan["done"]), (200, &json!("クラナド"), &json!(90)));
    assert_eq!((&plan["target"], &plan["a_day"]), (&json!(600), &json!(60)));
}

#[tokio::test]
async fn a_show_is_finished_by_its_episodes() {
    let site = Site::new();
    for (episode, start) in
        [(1, "2026-12-16T20:00:00Z"), (1, "2026-12-17T20:00:00Z"), (2, "2026-12-18T10:00:00Z")]
    {
        site.post("/entries", sat("watching", &format!("Clannad, episode {episode}"), start, 20, 0)).await;
    }
    // Two episodes that were logged by hand, as one evening.
    site.post("/entries", sat("watching", "Clannad", "2026-12-18T12:00:00Z", 48, 0)).await;
    let id = site.get("/titles").await["titles"][0]["id"].clone();
    let wish = json!({ "kind": "title", "title_id": id, "length": 24, "to": "2026-12-27" });
    let (status, plan) = site.post("/plans", wish).await;
    assert_eq!(
        (status, &plan["unit"], &plan["done"], &plan["left"]),
        (201, &json!("episodes"), &json!(4), &json!(20))
    );
    // 23 this morning, over ten days.
    assert_eq!((&plan["a_day"], &plan["today"]), (&json!(3), &json!({ "done": 3, "left": 0 })));
    assert_eq!(plan["text"], "3 episodes a day gets there by 27 December.");

    // With more days than episodes it is one now and then.
    let path = format!("/plans/{}", plan["id"].as_str().unwrap());
    let (_, plan) = site.call(Method::PATCH, &path, json!({ "to": "2027-03-03" })).await;
    assert_eq!((&plan["a_day"], &plan["every_days"]), (&json!(1), &json!(3)));
    assert_eq!(plan["text"], "1 episode every 3 days gets there by 3 March 2027.");
    for (now, asked) in
        [("2026-12-19", false), ("2026-12-20", false), ("2026-12-21", true), ("2026-12-22", true)]
    {
        site.set_time(&format!("{now}T10:00:00Z"));
        assert_eq!(
            !site.get("/today").await["plans"].as_array().unwrap().is_empty(),
            asked,
            "{now} {}",
            site.get("/today").await["plans"]
        );
    }
}

#[tokio::test]
async fn a_goal_to_finish_changes_neither_the_time_nor_the_streak() {
    let site = Site::new();
    site.call(Method::PUT, "/goals", json!({ "goals": [{ "kind": "daily_minutes", "target": 60 }] })).await;
    site.post("/entries", sat("visual_novels", "CLANNAD", "2026-12-18T12:00:00Z", 60, 4_000)).await;
    let before = site.get("/today").await;
    let id = &before["titles"][0]["id"];
    site.post("/plans", json!({ "kind": "title", "title_id": id, "length": 1_000_000, "to": "2026-12-27" }))
        .await;
    let mut after = site.get("/today").await;
    assert_eq!((&after["goal"]["reached"], &after["streak"]["days"]), (&json!(true), &json!(1)));
    assert!(after["plans"][0]["today"]["left"].as_i64().unwrap() > 0);
    // Nothing else but the length of the title.
    after["plans"] = json!([]);
    for name in ["titles", "now", "milestones_new"] {
        after[name] = before[name].clone();
    }
    assert_eq!(after, before);

    // On a rest day it asks for nothing.
    site.call(Method::PUT, "/rest-days", json!({ "from": "2026-12-19" })).await;
    site.set_time("2026-12-19T12:00:00Z");
    assert_eq!(site.get("/today").await["plans"], json!([]));
}

#[tokio::test]
async fn today_offers_to_mark_a_title_that_is_read_and_says_that_it_is_finished() {
    let site = Site::new();
    site.post("/entries", sat("reading", "こころ", "2026-12-17T12:00:00Z", 60, 9_000)).await;
    let id = site.get("/titles").await["titles"][0]["id"].as_str().unwrap().to_owned();
    site.post("/plans", json!({ "kind": "title", "title_id": id, "length": 9_000, "to": "2026-12-18" }))
        .await;
    let plan = site.get("/today").await["plans"][0].clone();
    assert_eq!((&plan["left"], &plan["today"]), (&json!(0), &Value::Null));
    assert_eq!(plan["text"], "All of its characters are read. Mark it as finished if that was all.");
    site.call(Method::PATCH, &format!("/titles/{id}"), json!({ "status": "finished" })).await;
    let plan = site.get("/today").await["plans"][0].clone();
    assert_eq!((&plan["state"], &plan["text"]), (&json!("reached"), &json!("Finished on 18 December.")));
    site.set_time("2026-12-19T12:00:00Z");
    assert_eq!(site.get("/today").await["plans"], json!([]));
}

#[tokio::test]
async fn enough_known_words_stay_enough() {
    let site = Site::new();
    site.sql("INSERT INTO anki_words VALUES ('a', 1), ('b', 1), ('c', 0), ('d', 0)").await;
    let words = |target: i64| json!({ "kind": "known_words", "target": target, "to": "2026-12-27" });
    let (status, json) = site.post("/plans", words(2)).await;
    assert_eq!((status, &json["error"]), (400, &json!("You know 2 words now. Send a higher number.")));
    let (_, plan) = site.post("/plans", words(3)).await;
    assert_eq!((&plan["done"], &plan["state"]), (&json!(2), &json!("open")));
    site.sql("UPDATE anki_words SET known = 1 WHERE key = 'c'").await;
    assert_eq!(site.get("/goals").await["plans"][0]["state"], "reached");
    site.sql("UPDATE anki_words SET known = 0").await;
    assert_eq!(site.get("/goals").await["plans"][0]["reached_on"], "2026-12-18");
}

#[tokio::test]
async fn rest_days_are_set_and_taken_back() {
    let site = Site::new();
    for day in 14..=16 {
        site.add("reading", &format!("2026-12-{day}T10:00:00Z"), &format!("2026-12-{day}T11:00:00Z")).await;
    }
    assert_eq!(site.get("/today").await["streak"]["days"], 0);
    let rest = |body: Value| site.call(Method::PUT, "/rest-days", body);
    let (status, set) = rest(json!({ "from": "2026-12-17", "to": "2026-12-18", "note": "Exams" })).await;
    let expected = json!([{ "from": "2026-12-17", "to": "2026-12-18", "days": 2, "note": "Exams" }]);
    assert_eq!((status, &set["rest_days"]), (200, &expected));
    let goals = site.get("/goals").await;
    assert_eq!((&goals["rest_days"], &goals["streak"]["rest_today"]), (&expected, &json!(true)));
    assert_eq!(goals["streak"]["text"], "3 days in a row. Today is a rest day, so they stay.");
    assert_eq!(site.get("/days/2026-12-17").await["rest"], true);

    let (_, set) = rest(json!({ "from": "2026-12-17", "rest": false })).await;
    assert_eq!(set["rest_days"][0]["from"], "2026-12-18");
    assert_eq!(site.get("/today").await["streak"]["days"], 0);
    for (body, field) in [
        (json!({}), "from"),
        (json!({ "from": "2026-12-17", "to": "2026-12-16" }), "to"),
        (json!({ "from": "2026-12-17", "to": "2027-12-18" }), "to"),
        (json!({ "from": "2026-12-17", "rest": false, "note": "x" }), "note"),
    ] {
        let (status, json) = rest(body).await;
        assert_eq!((status, &json["field"]), (400, &json!(field)));
    }
}

#[tokio::test]
async fn after_a_move_days_start_by_the_clock_there() {
    let site = Site::new();
    site.set_goal(json!({ "kind": "daily_minutes", "target": 60 })).await;
    site.add("reading", "2026-12-18T10:00:00Z", "2026-12-18T11:00:00Z").await;
    site.set_time("2026-12-19T01:00:00Z");
    assert_eq!(site.get("/today").await["day"], "2026-12-18");
    let (status, json) = site.call(Method::PATCH, "/settings", json!({ "time_zone": "Asia/Tokyo" })).await;
    assert_eq!((status, &json["time_zone"]), (200, &json!("Asia/Tokyo")));
    // It is 10:00 on the 19th there. The 18th keeps what it had.
    let today = site.get("/today").await;
    assert_eq!((&today["day"], &today["now"]), (&json!("2026-12-19"), &json!("2026-12-19T10:00:00+09:00")));
    assert_eq!(
        (&today["ends_at"], &today["streak"]["days"]),
        (&json!("2026-12-20T04:00:00+09:00"), &json!(1))
    );
    assert_eq!(site.get("/days/2026-12-18").await["seconds"], 3600);
    // Saying it once more changes nothing.
    site.call(Method::PATCH, "/settings", json!({ "time_zone": "Asia/Tokyo" })).await;
    assert_eq!(site.number("SELECT count(*) FROM zones").await, 2);
    let (status, json) = site.call(Method::PATCH, "/settings", json!({ "time_zone": "Tokio" })).await;
    assert_eq!((status, &json["field"]), (400, &json!("time_zone")));
}

impl Site {
    async fn use_zone(&self, zone: &str) {
        let (status, json) = self.call(Method::PATCH, "/settings", json!({ "time_zone": zone })).await;
        assert_eq!((status, &json["time_zone"]), (200, &json!(zone)));
    }

    /// What the pages say about the days, without the time it is.
    async fn all_days(&self) -> Vec<Value> {
        let mut found = vec![self.get("/today").await];
        found[0]["now"] = Value::Null;
        for path in ["/days/2026-12-17", "/days/2026-12-18", "/days/2026-12-19", "/goals", "/milestones"] {
            found.push(self.get(path).await);
        }
        found
    }
}

#[tokio::test]
async fn a_wrong_time_zone_that_is_changed_straight_back_leaves_nothing() {
    // In the evening, across midnight, and across 04:00 in either place. In
    // Tokyo a day starts at 19:00 in London, and in New York at 09:00.
    for (chosen, back) in [
        ("2026-12-18T20:00:00Z", "2026-12-18T20:03:00Z"),
        ("2026-12-18T18:58:00Z", "2026-12-18T19:02:00Z"),
        ("2026-12-18T14:58:00Z", "2026-12-18T15:02:00Z"),
        ("2026-12-18T23:58:00Z", "2026-12-19T00:02:00Z"),
        ("2026-12-19T03:58:00Z", "2026-12-19T04:02:00Z"),
        ("2026-12-19T08:58:00Z", "2026-12-19T09:02:00Z"),
        // They see it the next morning.
        ("2026-12-18T20:00:00Z", "2026-12-19T09:30:00Z"),
    ] {
        for wrong in ["Asia/Tokyo", "America/New_York", "Pacific/Kiritimati", "Pacific/Pago_Pago"] {
            let site = Site::new();
            site.set_goal(json!({ "kind": "daily_minutes", "target": 60 })).await;
            site.add("reading", "2026-12-17T10:00:00Z", "2026-12-17T11:00:00Z").await;
            site.add("reading", "2026-12-18T10:00:00Z", "2026-12-18T11:10:00Z").await;
            site.set_time(back);
            let before = site.all_days().await;
            site.set_time(chosen);
            site.use_zone(wrong).await;
            site.get("/today").await;
            site.set_time(back);
            site.use_zone("Europe/London").await;
            assert_eq!(site.all_days().await, before, "{wrong} from {chosen} to {back}");
            assert_eq!(site.number("SELECT count(*) FROM zones").await, 1);
        }
    }
}

#[tokio::test]
async fn what_happened_under_a_wrong_time_zone_comes_back_to_its_day() {
    let site = Site::new();
    site.set_goal(json!({ "kind": "daily_minutes", "target": 60 })).await;
    for day in ["2026-12-17", "2026-12-18"] {
        site.add("reading", &format!("{day}T10:00:00Z"), &format!("{day}T11:00:00Z")).await;
    }
    site.sql("DELETE FROM milestones").await;
    site.use_zone("Asia/Tokyo").await;
    assert_eq!(site.get("/today").await["day"], "2026-12-19");
    // An hour more and another goal, both on the 19th.
    site.set_time("2026-12-18T21:30:00Z");
    site.add("reading", "2026-12-18T20:00:00Z", "2026-12-18T21:00:00Z").await;
    site.add_from(Source::Anki, "2026-12-18T21:00:00Z", "2026-12-18T21:10:00Z", 600.0, 0).await;
    site.set_goal(json!({ "kind": "daily_minutes", "target": 90 })).await;
    site.sql(
        "UPDATE goals SET effective_from = '2026-12-01' WHERE effective_to IS NOT NULL;
         INSERT INTO anki_counts VALUES ('2026-12-19', 1, 1, 0, 0, 0, '2026-12-18T21:00:00.000Z');
         INSERT INTO word_works VALUES (1, 'gsm', 'a', 'A', 'visual_novels');
         INSERT INTO words VALUES (1, 'k', 'k');
         INSERT INTO word_counts (word, work, first_day, count) VALUES (1, 1, '2026-12-19', 2);
         INSERT INTO word_days VALUES (1, '2026-12-18', 100), (1, '2026-12-19', 20);
         INSERT INTO kanji_read VALUES ('道', 1, '2026-12-18', 3), ('道', 1, '2026-12-19', 2), ('学', 1, '2026-12-19', 1);",
    )
    .await;
    // Three days in a row, by a day that never was.
    assert_eq!(site.get("/today").await["streak"]["days"], 2);
    site.set_goal(json!({ "kind": "daily_minutes", "target": 30 })).await;
    assert_eq!(site.get("/today").await["streak"]["days"], 3);
    assert_eq!(site.number("SELECT count(*) FROM milestones WHERE key = 'streak:3'").await, 1);

    site.set_time("2026-12-18T21:40:00Z");
    site.use_zone("Europe/London").await;
    let today = site.get("/today").await;
    assert_eq!((&today["day"], &today["streak"]["days"]), (&json!("2026-12-18"), &json!(2)));
    let day = site.get("/days/2026-12-18").await;
    assert_eq!(day["seconds"], 2 * 3600 + 600);
    assert_eq!(day["entries"][1]["start"], "2026-12-18T20:00:00+00:00");
    assert_eq!(site.get("/days/2026-12-19").await["seconds"], 0);
    assert_eq!(site.number("SELECT count(*) FROM milestones WHERE key = 'streak:3'").await, 0);
    for sql in [
        "SELECT count(*) FROM anki_counts",
        "SELECT count(*) FROM word_days WHERE day > '2026-12-18'",
        "SELECT count(*) FROM kanji_read WHERE day > '2026-12-18'",
        "SELECT count(*) FROM word_counts WHERE first_day > '2026-12-18'",
        "SELECT count(*) FROM goals WHERE effective_from > '2026-12-18' OR effective_to > '2026-12-18'",
    ] {
        assert_eq!(site.number(sql).await, 0, "{sql}");
    }
    assert_eq!(site.number("SELECT chars FROM word_days").await, 120);
    assert_eq!(site.number("SELECT count FROM kanji_read WHERE kanji = '道'").await, 5);
    // The goal they set holds today, and can be changed again.
    assert_eq!(site.number("SELECT target FROM goals WHERE effective_from = '2026-12-18'").await, 30);
    site.set_goal(json!({ "kind": "daily_minutes", "target": 45 })).await;
    assert_eq!(site.number("SELECT count(*) FROM goals").await, 2);
}

#[tokio::test]
async fn a_stay_is_kept_and_a_slip_on_the_way_is_not() {
    let site = Site::new();
    let zones = "SELECT count(*) FROM zones";
    // The wrong one first, and then the right one.
    site.use_zone("Asia/Seoul").await;
    site.set_time("2026-12-18T20:05:00Z");
    site.use_zone("Asia/Tokyo").await;
    assert_eq!(site.number(zones).await, 2);
    assert_eq!(site.number("SELECT count(*) FROM zones WHERE effective_from LIKE '%T20:05%'").await, 1);
    // Two slips, and back in Tokyo: as if they had never left.
    site.set_time("2026-12-20T03:00:00Z");
    site.use_zone("America/New_York").await;
    site.use_zone("Europe/Paris").await;
    site.set_time("2026-12-20T03:10:00Z");
    site.use_zone("Asia/Tokyo").await;
    assert_eq!(site.number(zones).await, 2);
    // On to Seoul after five hours in another place, which stays.
    site.set_time("2026-12-22T00:00:00Z");
    site.use_zone("Asia/Taipei").await;
    site.set_time("2026-12-22T05:00:00Z");
    site.use_zone("Asia/Seoul").await;
    assert_eq!(site.number(zones).await, 4);
    // Home after days away. The day that began in Seoul goes on.
    site.set_time("2026-12-24T20:00:00Z");
    assert_eq!(site.get("/today").await["day"], "2026-12-25");
    site.use_zone("Europe/London").await;
    assert_eq!(site.number(zones).await, 5);
    let today = site.get("/today").await;
    assert_eq!(
        (&today["day"], &today["ends_at"]),
        (&json!("2026-12-25"), &json!("2026-12-26T04:00:00+00:00"))
    );
}

#[tokio::test]
async fn a_move_across_midnight_or_the_start_of_the_day_makes_one_day_of_it() {
    // When they move from London, where to, the day it is then, and its end.
    for (now, zone, day, end) in [
        // 03:30 in London is still the 18th, and 12:30 in Tokyo is the 19th.
        ("2026-12-19T03:30:00Z", "Asia/Tokyo", "2026-12-19", "2026-12-20T04:00:00+09:00"),
        // Midnight in London is 09:00 in Tokyo.
        ("2026-12-19T00:00:00Z", "Asia/Tokyo", "2026-12-19", "2026-12-20T04:00:00+09:00"),
        // 03:59 in Tokyo, and 04:00.
        ("2026-12-18T18:59:00Z", "Asia/Tokyo", "2026-12-18", "2026-12-19T04:00:00+09:00"),
        ("2026-12-18T19:00:00Z", "Asia/Tokyo", "2026-12-19", "2026-12-20T04:00:00+09:00"),
        // The 19th has begun in London, and it is the evening before in New
        // York: it goes on until the 20th begins there.
        ("2026-12-19T04:30:00Z", "America/New_York", "2026-12-19", "2026-12-20T04:00:00-05:00"),
        // It is the same day in both.
        ("2026-12-19T02:00:00Z", "America/New_York", "2026-12-18", "2026-12-19T04:00:00-05:00"),
    ] {
        let site = Site::new();
        site.set_goal(json!({ "kind": "daily_minutes", "target": 60 })).await;
        site.add("reading", "2026-12-18T10:00:00Z", "2026-12-18T11:00:00Z").await;
        site.set_time(now);
        site.use_zone(zone).await;
        let today = site.get("/today").await;
        assert_eq!((&today["day"], &today["ends_at"]), (&json!(day), &json!(end)), "{zone} at {now}");
        assert_eq!(site.get("/days/2026-12-18").await["seconds"], 3600);
        assert_eq!(today["streak"]["days"], 1);
    }
}

/// Rows as LearnFromGames sends them (`MichiRows` in its `Michi.kt`): the game
/// with its name, and lines without their text.
fn from_lfg(game: &str, title: &str, start: &str, lines: i64) -> Value {
    let start = at(start).timestamp();
    let mut rows = vec![json!({ "table": "games", "id": game, "title": title })];
    rows.extend((0..lines).map(|n| {
        json!({ "table": "game_lines", "id": format!("{game}-{start}-{n}"), "game_id": game,
                "timestamp": (start + n * 20) as f64 + 0.25, "chars": 20, "language": "ja" })
    }));
    json!({ "rows": rows })
}

/// A row as Telly sends it (`michi.rs` there).
fn from_telly(id: i64, show: &str, episode: i64, start: &str) -> Value {
    let start = at(start).timestamp_millis();
    json!({ "table": "episodes_played", "id": id, "show_title": show, "episode": episode, "started_at": start,
            "ended_at": start + 1_440_000, "seconds": 1400.0, "lines": 290, "chars": 3500 })
}

#[tokio::test]
async fn a_goal_finds_the_right_one_of_two_with_one_name_as_the_apps_send_them() {
    let site = Site::new();
    let to = "2026-12-27";
    // Neither has been started. One is typed in capitals.
    let novel = json!({ "kind": "title", "title": "CLANNAD", "activity": "Visual novels", "length": 100_000, "to": to });
    let show = json!({ "kind": "title", "title": "CLANNAD", "activity": "Watching", "length": 23, "to": to });
    assert_eq!(site.post("/plans", novel).await.0, 201);
    assert_eq!(site.post("/plans", show).await.0, 201);
    let plans = || async {
        let plans = site.get("/goals").await["plans"].clone();
        let of = |unit: &str| {
            let plan = plans.as_array().unwrap().iter().find(|plan| plan["unit"] == unit).unwrap();
            (plan["title"].clone(), plan["started"].clone(), plan["done"].clone())
        };
        (of("characters"), of("episodes"))
    };
    let nothing = (json!("CLANNAD"), json!(false), json!(0));

    // Others that only begin like it.
    let (status, sent) =
        site.post("/ingest/lfg", from_lfg("s", "CLANNAD Side Stories", "2026-12-18T10:00:00Z", 30)).await;
    assert_eq!((status, &sent["problems"]), (200, &json!([])));
    let after_story = json!({ "rows": [from_telly(1, "Clannad: After Story", 1, "2026-12-18T11:00:00Z")] });
    assert_eq!(site.post("/ingest/telly", after_story).await.0, 200);
    assert_eq!(plans().await, (nothing.clone(), nothing.clone()));

    // The show comes, and only its own goal has it.
    let rows = json!({ "rows": [from_telly(2, "Clannad", 1, "2026-12-18T12:00:00Z"), from_telly(3, "Clannad", 2, "2026-12-18T12:30:00Z")] });
    site.post("/ingest/telly", rows.clone()).await;
    let watched = (json!("Clannad"), json!(true), json!(2));
    assert_eq!(plans().await, (nothing, watched.clone()));

    // Then the novel. Sent again, nothing counts twice.
    let rows_of_novel = from_lfg("c", "Clannad", "2026-12-18T14:00:00Z", 50);
    for _ in 0..2 {
        site.post("/ingest/lfg", rows_of_novel.clone()).await;
        site.post("/ingest/telly", rows.clone()).await;
        assert_eq!(plans().await, ((json!("Clannad"), json!(true), json!(1_000)), watched.clone()));
    }
}

/// A title goal through a wrong time zone, and through a real move.
#[tokio::test]
async fn a_goal_to_finish_a_title_keeps_its_days_through_time_zones() {
    let wishes = [
        json!({ "kind": "title", "title": "CLANNAD", "activity": "Visual novels", "length": 100_000, "to": "2027-03-03" }),
        json!({ "kind": "title", "title": "Kanon", "activity": "Watching", "length": 24, "to": "2027-03-03" }),
        json!({ "kind": "title", "title": "AIR", "activity": "Visual novels", "unit": "minutes", "length": 2_400, "to": "2027-03-03" }),
    ];
    let mut found = Vec::new();
    // The goals are made before the slip, during it, or there is none.
    for (slips, during) in [(false, false), (true, false), (true, true)] {
        let site = Site::new();
        site.set_time("2026-12-18T18:00:00Z");
        if !during {
            for wish in &wishes {
                assert_eq!(site.post("/plans", wish.clone()).await.0, 201);
            }
        }
        if slips {
            // The 19th has begun in Tokyo.
            site.set_time("2026-12-18T19:30:00Z");
            site.use_zone("Asia/Tokyo").await;
            assert_eq!(site.get("/today").await["day"], "2026-12-19");
        }
        if during {
            for wish in &wishes {
                assert_eq!(site.post("/plans", wish.clone()).await.0, 201);
            }
        }
        site.set_time("2026-12-18T20:30:00Z");
        site.post("/ingest/lfg", from_lfg("c", "Clannad", "2026-12-18T19:40:00Z", 100)).await;
        site.post("/ingest/telly", json!({ "rows": [from_telly(1, "Kanon", 1, "2026-12-18T19:35:00Z")] }))
            .await;
        site.post("/entries", sat("visual_novels", "Air", "2026-12-18T19:45:00Z", 30, 0)).await;
        if slips {
            site.use_zone("Europe/London").await;
        }
        let mut steps = Vec::new();
        for now in ["2026-12-18T20:30:00Z", "2026-12-19T12:00:00Z", "2026-12-21T12:00:00Z"] {
            site.set_time(now);
            let mut plans =
                [site.get("/today").await["plans"].clone(), site.get("/goals").await["plans"].clone()];
            for plan in plans.iter_mut().flat_map(|plans| plans.as_array_mut().unwrap()) {
                assert_eq!((&plan["started"], &plan["to"]), (&json!(true), &json!("2027-03-03")), "{plan}");
                for id in ["id", "title_id", "title_activity_id"] {
                    plan[id] = Value::Null;
                }
            }
            steps.push(plans);
        }
        found.push(steps);

        // Then they move. The end stays, nothing read is lost, and the parts are of the day there.
        site.set_time("2027-02-16T09:00:00Z");
        let before = site.get("/goals").await["plans"].clone();
        site.use_zone("Asia/Singapore").await;
        let after = site.get("/goals").await["plans"].clone();
        assert_eq!(before, after, "the 16th has begun in both");
        site.set_time("2027-02-16T19:59:00Z");
        assert_eq!(site.get("/goals").await["plans"][0]["days_left"], before[0]["days_left"]);
        site.set_time("2027-02-16T20:00:00Z");
        for (was, plan) in
            before.as_array().unwrap().iter().zip(site.get("/goals").await["plans"].as_array().unwrap())
        {
            assert_eq!((&plan["left"], &plan["to"]), (&was["left"], &was["to"]));
            assert_eq!(plan["days_left"].as_i64().unwrap() + 1, was["days_left"].as_i64().unwrap());
        }
    }
    assert_eq!(found[1], found[0], "a slip while the goals were running");
    assert_eq!(found[2], found[0], "goals that were made during the slip");
}

#[tokio::test]
async fn each_week_that_is_over_has_a_recap() {
    let site = Site::new();
    assert_eq!(site.get("/recaps").await, json!({ "recaps": [], "more": false }));

    // An hour on a Sunday, a quiet week, one with nothing, and two long days.
    let read = async |start: &str, end: &str, chars: i64| {
        let seconds = (at(end) - at(start)).num_seconds() as f64;
        site.add_from(Source::Gsm, start, end, seconds, chars).await;
    };
    read("2026-11-15T10:00:00Z", "2026-11-15T11:00:00Z", 5000).await;
    read("2026-11-18T10:00:00Z", "2026-11-18T10:25:00Z", 2000).await;
    read("2026-12-01T10:00:00Z", "2026-12-01T12:00:00Z", 20_000).await;
    // After midnight, so it is still Sunday's.
    read("2026-12-07T01:00:00Z", "2026-12-07T02:30:00Z", 9000).await;
    read("2026-12-08T10:00:00Z", "2026-12-08T13:59:00Z", 0).await;
    // This week isn't over.
    read("2026-12-14T10:00:00Z", "2026-12-14T18:00:00Z", 0).await;

    let answer = site.get("/recaps").await;
    let recaps = answer["recaps"].as_array().unwrap();
    let of = |field: &str| recaps.iter().map(|recap| recap[field].clone()).collect::<Vec<_>>();
    assert_eq!(answer["more"], false);
    assert_eq!(of("from"), ["2026-12-07", "2026-11-30", "2026-11-23", "2026-11-16", "2026-11-09"]);
    assert_eq!(of("quiet"), [false, false, true, true, false]);
    assert_eq!(
        of("text"),
        [
            "3 h 59 min of Japanese on 1 day.",
            "3 h 30 min of Japanese on 2 days.",
            "A quiet week. Your first hour is still there.",
            "A quiet week with 25 min of Japanese. It all counts.",
            "1 h of Japanese on 1 day.",
        ]
    );
    assert_eq!(recaps[0]["best_day"], Value::Null, "of one day");
    assert_eq!(recaps[1]["best_day"], json!({ "day": "2026-12-01", "seconds": 7200 }));
    assert_eq!(recaps[1]["characters"], 29_000);
    let title = &recaps[1]["titles"][0];
    assert_eq!((&title["title"], &title["seconds"]), (&json!("Summer Pockets"), &json!(12_600)));
    // Good news, and nothing where there is none.
    assert_eq!(recaps[0]["better"], json!({ "kind": "time", "text": "29 min more than the week before." }));
    assert_eq!([&recaps[1]["better"], &recaps[2]["better"], &recaps[4]["better"]], [&Value::Null; 3]);
    let reached: Vec<_> = recaps.iter().map(|recap| keys(&recap["milestones"])).collect();
    assert_eq!(reached[0], ["hours:10"][..0], "the tenth hour is this week's");

    // Page by page, from the one before the last that was sent.
    let first = site.get("/recaps?most=2").await;
    assert_eq!((first["recaps"].as_array().unwrap().len(), &first["more"]), (2, &json!(true)));
    let next = site.get("/recaps?most=60&before=2026-11-30").await;
    assert_eq!((&next["recaps"][0], next["recaps"].as_array().unwrap().len()), (&recaps[2], 3));
    // Rest days that they chose are called that.
    let rest = json!({ "from": "2026-11-23", "to": "2026-11-29" });
    site.call(Method::PUT, "/rest-days", rest).await;
    let week = site.get("/recaps?most=1&before=2026-11-30").await["recaps"][0]["text"].clone();
    assert!(week.as_str().unwrap().starts_with("A week of rest."), "{week}");

    for (path, field) in
        [("/recaps?most=0", "most"), ("/recaps?most=61", "most"), ("/recaps?before=x", "before")]
    {
        let (status, json) = site.call(Method::GET, path, Value::Null).await;
        assert_eq!((status, &json["field"]), (400, &json!(field)), "{path}: {json}");
    }
}

#[tokio::test]
async fn a_recap_says_one_thing_that_got_better_the_rarest_first() {
    let site = Site::new();
    // Eleven weeks up to 13 December, each with an hour more than the last but one.
    let hours = [1, 9, 2, 3, 2, 3, 2, 3, 2, 4, 10];
    for (week, hours) in hours.iter().enumerate() {
        let monday = "2026-09-28".parse::<chrono::NaiveDate>().unwrap() + chrono::Days::new(7 * week as u64);
        let end = format!("{monday}T{:02}:00:00Z", 8 + hours);
        site.add("Reading", &format!("{monday}T08:00:00Z"), &end).await;
    }
    let better = async |before: &str| {
        let path = format!("/recaps?most=1&before={before}");
        site.get(&path).await["recaps"][0]["better"]["text"].clone()
    };
    assert_eq!(better("2026-12-14").await, "Your best week so far.");
    // The week with nine hours was the second.
    assert_eq!(better("2026-12-07").await, "2 h more than the week before.");
    site.sql(
        "INSERT INTO anki_days SELECT day, 100, 100, 600, 0.9, 1, 1, '' FROM (SELECT '2026-11-25' AS day UNION SELECT '2026-12-03');
         INSERT INTO anki_reviews VALUES ('2026-11-25', 400, 320, 600), ('2026-12-03', 200, 166, 600);
         INSERT INTO anki_kanji_known VALUES ('海', '2026-11-20', 1), ('空', '2026-12-02', 1), ('山', '2026-12-02', 1),
             ('山', '2026-12-04', 0);",
    )
    .await;
    assert_eq!(
        better("2026-12-07").await,
        "You remembered 83 of 100 cards, up from 80 in the four weeks before."
    );
    site.sql("UPDATE anki_reviews SET remembered = 164 WHERE day = '2026-12-03'").await;
    assert_eq!(better("2026-12-07").await, "You know 1 more kanji than the week before.");
    // Beaten later: it was the best until then.
    site.add("Reading", "2026-12-13T08:00:00Z", "2026-12-13T09:00:00Z").await;
    site.set_time("2026-12-22T20:00:00Z");
    site.add("Reading", "2026-12-16T08:00:00Z", "2026-12-16T21:00:00Z").await;
    assert_eq!(better("2026-12-14").await, "Your best week up to then.");
}

#[tokio::test]
async fn wrapped_has_a_card_for_each_fact_there_is_enough_for() {
    let site = Site::new();
    let kinds = |answer: &Value| -> Vec<String> {
        let cards = answer["cards"].as_array().unwrap().iter();
        cards.map(|card| card["kind"].as_str().unwrap().to_owned()).collect()
    };
    let empty = site.get("/wrapped?range=year").await;
    assert_eq!(
        (&empty["name"], &empty["over"], &empty["cards"]),
        (&json!("2026"), &json!(false), &json!([]))
    );

    // One evening: how long it was, and no best or most of it.
    site.add_from(Source::Gsm, "2026-12-01T18:00:00Z", "2026-12-01T18:30:00Z", 1800.0, 400).await;
    let one = site.get("/wrapped?range=month").await;
    assert_eq!(kinds(&one), ["time"]);
    assert_eq!(
        (&one["cards"][0]["big"], &one["cards"][0]["after"]),
        (&json!("30 min"), &json!("with Japanese, on 1 day."))
    );
    assert_eq!(one["cards"][0]["rows"].as_array().unwrap().len(), 31, "all of the month");

    for day in 2..=16 {
        let (start, end) = (format!("2026-12-{day:02}T18:00:00Z"), format!("2026-12-{day:02}T20:00:00Z"));
        site.add_from(Source::Gsm, &start, &end, if day == 9 { 7200.0 } else { 6000.0 }, 12_000).await;
    }
    site.sql(
        "INSERT INTO anki_kanji_known VALUES ('海', '2026-11-20', 1), ('空', '2026-12-02', 1), ('山', '2026-12-03', 1),
             ('川', '2026-12-04', 1), ('森', '2026-12-04', 1), ('森', '2026-12-05', 0),
             ('谷', '2026-09-01', 1), ('谷', '2026-10-24', 0), ('谷', '2026-12-05', 1);
         INSERT INTO anki_days SELECT day, 80, 80, 600, 0.9, 1, 1, '' FROM (SELECT '2026-12-02' AS day UNION SELECT '2026-12-03');",
    )
    .await;
    let id = site.get("/titles").await["titles"][0]["id"].as_str().unwrap().to_owned();
    let finished = json!({ "status": "finished", "day": "2026-12-16" });
    assert_eq!(site.call(Method::PATCH, &format!("/titles/{id}"), finished).await.0, 200);

    let month = site.get("/wrapped?range=month").await;
    assert_eq!((&month["name"], &month["over"]), (&json!("December 2026"), &json!(false)));
    let all = ["time", "best_day", "title", "characters", "kanji", "when", "streak", "finished", "all"];
    assert_eq!(kinds(&month), all, "at most seven between the first and the last: cards go first");
    let card = |kind: &str| {
        let cards = month["cards"].as_array().unwrap();
        cards.iter().find(|card| card["kind"] == kind).unwrap().clone()
    };
    assert_eq!(
        (card("best_day")["day"].clone(), card("best_day")["big"].clone()),
        (json!("2026-12-09"), json!("9 December"))
    );
    assert_eq!(card("best_day")["days"]["seconds"].as_array().unwrap().len(), 31);
    assert_eq!(
        card("kanji")["kanji"],
        "空山川森",
        "also 森, which was set back later, and not 谷, which was known before"
    );
    assert_eq!(card("kanji")["after"], "and know 5 now.");
    assert_eq!(card("characters")["after"], "characters, about 2 novels’ worth.");
    assert_eq!(card("when")["hours"].as_array().unwrap().len(), 24);
    assert_eq!(card("when")["after"], "with 13 h 10 min between 18:00 and 19:00, all days together.");
    assert_eq!(card("streak")["streak"], json!({ "days": 16, "from": "2026-12-01", "to": "2026-12-16" }));
    let numbers = card("all")["numbers"].to_string();
    assert!(
        numbers.contains("Title finished")
            && numbers.contains("180,400")
            && numbers.contains("Cards reviewed")
    );
    assert_eq!(card("all")["lead"], "December 2026 so far");

    // Every card that names a title can be shown without it.
    for card in month["cards"].as_array().unwrap() {
        let says =
            |of: &Value| ["lead", "big", "after"].map(|part| of[part].as_str().unwrap().to_owned()).join(" ");
        let shown = if card["hidden"].is_null() { card } else { &card["hidden"] };
        assert!(!says(shown).contains("Summer"), "{shown}");
        assert_eq!(says(card).contains("Summer"), !card["hidden"].is_null(), "{card}");
    }

    // Any days, and those before the log.
    let days = site.get("/wrapped?from=2026-12-02&to=2026-12-04").await;
    assert_eq!(
        (&days["name"], &days["over"], &days["range"]),
        (&json!("2 – 4 December 2026"), &json!(true), &json!("days"))
    );
    assert_eq!(site.get("/wrapped?range=month&anchor=2025-01-01").await["cards"], json!([]));
    assert_eq!(site.get("/wrapped?range=all").await["name"], "Everything so far");
    for (path, field) in [
        ("/wrapped", "range"),
        ("/wrapped?range=decade", "range"),
        ("/wrapped?range=year&from=2026-01-01", "range"),
        ("/wrapped?from=2026-12-02", "to"),
        ("/wrapped?from=2026-12-02&to=2026-12-01", "to"),
    ] {
        let (status, json) = site.call(Method::GET, path, Value::Null).await;
        assert_eq!((status, &json["field"]), (400, &json!(field)), "{path}: {json}");
    }
}

#[tokio::test]
async fn wrapped_says_that_they_read_faster_and_never_slower() {
    let site = Site::new();
    for (month, chars) in [("10", 10_000), ("11", 12_000)] {
        for day in 1..=6 {
            let (start, end) =
                (format!("2026-{month}-0{day}T10:00:00Z"), format!("2026-{month}-0{day}T11:00:00Z"));
            site.add_from(Source::Gsm, &start, &end, 3600.0, chars).await;
        }
    }
    let faster = async |anchor: &str| {
        let answer = site.get(&format!("/wrapped?range=month&anchor={anchor}")).await;
        let cards = answer["cards"].as_array().unwrap().clone();
        cards.into_iter().find(|card| card["kind"] == "faster")
    };
    let card = faster("2026-11-01").await.unwrap();
    assert_eq!((&card["lead"], &card["big"]), (&json!("You read"), &json!("20% faster")));
    assert_eq!(card["after"], "than in October, at 12,000 characters an hour.");
    assert_eq!(
        card["speed"],
        json!({ "now": 12_000, "now_name": "November 2026", "before": 10_000, "before_name": "October 2026" })
    );
    site.sql("UPDATE entries SET chars = 9000 WHERE start_at LIKE '2026-11%'").await;
    assert_eq!(faster("2026-11-01").await, None);
    assert_eq!(faster("2026-10-01").await, None, "nothing before it");
}

#[tokio::test]
async fn finishing_a_title_from_its_goal_earns_it_once_and_undo_takes_it_back() {
    let site = Site::new();
    site.post("/entries", sat("visual_novels", "CLANNAD", "2026-12-17T12:00:00Z", 60, 9_000)).await;
    // The first look: what is there already is no news.
    assert_eq!(site.get("/today").await["achievements_new"], json!([]));
    let id = site.get("/titles").await["titles"][0]["id"].as_str().unwrap().to_owned();
    site.post("/plans", json!({ "kind": "title", "title_id": id, "length": 9_000, "to": "2026-12-27" }))
        .await;
    let earned = async || {
        let answer = site.get("/achievements").await;
        let groups = answer["groups"].as_array().unwrap().clone();
        let mut all = groups.iter().flat_map(|group| group["achievements"].as_array().unwrap());
        all.any(|one| one["key"] == "finished:visual_novels" && one["day"] == "2026-12-17")
    };
    assert!(!earned().await);

    // What the button on the goal sends, and then its Undo.
    let path = format!("/titles/{id}");
    site.call(Method::PATCH, &path, json!({ "status": "finished", "day": "2026-12-17" })).await;
    assert!(earned().await);
    let today = site.get("/today").await;
    assert_eq!(today["plans"], json!([]), "it was finished yesterday");
    assert_eq!(today["milestones_new"].as_array().unwrap().len(), 1);
    assert_eq!(today["achievements_new"], json!([]), "the milestone says it");
    site.call(Method::PATCH, &path, json!({ "status": null })).await;
    assert!(!earned().await);
    let today = site.get("/today").await;
    assert_eq!((&today["milestones_new"], &today["plans"][0]["state"]), (&json!([]), &json!("open")));
}

/// A card as Telly sends it. The note was made some hours before Telly had it.
fn card_from_telly(show: &str, episode: i64, finished: &str, hours: i64) -> Value {
    let at = at(finished).timestamp_millis();
    json!({ "table": "cards_mined", "note_id": at - hours * 3_600_000, "show_title": show, "episode": episode, "mined_at": at })
}

#[tokio::test]
async fn a_title_with_only_cards_is_on_no_list_until_there_is_more() {
    let site = Site::new();
    let names = async |list: &str| {
        let answer = site.get("/titles").await;
        let mut names: Vec<_> = answer[list]
            .as_array()
            .unwrap()
            .iter()
            .map(|title| title["title"].as_str().unwrap().to_owned())
            .collect();
        names.sort();
        names
    };
    let rows = json!({ "rows": [
        from_telly(1, "Kanon", 1, "2026-12-17T10:00:00Z"),
        // Made that day, the day before, and long before. The last two are in a sitting.
        card_from_telly("Air", 1, "2026-12-17T12:00:00Z", 2),
        card_from_telly("Toradora", 1, "2026-12-17T12:01:00Z", 23),
        card_from_telly("Bartender", 1, "2026-12-17T12:02:00Z", 25),
        card_from_telly("Bartender", 1, "2026-12-17T12:03:00Z", 600),
        card_from_telly("Kanon", 1, "2026-12-17T10:10:00Z", 0),
        card_from_telly("Kanon", 1, "2026-12-17T10:11:00Z", 600),
        // An ID that isn't a time says nothing, so the card counts.
        json!({ "table": "cards_mined", "note_id": 14, "show_title": "Air", "episode": 2, "mined_at": at("2026-12-17T12:04:00Z").timestamp_millis() }),
    ] });
    // Sent again, nothing changes.
    for _ in 0..2 {
        let (status, sent) = site.post("/ingest/telly", rows.clone()).await;
        assert_eq!((status, &sent["problems"]), (200, &json!([])));
        assert_eq!(names("titles").await, ["Kanon"]);
        assert_eq!(names("only_cards").await, ["Air", "Bartender", "Toradora"]);
        let day = site.get("/days/2026-12-17").await;
        // Two of Air, one of Toradora and one of Kanon.
        assert_eq!((&day["cards_mined"], &day["characters"]), (&json!(4), &json!(3500)));
        let titles: Vec<_> =
            day["entries"].as_array().unwrap().iter().map(|entry| entry["title"].clone()).collect();
        assert!(!titles.contains(&json!("Bartender, episode 1")), "{titles:?}");
        assert_eq!(titles.len(), 4);
        // Nothing was thrown away.
        assert_eq!(site.number("SELECT count(*) FROM entries").await, 6);
        assert_eq!(site.number("SELECT sum(cards_mined) FROM entries").await, 7);
    }

    // The same everywhere else.
    let stretch = "from=2026-12-14&to=2026-12-20";
    let summary = site.get(&format!("/stats/summary?{stretch}")).await;
    assert_eq!((&summary["titles_in_all"], &summary["cards_mined"]), (&json!(1), &json!(4)));
    let series = site.get(&format!("/stats/series?by=day&{stretch}&titles=10")).await;
    assert_eq!((&series["titles_in_all"], series["titles"].as_array().unwrap().len()), (&json!(1), 1));

    // Its own address still opens it.
    let all = site.get("/titles").await;
    let of = |name: &str| {
        let all = all["only_cards"].as_array().unwrap();
        format!(
            "/titles/{}",
            all.iter().find(|title| title["title"] == name).unwrap()["id"].as_str().unwrap()
        )
    };
    for (name, cards) in [("Air", 2), ("Bartender", 0), ("Toradora", 1)] {
        let title = site.get(&of(name)).await;
        assert_eq!(
            (&title["title"], &title["seconds"], &title["cards_mined"]),
            (&json!(name), &json!(0), &json!(cards))
        );
        let sessions = site.get(&format!("{}/sessions?most=10", of(name))).await;
        assert!(sessions["sessions_in_all"].as_i64().unwrap() > 0, "{sessions}");
    }

    // A status brings it back, for as long as there is one.
    site.call(Method::PATCH, &of("Air"), json!({ "status": "paused" })).await;
    assert_eq!(names("titles").await, ["Air", "Kanon"]);
    site.call(Method::PATCH, &of("Air"), json!({ "status": null })).await;
    assert_eq!(names("titles").await, ["Kanon"]);

    // So does a goal, which starts with nothing: a card isn't an episode they watched.
    let id = of("Toradora").replace("/titles/", "");
    let (status, plan) = site
        .post("/plans", json!({ "kind": "title", "title_id": id, "length": 25, "to": "2027-01-31" }))
        .await;
    assert_eq!((status, &plan["done"]), (201, &json!(0)), "{plan}");
    assert_eq!(names("titles").await, ["Kanon", "Toradora"]);

    // And its first minutes, with all it has.
    let first = json!({ "rows": [from_telly(2, "Bartender", 1, "2026-12-18T10:00:00Z")] });
    assert_eq!(site.post("/ingest/telly", first).await.0, 200);
    assert_eq!(names("titles").await, ["Bartender", "Kanon", "Toradora"]);
    let title = site.get(&of("Bartender")).await;
    assert_eq!(
        (&title["seconds"], &title["cards_mined"], &title["days"]),
        (&json!(1400), &json!(0), &json!(1))
    );
    assert_eq!(title["first_day"], "2026-12-18");
}

#[tokio::test]
async fn a_cover_they_chose_brings_a_title_with_only_cards_back() {
    let site = Site::new();
    let rows = json!({ "rows": [card_from_telly("Air", 1, "2026-12-17T12:00:00Z", 600)] });
    site.post("/ingest/telly", rows).await;
    let count = async || site.get("/titles").await["titles"].as_array().unwrap().len();
    let id = site.get("/titles").await["only_cards"][0]["id"].as_str().unwrap().to_owned();
    // Facts that Michi looked up by itself don't.
    let put = |set: &str| {
        let sql = format!(
            "INSERT INTO title_facts (title_id, updated_at) VALUES ('{id}', '2026-12-17T12:00:00Z') ON CONFLICT DO NOTHING; UPDATE title_facts SET {set}"
        );
        site.app.run(move |conn, _| Ok(conn.execute_batch(&sql)?))
    };
    put("cover = 'source'").await.unwrap();
    assert_eq!(count().await, 0);
    put("cover = 'own'").await.unwrap();
    assert_eq!(count().await, 1);
    put("cover = NULL, chosen = 1").await.unwrap();
    assert_eq!(count().await, 1);
}

/// A page that saves gets its new numbers in the same answer.
#[tokio::test]
async fn a_change_brings_what_was_asked_for_with_it() {
    let site = Site::new();
    let send = async |method: Method, path: &str, then: &'static str, body: Value| {
        let request = site.request(method, path).header("Michi-Then", then);
        let (status, _, json) = site.ask(request.body(Body::from(body.to_string())).unwrap()).await;
        (status, json)
    };
    let entry = json!({ "activity": "Reading", "title": "雪国", "minutes": 25 });
    let then = "/today /stats/summary?range=week /goals /nowhere /health";
    let (status, both) = send(Method::POST, "/entries", then, entry.clone()).await;
    assert_eq!(status, 201, "{both}");
    assert_eq!(both["answer"]["title"], "雪国");
    let paths: Vec<_> = both["then"].as_object().unwrap().keys().collect();
    assert_eq!(
        paths,
        ["/today", "/stats/summary?range=week", "/goals", "/health"],
        "what isn't there is left out"
    );
    for path in paths {
        assert_eq!(both["then"][path], site.get(path).await, "{path} is as if asked for by itself");
    }
    assert_eq!(both["then"]["/today"]["seconds"], 1500, "the change is in it");

    // A change that is refused says so as ever, and so does everything without the header.
    let (status, refused) = send(Method::POST, "/entries", "/today", json!({ "minutes": -1 })).await;
    assert_eq!(status, 400);
    assert!(refused["error"].is_string() && refused.get("then").is_none(), "{refused}");
    let (_, alone) = site.post("/entries", entry).await;
    assert!(alone["id"].is_string(), "{alone}");
    // Reading brings nothing else.
    let (_, today) = send(Method::GET, "/today", "/goals", Value::Null).await;
    assert!(today["day"].is_string() && today.get("then").is_none(), "{today}");
}

/// The page of a title and its goal know enough of each other to finish it in one call.
#[tokio::test]
async fn a_title_is_finished_on_its_last_day() {
    let site = Site::new();
    let start =
        json!({ "activity": "Reading", "title": "雪国", "start": "2026-12-16T18:00:00Z", "minutes": 30 });
    assert_eq!(site.post("/entries", start).await.0, 201);
    let id = site.get("/titles").await["titles"][0]["id"].as_str().unwrap().to_owned();
    let title = format!("/titles/{id}");
    assert_eq!(site.get(&title).await["plan"], Value::Null);
    let (status, json) =
        site.post("/plans", json!({ "kind": "title", "title_id": id, "to": "2026-12-31" })).await;
    assert!(status < 300, "{json}");
    let plan = site.get("/goals").await["plans"][0].clone();
    assert_eq!(site.get(&title).await["plan"], plan);
    assert_eq!(plan["of_title"]["last_day"], "2026-12-16");
    assert_eq!(plan["of_title"]["status"], Value::Null);

    let (status, json) =
        site.call(Method::PATCH, &title, json!({ "status": "finished", "day": "last" })).await;
    assert_eq!((status, &json["status_day"]), (200, &json!("2026-12-16")), "{json}");
    let (status, _) = site.call(Method::PATCH, &title, json!({ "day": "first" })).await;
    assert_eq!(status, 400);
}
