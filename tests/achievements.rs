//! Achievements: when each was reached, that it stays, and what is new
//! (docs/GOALS.md).

#[path = "common/site.rs"]
mod site;

use std::cell::Cell;

use axum::http::Method;
use chrono::{DateTime, Duration, Utc};
use michi::db;
use michi::model::{Entry, Hidden, Source, new_id};
use serde_json::{Value, json};
use site::Site;

thread_local! {
    /// What the server thinks the time is. Every test has a thread of its own.
    static NOW: Cell<DateTime<Utc>> = const { Cell::new(DateTime::UNIX_EPOCH) };
}

const ANKI: usize = 0;
const NOVEL: usize = 1;
const READING: usize = 2;
const WATCHING: usize = 3;
const LISTENING: usize = 4;
const STUDY: usize = 5;

struct Log(Site);

impl Log {
    fn new() -> Self {
        let mut site = Site::new(false);
        site.0.clock = || NOW.get();
        let log = Self(site);
        log.set_time("2026-12-18T20:00:00Z");
        log
    }

    fn set_time(&self, now: &str) {
        NOW.set(now.parse().unwrap());
    }

    async fn call(&self, method: Method, path: &str, body: Value) -> Value {
        let (status, answer) = self.ask(method, path, body).await;
        assert!(status < 300, "{path}: {status} {answer}");
        answer
    }

    async fn ask(&self, method: Method, path: &str, body: Value) -> (u16, Value) {
        let body = if body.is_null() { vec![] } else { body.to_string().into_bytes() };
        self.0.ask(method, path, "application/json", body).await
    }

    async fn get(&self, path: &str) -> Value {
        self.call(Method::GET, path, Value::Null).await
    }

    async fn add(&self, activity: usize, title: &str, start: &str, minutes: i64) -> String {
        self.add_at(activity, title, start, minutes, 0).await
    }

    /// Adds time where the clock is so many minutes ahead of UTC.
    async fn add_at(&self, activity: usize, title: &str, start: &str, minutes: i64, offset: i32) -> String {
        let start_at: DateTime<Utc> = start.parse().unwrap();
        let mut entry = Entry {
            id: new_id(),
            activity_id: String::new(),
            title: title.into(),
            start_at,
            end_at: Some(start_at + Duration::minutes(minutes)),
            utc_offset_min: offset,
            seconds: Some(minutes as f64 * 60.0),
            chars: 0,
            lines: 0,
            cards_mined: 0,
            source: Source::Added,
            via: None,
            device_id: None,
            detail: None,
            edited: false,
            hidden: Hidden::No,
            source_key: None,
            updated_at: start_at,
        };
        let id = entry.id.clone();
        let add = move |conn: &mut rusqlite::Connection, _| {
            entry.activity_id = db::activities(conn)?[activity].id.clone();
            Ok(db::insert_entry(conn, &entry)?)
        };
        self.0.0.run(add).await.unwrap();
        id
    }

    /// Ten hours on each of so many days.
    async fn ten_hours_a_day(&self, first: &str, days: i64) {
        let first: DateTime<Utc> = format!("{first}T08:00:00Z").parse().unwrap();
        for ahead in 0..days {
            let start = (first + Duration::days(ahead)).to_rfc3339();
            self.add(LISTENING, "", &start, 600).await;
        }
    }

    /// One of them, whether it is earned or not.
    async fn one(&self, key: &str) -> Option<Value> {
        let answer = self.get("/achievements").await;
        let groups = answer["groups"].as_array().unwrap().clone();
        let mut all = groups.iter().flat_map(|group| group["achievements"].as_array().unwrap());
        all.find(|one| one["key"] == key).cloned()
    }

    /// The day it was earned.
    async fn day(&self, key: &str) -> Option<String> {
        self.one(key).await?["day"].as_str().map(str::to_owned)
    }

    async fn new_ones(&self) -> Vec<String> {
        let today = self.get("/today").await;
        let new = today["achievements_new"].as_array().unwrap().iter();
        new.map(|one| one["key"].as_str().unwrap().to_owned()).collect()
    }

    async fn seen(&self, keys: &[&str]) -> (u16, Value) {
        self.ask(Method::POST, "/achievements/seen", json!({ "keys": keys })).await
    }
}

