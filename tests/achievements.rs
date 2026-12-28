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
    for absent in [
        "Anki",
        "kanji",
        "words",
        "cards",
        "watching",
        "games",
        "visual novels",
        "characters",
        "Welcome back",
        "old friend",
        "1 January",
        "11 November",
        "29 February",
        "midnight",
        "Four titles",
        "on its goal",
        "111",
        "anniversary",
    ] {
        assert!(!text.contains(absent), "{absent}: {text}");
    }
    assert_eq!((&answer["secrets"], &answer["earned"]), (&json!(10), &json!(1)));
    let first = log.one("first:reading").await.unwrap();
    assert_eq!((&first["title"], &first["day"]), (&json!("こころ"), &json!("2026-12-17")));
    assert!(first["title_id"].is_string());

    // A break of 29 days is none yet.
    log.add(READING, "こころ", "2026-11-17T10:00:00Z", 30).await;
    assert_eq!(log.get("/achievements").await["secrets"], 10);
    log.add(READING, "こころ", "2025-11-01T10:00:00Z", 30).await;
    let answer = log.get("/achievements").await;
    assert_eq!(answer["secrets"], 8);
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
    // The milestone says it already. That it took two days, nothing else does.
    assert_eq!(log.new_ones().await, ["finished:week"]);
    assert_eq!(log.get("/today").await["milestones_new"][0]["name"], "Finished Summer Pockets");

    // Another day for it.
    log.call(Method::PATCH, &path, json!({ "status": "finished", "day": "2026-12-17" })).await;
    assert_eq!(log.day("finished:visual_novels").await.as_deref(), Some("2026-12-17"));
    log.call(Method::PATCH, &path, json!({ "status": "reading" })).await;
    assert_eq!(log.one("finished:visual_novels").await, None);
    assert_eq!(log.day("finished:week").await, None);
    assert_eq!(log.new_ones().await, [""; 0]);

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
    assert_eq!(near, ["hours:500", "japan:temples", "hours:1000"]);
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

#[tokio::test]
async fn one_that_a_new_michi_brings_is_there_with_its_day_and_is_no_news() {
    let log = Log::new();
    log.add(READING, "こころ", "2026-12-10T10:00:00Z", 30).await;
    assert_eq!(log.new_ones().await, [""; 0]);
    // The Michi of this morning had fewer in its table, and looks since the first of the month.
    for missing in ["moment:long_day", "moment:hooked"] {
        let less = format!(
            "UPDATE settings SET value = replace(value, '{missing} ', '') WHERE key LIKE '%looked_for'"
        );
        log.0.sql(less).await;
    }
    log.0.sql("UPDATE settings SET value = '2026-12-01' WHERE key = 'achievements_since'".into()).await;
    log.set_time("2026-12-18T22:00:00Z");
    for day in 12..=18 {
        log.add(LISTENING, "こたつ通信局", &format!("2026-12-{day}T13:00:00Z"), 8 * 60).await;
    }
    assert_eq!(log.new_ones().await, ["listening:50"]);
    for (missing, day) in [("moment:long_day", "2026-12-12"), ("moment:hooked", "2026-12-18")] {
        let one = log.one(missing).await.unwrap();
        assert_eq!((&one["day"], &one["new"]), (&json!(day), &json!(false)));
    }
    // From then on it is one like the others.
    log.0.sql("DELETE FROM achievements WHERE key = 'moment:long_day'".into()).await;
    assert_eq!(log.new_ones().await, ["moment:long_day", "listening:50"]);

    // The Michi from before didn't note at all what it looked for.
    log.0
        .sql("DELETE FROM settings WHERE key = 'achievements_looked_for'; DELETE FROM achievements".into())
        .await;
    assert_eq!(log.new_ones().await, [""; 0]);
    assert_eq!(log.day("listening:50").await.as_deref(), Some("2026-12-18"));
}