#[tokio::test]
async fn the_past_is_there_at_once_with_its_days_and_is_no_news() {
    let log = Log::new();
    log.ten_hours_a_day("2026-12-05", 13).await;
    // The tenth day of ten hours was yesterday's day before, and that isn't new.
    assert_eq!(log.new_ones().await, [""; 0]);
    let one = log.one("hours:100").await.unwrap();
    assert_eq!((&one["day"], &one["new"]), (&json!("2026-12-14"), &json!(false)));
    assert_eq!(one["name"], "100 hours of Japanese");
    assert_eq!(one.get("text"), None);
    assert_eq!(log.day("moment:long_day").await.as_deref(), Some("2026-12-05"));
    assert_eq!(log.day("listening:50").await.as_deref(), Some("2026-12-09"));
}

#[tokio::test]
async fn one_is_earned_once_and_stays_whatever_happens_to_the_entry() {
    let log = Log::new();
    log.ten_hours_a_day("2026-12-10", 4).await;
    assert_eq!(log.new_ones().await, [""; 0]);
    assert_eq!(log.one("listening:50").await.unwrap()["text"], "40 of 50 hours");

    let id = log.add(LISTENING, "", "2026-12-18T08:00:00Z", 600).await;
    assert_eq!(log.new_ones().await, ["listening:50"]);
    // Asking doesn't make it old, and it is there once.
    assert_eq!(log.new_ones().await, ["listening:50"]);
    let (status, answer) = log.seen(&["listening:50", "listening:200"]).await;
    assert_eq!((status, &answer["field"]), (400, &json!("keys")), "{answer}");
    assert_eq!(log.new_ones().await, ["listening:50"]);
    assert_eq!(log.seen(&["listening:50"]).await, (200, json!({ "achievements_new": [] })));

    let earned = log.one("listening:50").await.unwrap();
    // Corrected, then deleted, and then the time comes a second time.
    log.call(Method::PATCH, &format!("/entries/{id}"), json!({ "minutes": 30 })).await;
    assert_eq!(log.one("listening:50").await.unwrap(), earned);
    log.call(Method::DELETE, &format!("/entries/{id}"), Value::Null).await;
    assert_eq!(log.one("listening:50").await.unwrap(), earned);
    assert_eq!(log.new_ones().await, [""; 0]);
    log.set_time("2026-12-19T20:00:00Z");
    log.add(LISTENING, "", "2026-12-19T08:00:00Z", 600).await;
    assert_eq!(log.new_ones().await, [""; 0]);
    assert_eq!(log.one("listening:50").await.unwrap(), earned);
}

#[tokio::test]
async fn older_history_moves_the_day_back_and_never_announces_it() {
    let log = Log::new();
    log.ten_hours_a_day("2026-12-09", 9).await;
    assert_eq!(log.new_ones().await, [""; 0]);
    log.add(LISTENING, "", "2026-12-18T08:00:00Z", 600).await;
    assert_eq!(log.day("hours:100").await.as_deref(), Some("2026-12-18"));
    // It is a milestone too, and that is said once.
    let today = log.get("/today").await;
    assert_eq!(today["achievements_new"], json!([]));
    assert!(today["milestones_new"].to_string().contains("hours:100"), "{today}");
    // Three days of November arrive.
    log.ten_hours_a_day("2026-11-10", 3).await;
    assert_eq!(log.day("hours:100").await.as_deref(), Some("2026-12-15"));
    // And enough of 2024 for another one, which is found two years late.
    log.ten_hours_a_day("2024-02-01", 40).await;
    assert_eq!(log.day("hours:500").await.as_deref(), Some("2026-12-15"));
    assert_eq!(log.day("listening:200").await.as_deref(), Some("2024-02-20"));
    assert_eq!(log.day("hours:100").await.as_deref(), Some("2024-02-10"));
    assert!(!log.new_ones().await.contains(&"listening:200".to_owned()));
}

#[tokio::test]
async fn a_day_ends_at_four_and_an_early_morning_is_early_where_they_were() {
    let log = Log::new();
    // Until 02:00 is still the day before, and what goes on after 04:00 is the next.
    log.add(READING, "", "2026-12-09T17:00:00Z", 9 * 60).await;
    assert_eq!(log.day("moment:long_day").await.as_deref(), Some("2026-12-09"));
    log.add(READING, "", "2026-12-15T03:59:00Z", 30).await;
    assert_eq!(log.one("moment:early").await.unwrap().get("day"), None);
    // 05:00 in Tokyo is 20:00 of the day before in London.
    log.add_at(READING, "", "2026-12-16T20:00:00Z", 30, 540).await;
    assert_eq!(log.day("moment:early").await.as_deref(), Some("2026-12-17"));
    // In summer it is an hour later in London than in UTC.
    log.add_at(READING, "", "2026-07-01T03:10:00Z", 30, 60).await;
    assert_eq!(log.day("moment:early").await.as_deref(), Some("2026-07-01"));
}

#[tokio::test]
async fn a_running_timer_earns_nothing_until_it_is_stopped() {
    let log = Log::new();
    log.add(READING, "", "2026-12-17T10:00:00Z", 30).await;
    log.new_ones().await;
    log.set_time("2026-12-18T07:00:00Z");
    log.call(Method::POST, "/timer/start", json!({ "activity": "Reading" })).await;
    log.set_time("2026-12-18T16:00:00Z");
    assert_eq!(log.new_ones().await, [""; 0]);
    let one = log.one("moment:long_day").await.unwrap();
    assert_eq!((one.get("day"), &one["text"]), (None, &json!("8 of 8 hours")));
    log.call(Method::POST, "/timer/stop", Value::Null).await;
    assert_eq!(log.new_ones().await, ["moment:long_day"]);
}

#[tokio::test]
async fn what_there_is_nothing_of_isnt_there_and_secrets_have_no_name() {
    let log = Log::new();
    let answer = log.get("/achievements").await;
    let nothing = json!({ "on": true, "earned": 0, "secrets": 0, "latest": [], "nearest": [], "groups": [] });
    assert_eq!(answer, nothing);

    log.add(READING, "こころ", "2026-12-17T10:00:00Z", 30).await;
    let answer = log.get("/achievements").await;
    let text = answer.to_string();
    for absent in
        ["Anki", "kanji", "words", "cards", "watching", "games", "Welcome back", "old friend", "1 January"]
    {
        assert!(!text.contains(absent), "{absent}: {text}");
    }
    assert_eq!((&answer["secrets"], &answer["earned"]), (&json!(3), &json!(1)));
    let first = log.one("first:reading").await.unwrap();
    assert_eq!((&first["title"], &first["day"]), (&json!("こころ"), &json!("2026-12-17")));
    assert!(first["title_id"].is_string());

    // A break of 29 days is none yet.
    log.add(READING, "こころ", "2026-11-17T10:00:00Z", 30).await;
    assert_eq!(log.get("/achievements").await["secrets"], 3);
    log.add(READING, "こころ", "2025-11-01T10:00:00Z", 30).await;
    let answer = log.get("/achievements").await;
    assert_eq!(answer["secrets"], 1);
    assert_eq!(log.day("moment:back").await.as_deref(), Some("2026-11-17"));
    let friend = log.one("moment:old_friend").await.unwrap();
    assert_eq!((&friend["day"], &friend["title"]), (&json!("2026-11-17"), &json!("こころ")));
}

#[tokio::test]
async fn known_cards_and_kanji_can_become_fewer_and_the_achievement_stays() {
    let log = Log::new();
    log.0
        .sql(
            "INSERT INTO anki_days VALUES ('2026-10-01', 200, 150, 900, 0.9, 12, 990, 'x'),
                 ('2026-10-02', 200, 150, 900, 0.9, 12, 1004, 'x'), ('2026-10-24', 200, 150, 900, 0.9, 12, 400, 'x')"
                .into(),
        )
        .await;
    assert_eq!(log.day("known:1000").await.as_deref(), Some("2026-10-02"));
    // The next one says how many there are now.
    assert_eq!(log.one("known:5000").await.unwrap()["text"], "400 of 5,000 cards");
    assert_eq!(log.one("cards:50000").await.unwrap()["text"], "450 of 50,000 cards");
    log.0.sql("DELETE FROM anki_days WHERE day < '2026-10-24'".into()).await;
    assert_eq!(log.day("known:1000").await.as_deref(), Some("2026-10-02"));
}

#[tokio::test]
async fn five_kinds_in_a_day_need_a_minute_each() {
    let log = Log::new();
    for (hour, activity) in [ANKI, NOVEL, READING, WATCHING].into_iter().enumerate() {
        log.add(activity, "", &format!("2026-12-17T{}:00:00Z", 10 + hour), 20).await;
    }
    log.0.sql("UPDATE entries SET seconds = 1200".into()).await;
    log.add(STUDY, "", "2026-12-16T10:00:00Z", 20).await;
    assert_eq!(log.one("moment:five_kinds").await.unwrap()["text"], "4 of 5 activities");
    log.add(STUDY, "", "2026-12-17T18:00:00Z", 1).await;
    assert_eq!(log.day("moment:five_kinds").await.as_deref(), Some("2026-12-17"));
}