#[tokio::test]
async fn a_day_of_the_calendar_goes_by_the_clock_where_they_were_and_ends_at_four() {
    let log = Log::new();
    log.add_at(READING, "", "2026-07-08T03:10:00Z", 30, 60).await;
    assert_eq!(log.one("on:star_festival").await.unwrap().get("day"), None, "it was ten past four in London");
    log.add_at(READING, "", "2026-07-08T02:20:00Z", 30, 60).await;
    assert_eq!(log.day("on:star_festival").await.as_deref(), Some("2026-07-07"));
    // 22 February has begun in Tokyo, and in London it hasn't.
    log.add(READING, "", "2026-02-21T20:00:00Z", 30).await;
    assert_eq!(log.day("on:cat_day").await, None);
    log.add_at(READING, "", "2025-02-21T20:00:00Z", 30, 540).await;
    assert_eq!(log.day("on:cat_day").await.as_deref(), Some("2025-02-22"));
    // Of several years it is the first, also if that is found last.
    log.add(READING, "", "2024-11-11T10:00:00Z", 30).await;
    assert_eq!(log.day("on:noodle_day").await.as_deref(), Some("2024-11-11"));
    log.add(READING, "", "2025-03-01T10:00:00Z", 30).await;
    log.add(READING, "", "2025-02-28T10:00:00Z", 30).await;
    assert_eq!(log.day("on:leap_day").await, None);
    log.add(READING, "", "2024-03-01T01:00:00Z", 30).await;
    assert_eq!(log.day("on:leap_day").await.as_deref(), Some("2024-02-29"));
}

#[tokio::test]
async fn with_another_hour_a_day_starts_at_the_night_belongs_to_another_day() {
    let log = Log::new();
    log.call(Method::PATCH, "/settings", json!({ "rollover_hour": 0 })).await;
    log.add(NOVEL, "", "2026-02-22T00:30:00Z", 30).await;
    assert_eq!(log.day("on:cat_day").await.as_deref(), Some("2026-02-22"));
    assert_eq!(log.day("moment:one_more_line").await.as_deref(), Some("2026-02-22"));
}

#[tokio::test]
async fn four_seasons_are_those_of_one_year_and_the_first_day_comes_round() {
    let log = Log::new();
    for day in ["2025-06-05", "2025-10-05", "2025-12-05", "2026-04-05"] {
        log.add(READING, "", &format!("{day}T10:00:00Z"), 30).await;
    }
    assert_eq!(log.one("on:seasons").await.unwrap()["text"], "1 of 4 seasons this year");
    log.add(READING, "", "2026-02-05T10:00:00Z", 30).await;
    log.add(READING, "", "2026-08-31T10:00:00Z", 30).await;
    log.add(READING, "", "2026-06-06T10:00:00Z", 30).await;
    assert_eq!(log.day("on:seasons").await, None, "June and August are one season");
    assert_eq!(log.day("moment:anniversary").await, None);
    log.add(READING, "", "2026-09-01T10:00:00Z", 30).await;
    assert_eq!(log.day("on:seasons").await.as_deref(), Some("2026-09-01"));
    log.add(READING, "", "2026-06-05T10:00:00Z", 30).await;
    assert_eq!(log.day("moment:anniversary").await.as_deref(), Some("2026-06-05"));
}

#[tokio::test]
async fn one_more_line_is_a_novel_or_a_book_after_midnight_where_they_were() {
    let log = Log::new();
    let late = async || log.day("moment:one_more_line").await;
    log.add(NOVEL, "", "2026-12-10T22:00:00Z", 120).await;
    log.add(WATCHING, "", "2026-12-11T00:10:00Z", 60).await;
    // 00:30 in UTC is 01:30 in Berlin and 09:30 in Tokyo.
    log.add_at(READING, "", "2026-12-13T00:30:00Z", 60, 540).await;
    log.add(READING, "", "2026-12-14T04:10:00Z", 60).await;
    assert_eq!(late().await, None);
    // It is still the evening before.
    log.add(READING, "", "2026-12-16T23:30:00Z", 32).await;
    assert_eq!(late().await.as_deref(), Some("2026-12-16"));
    // In summer, midnight in London is 23:00 in UTC.
    log.add_at(NOVEL, "", "2026-07-01T22:55:00Z", 15, 60).await;
    assert_eq!(late().await.as_deref(), Some("2026-07-01"));
}

#[tokio::test]
async fn lunch_breaks_are_five_days_of_the_same_week() {
    let log = Log::new();
    // Thursday to Sunday, and the Monday after.
    for day in 10..=14 {
        log.add(READING, "", &format!("2026-12-{day}T12:40:00Z"), 30).await;
    }
    // One that ends at 12, and one that begins at 1.
    log.add(READING, "", "2026-12-08T11:30:00Z", 30).await;
    log.add(READING, "", "2026-12-09T13:00:00Z", 30).await;
    assert_eq!(log.one("moment:lunch").await.unwrap()["text"], "4 of 5 days");
    // It was lunchtime in Tokyo.
    log.add_at(READING, "", "2026-12-09T03:10:00Z", 20, 540).await;
    assert_eq!(log.day("moment:lunch").await.as_deref(), Some("2026-12-13"));
}