#[tokio::test]
async fn a_finished_title_that_was_a_slip_goes_with_its_milestone() {
    let log = Log::new();
    log.add(NOVEL, "Summer Pockets", "2026-12-17T10:00:00Z", 60).await;
    log.new_ones().await;
    let id = log.get("/titles").await["titles"][0]["id"].as_str().unwrap().to_owned();
    let path = format!("/titles/{id}");
    log.call(Method::PATCH, &path, json!({ "status": "finished" })).await;
    let one = log.one("finished:visual_novels").await.unwrap();
    assert_eq!((&one["title"], &one["day"]), (&json!("Summer Pockets"), &json!("2026-12-18")));
    // The milestone says it already.
    assert_eq!(log.new_ones().await, [""; 0]);
    assert_eq!(log.get("/today").await["milestones_new"][0]["name"], "Finished Summer Pockets");

    // Another day for it.
    log.call(Method::PATCH, &path, json!({ "status": "finished", "day": "2026-12-17" })).await;
    assert_eq!(log.day("finished:visual_novels").await.as_deref(), Some("2026-12-17"));
    log.call(Method::PATCH, &path, json!({ "status": "reading" })).await;
    assert_eq!(log.one("finished:visual_novels").await, None);

    // After a day it is no slip any more.
    log.call(Method::PATCH, &path, json!({ "status": "finished" })).await;
    assert!(log.day("finished:visual_novels").await.is_some());
    log.set_time("2026-12-20T20:00:00Z");
    log.call(Method::PATCH, &path, json!({ "status": "reading" })).await;
    assert_eq!(log.day("finished:visual_novels").await.as_deref(), Some("2026-12-18"));
}

#[tokio::test]
async fn while_they_are_hidden_nothing_has_any_and_afterwards_nothing_is_new() {
    let log = Log::new();
    log.ten_hours_a_day("2026-12-05", 9).await;
    log.new_ones().await;
    let show = async |on: bool| {
        let settings = log.call(Method::PATCH, "/settings", json!({ "achievements": on })).await;
        assert_eq!(settings["achievements"], on);
    };
    show(false).await;
    log.add(LISTENING, "", "2026-12-18T08:00:00Z", 600).await;
    assert_eq!(log.new_ones().await, [""; 0]);
    let answer = log.get("/achievements").await;
    assert_eq!((&answer["on"], &answer["earned"], &answer["groups"]), (&json!(false), &json!(0), &json!([])));
    show(true).await;
    assert_eq!(log.new_ones().await, [""; 0]);
    assert_eq!(log.day("hours:100").await.as_deref(), Some("2026-12-18"));
}

#[tokio::test]
async fn the_nearest_ones_never_have_a_streak() {
    let log = Log::new();
    // 29 days in a row, and 290 of the 500 hours.
    log.ten_hours_a_day("2026-11-19", 29).await;
    let answer = log.get("/achievements").await;
    let near: Vec<_> = answer["nearest"].as_array().unwrap().iter().map(|one| &one["key"]).collect();
    assert_eq!(near, ["hours:500", "hours:1000", "hours:2000"]);
    assert_eq!(log.one("streak:30").await.unwrap()["text"], "29 of 30 days");
}

#[tokio::test]
async fn a_wrong_time_zone_that_is_changed_back_leaves_none() {
    let log = Log::new();
    log.add(READING, "", "2026-12-18T10:00:00Z", 60).await;
    log.new_ones().await;
    let zone = async |zone: &str| log.call(Method::PATCH, "/settings", json!({ "time_zone": zone })).await;
    zone("Asia/Tokyo").await;
    // 20:10 in London is 05:10 in Tokyo, where it is the next day.
    log.set_time("2026-12-18T20:50:00Z");
    log.call(
        Method::POST,
        "/entries",
        json!({ "activity": "Reading", "start": "2026-12-18T20:10:00Z", "end": "2026-12-18T20:40:00Z" }),
    )
    .await;
    assert_eq!(log.day("moment:early").await.as_deref(), Some("2026-12-19"));
    zone("Europe/London").await;
    assert_eq!(log.one("moment:early").await.unwrap().get("day"), None);
    assert_eq!(log.new_ones().await, [""; 0]);
}