#[tokio::test]
async fn titles_in_a_day_days_in_a_row_and_a_title_within_a_week() {
    let log = Log::new();
    // “Netflix” is no title, and neither is half a minute of one.
    for (hour, title) in ["Show A", "Netflix", "Show B", "こころ"].into_iter().enumerate() {
        log.add(WATCHING, title, &format!("2026-12-01T1{hour}:00:00Z"), 20).await;
    }
    assert_eq!(log.day("moment:hopping").await, None);
    log.add(NOVEL, "Rewrite", "2026-12-01T18:00:00Z", 1).await;
    assert_eq!(log.day("moment:hopping").await.as_deref(), Some("2026-12-01"));

    for day in [2, 3, 4, 5, 6, 8] {
        log.add(NOVEL, "Rewrite", &format!("2026-12-0{day}T10:00:00Z"), 30).await;
    }
    // Another one on the day between doesn't help.
    log.add(NOVEL, "Planetarian", "2026-12-07T10:00:00Z", 30).await;
    assert_eq!(log.one("moment:hooked").await.unwrap()["text"], "6 of 7 days");
    log.add(NOVEL, "Rewrite", "2026-12-08T01:00:00Z", 30).await;
    let hooked = log.one("moment:hooked").await.unwrap();
    assert_eq!((&hooked["day"], &hooked["title"]), (&json!("2026-12-07"), &json!("Rewrite")));

    let titles = log.get("/titles").await;
    let finish = async |name: &str, day: &str| {
        let titles = titles["titles"].as_array().unwrap();
        let id = titles.iter().find(|title| title["title"] == name).unwrap()["id"].as_str().unwrap();
        let body = json!({ "status": "finished", "day": day });
        log.call(Method::PATCH, &format!("/titles/{id}"), body).await;
    };
    assert_eq!(log.one("finished:week").await.unwrap().get("text"), None);
    finish("Rewrite", "2026-12-09").await;
    assert_eq!(log.day("finished:week").await, None, "eight days");
    finish("Planetarian", "2026-12-14").await;
    let quick = log.one("finished:week").await.unwrap();
    assert_eq!((&quick["day"], &quick["title"]), (&json!("2026-12-14"), &json!("Planetarian")));
}

#[tokio::test]
async fn an_exact_number_waits_until_the_day_has_been_over_for_a_day() {
    let log = Log::new();
    log.call(Method::PUT, "/goals", json!({ "goals": [{ "kind": "daily_minutes", "target": 60 }] })).await;
    log.0.sql("UPDATE goals SET effective_from = '2026-12-01'".into()).await;
    let (exactly, same) = ("moment:exactly", "moment:same_digits");
    log.add(READING, "", "2026-12-14T10:00:00Z", 61).await;
    log.add(READING, "", "2026-12-15T10:00:00Z", 59).await;
    log.add(READING, "", "2026-12-17T10:00:00Z", 60).await;
    let cards = async |day: &str, cards: i64| {
        let row = format!("('{day}', 400, {cards}, 900, 0.9, 12, 5, 'x')");
        log.0.sql(format!("INSERT OR REPLACE INTO anki_days VALUES {row}")).await;
    };
    cards("2026-12-14", 112).await;
    cards("2026-12-17", 222).await;
    // Yesterday can still become more: a phone may not have sent all of it.
    assert_eq!((log.day(exactly).await, log.day(same).await), (None, None));
    cards("2026-12-17", 223).await;
    log.add(READING, "", "2026-12-17T20:00:00Z", 5).await;
    log.set_time("2026-12-19T20:00:00Z");
    assert_eq!((log.day(exactly).await, log.day(same).await), (None, None));

    log.add(READING, "", "2026-12-18T10:00:00Z", 60).await;
    cards("2026-12-18", 333).await;
    log.set_time("2026-12-20T03:59:00Z");
    assert_eq!((log.day(exactly).await, log.day(same).await), (None, None));
    log.set_time("2026-12-20T04:00:00Z");
    assert_eq!(log.new_ones().await, [exactly, same]);
    assert_eq!(log.day(exactly).await.as_deref(), Some("2026-12-18"));
    // Then it stays, as every other one does.
    cards("2026-12-18", 334).await;
    assert_eq!(log.day(same).await.as_deref(), Some("2026-12-18"));
}

#[tokio::test]
async fn numbers_of_japan_have_their_day() {
    let log = Log::new();
    log.add(NOVEL, "Rewrite", "2026-01-10T10:00:00Z", 60).await;
    log.add(NOVEL, "Rewrite", "2026-01-12T10:00:00Z", 60).await;
    log.add(NOVEL, "Planetarian", "2026-01-12T12:00:00Z", 119).await;
    assert_eq!(log.one("japan:prefectures").await.unwrap()["text"], "1 of 47 titles");
    assert_eq!(log.one("japan:tower").await.unwrap()["text"], "2 of 634 days");
    assert_eq!(log.one("japan:fuji").await.unwrap()["text"], "3 of 3,776 hours");
    assert_eq!(log.one("japan:temples").await, None, "nothing to listen to");
    assert_eq!(log.one("japan:cranes").await, None, "no card was made");
    let march: DateTime<Utc> = "2026-03-01T10:00:00Z".parse().unwrap();
    for show in 0..46 {
        log.add(WATCHING, &format!("Show {show}"), &(march + Duration::days(show)).to_rfc3339(), 120).await;
    }
    assert_eq!(log.day("japan:prefectures").await.as_deref(), Some("2026-04-15"));

    let first: DateTime<Utc> = "2026-08-01T18:00:00Z".parse().unwrap();
    for ahead in 0..88 {
        log.add(LISTENING, "", &(first + Duration::days(ahead)).to_rfc3339(), 10).await;
    }
    assert_eq!(log.day("japan:kyoto").await.as_deref(), Some("2026-09-22"));
    assert_eq!(log.day("japan:temples").await.as_deref(), Some("2026-10-27"));
    log.0.sql("UPDATE entries SET cards_mined = 12 WHERE start_at >= '2026-08-01'".into()).await;
    // 84 days make 1,008.
    assert_eq!(log.day("japan:cranes").await.as_deref(), Some("2026-10-23"));
}

#[tokio::test]
async fn seven_finished_titles_are_counted_and_a_slip_isnt() {
    let log = Log::new();
    let mut ids = Vec::new();
    for title in 0..7 {
        log.add(NOVEL, &format!("Novel {title}"), &format!("2025-12-1{title}T10:00:00Z"), 30).await;
    }
    log.new_ones().await;
    for title in log.get("/titles").await["titles"].as_array().unwrap() {
        ids.push(title["id"].as_str().unwrap().to_owned());
    }
    let mark = async |id: &str, body: Value| log.call(Method::PATCH, &format!("/titles/{id}"), body).await;
    assert_eq!(log.one("finished:seven").await.unwrap()["text"], "0 of 7 titles");
    for id in &ids[1..] {
        mark(id, json!({ "status": "finished", "day": "2026-02-01" })).await;
    }
    assert_eq!(log.one("finished:seven").await.unwrap()["text"], "6 of 7 titles");
    assert_eq!(log.day("finished:year").await, None);
    mark(&ids[0], json!({ "status": "finished" })).await;
    assert_eq!(log.day("finished:seven").await.as_deref(), Some("2026-12-18"));
    assert_eq!(log.day("finished:year").await.as_deref(), Some("2026-12-18"));
    mark(&ids[0], json!({ "status": "reading" })).await;
    assert_eq!((log.day("finished:seven").await, log.day("finished:year").await), (None, None));

    // After a day it is no slip any more.
    mark(&ids[0], json!({ "status": "finished" })).await;
    assert!(log.day("finished:seven").await.is_some());
    log.set_time("2026-12-20T20:00:00Z");
    mark(&ids[0], json!({ "status": "reading" })).await;
    assert_eq!(log.day("finished:seven").await.as_deref(), Some("2026-12-18"));
    // And another slip takes nothing with it that was there before.
    mark(&ids[0], json!({ "status": "finished" })).await;
    mark(&ids[0], json!({ "status": "reading" })).await;
    assert_eq!(log.day("finished:seven").await.as_deref(), Some("2026-12-18"));
}
