//! What is kept from one call to the next (`src/kept.rs`) is never an old
//! answer, and a long job doesn't hold up the pages (`src/db.rs`).
//!
//! Every answer is compared with that of a Michi that was started just now on
//! the same file, and so has nothing kept.

mod common;
#[path = "common/dictionary.rs"]
mod dictionary;

use std::cell::Cell;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, header};
use chrono::{DateTime, Utc};
use michi::anki::Place;
use michi::api::{self, Anki, App};
use michi::{db, devices};
use rusqlite::Connection;
use serde_json::{Value, json};
use tempfile::TempDir;
use tower::ServiceExt;

thread_local! {
    static NOW: Cell<DateTime<Utc>> = Cell::new("2026-12-18T20:00:00Z".parse().unwrap());
}

fn go_to(time: &str) {
    NOW.set(time.parse().unwrap());
}

/// What the pages ask for, without those about one title.
const READS: &[&str] = &[
    "/today",
    "/days/2026-12-18",
    "/days/2026-12-17",
    "/history?from=2026-12-01&to=2026-12-31",
    "/stats/summary?range=week",
    "/stats/summary?range=all",
    "/stats/series?by=day&from=2026-12-01&to=2026-12-31&titles=50",
    "/stats/speed?by=day&from=2026-12-01&to=2026-12-31",
    "/stats/anki?by=day&from=2026-12-01&to=2026-12-31",
    "/stats/habits?year=2026",
    "/stats/words?by=day&from=2026-12-01&to=2026-12-31",
    "/stats/kanji?by=month",
    "/lines",
    "/kanji?by=grade",
    "/kanji/%E6%97%A5",
    "/titles",
    "/goals",
    "/milestones",
    "/recaps",
    "/wrapped?range=all",
    "/achievements",
    "/activities",
    "/settings",
    "/devices",
    "/anki/cards",
    "/anki/coming",
    "/anki/decks",
    "/anki/note-types",
    "/ingest/status",
    "/health",
];

struct Site {
    app: App,
    file: PathBuf,
    folder: TempDir,
}

impl Site {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("michi.db");
        let mut app = App::new(db::open(&file).unwrap(), "localhost");
        app.clock = || NOW.get();
        Self { app, file, folder }
    }

    async fn ask(app: &App, method: Method, path: &str, body: Option<Value>) -> (u16, Value) {
        let request = Request::builder()
            .method(method)
            .uri(format!("/api/v1{path}"))
            .header(header::HOST, "localhost")
            .header(header::CONTENT_TYPE, "application/json")
            .body(body.map_or(Body::empty(), |body| Body::from(body.to_string())))
            .unwrap();
        let answer = api::router(app.clone()).oneshot(request).await.unwrap();
        let status = answer.status().as_u16();
        let bytes = to_bytes(answer.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    async fn get(&self, path: &str) -> Value {
        let (status, answer) = Self::ask(&self.app, Method::GET, path, None).await;
        assert_eq!(status, 200, "{path}: {answer}");
        answer
    }

    /// Every answer there is.
    async fn all(&self) -> Vec<(String, Value)> {
        let mut paths: Vec<_> = READS.iter().map(|path| (*path).to_owned()).collect();
        for title in self.get("/titles").await["titles"].as_array().unwrap() {
            let id = title["id"].as_str().unwrap();
            paths.extend(["", "/sessions", "/suggestions"].map(|part| format!("/titles/{id}{part}")));
        }
        let mut answers = Vec::new();
        for path in paths {
            let answer = self.get(&path).await;
            answers.push((path, answer));
        }
        answers
    }

    /// Asks for everything twice, and once a Michi that has kept nothing.
    async fn check(&self, after: &str) {
        self.all().await;
        let kept = self.all().await;
        for (path, kept) in kept {
            let mut fresh = App::new(db::open(&self.file).unwrap(), "localhost");
            fresh.clock = self.app.clock;
            fresh.anki.clone_from(&self.app.anki);
            fresh.words.clone_from(&self.app.words);
            let (_, fresh) = Self::ask(&fresh, Method::GET, &path, None).await;
            assert_eq!(kept, fresh, "{path} after {after}");
        }
    }

    /// Changes something, and then nothing may be as it was before.
    async fn change(&self, method: Method, path: &str, body: Value) -> Value {
        // Whatever is kept has to be there to be thrown away.
        self.all().await;
        let what = format!("{method} {path} {body}");
        let (status, answer) = Self::ask(&self.app, method, path, Some(body)).await;
        assert!((200..300).contains(&status), "{what}: {answer}");
        self.check(&what).await;
        answer
    }

    async fn seconds_today(&self) -> i64 {
        self.get("/today").await["seconds"].as_i64().unwrap()
    }
}

fn session(title: &str, start: &str, minutes: i64) -> Value {
    json!({ "activity": "Reading", "title": title, "start": start, "minutes": minutes, "characters": 9000 })
}

fn id(answer: &Value) -> String {
    answer["id"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn nothing_is_an_old_answer_after_a_change() {
    use Method as M;
    let site = Site::new();
    site.check("the start").await;

    let first = site.change(M::POST, "/entries", session("こころ", "2026-12-18T10:00:00Z", 60)).await;
    assert_eq!(site.seconds_today().await, 3600);
    site.change(M::POST, "/entries", session("坊っちゃん", "2026-12-17T10:00:00Z", 50)).await;
    let first = format!("/entries/{}", id(&first));
    site.change(M::PATCH, &first, json!({ "minutes": 90 })).await;
    assert_eq!(site.seconds_today().await, 5400);
    site.change(M::DELETE, &first, json!({})).await;
    assert_eq!(site.seconds_today().await, 0);
    site.change(M::POST, &format!("{first}/restore"), json!({})).await;
    assert_eq!(site.seconds_today().await, 5400);

    let goals = json!({ "goals": [{ "kind": "daily_minutes", "target": 30 }] });
    site.change(M::PUT, "/goals", goals).await;
    assert_eq!(site.get("/today").await["goal"]["reached"], true);
    let plan = json!({ "kind": "characters", "target": 50_000, "to": "2027-01-10" });
    let plan = format!("/plans/{}", id(&site.change(M::POST, "/plans", plan).await));
    site.change(M::PATCH, &plan, json!({ "target": 60_000 })).await;
    site.change(M::DELETE, &plan, json!({})).await;
    let finish = json!({ "kind": "title", "title": "三四郎", "activity": "Reading", "to": "2027-01-10", "length": 90_000 });
    let finish = format!("/plans/{}", id(&site.change(M::POST, "/plans", finish).await));

    let titles = site.get("/titles").await;
    let [one, two] = [0, 1].map(|place| id(&titles["titles"][place]));
    // It turned out to be a title that is there.
    site.change(M::PATCH, &finish, json!({ "title_id": two })).await;
    site.change(M::PUT, "/rest-days", json!({ "from": "2026-12-16" })).await;
    let title = format!("/titles/{one}");
    for said in [
        json!({ "length": 200_000 }),
        json!({ "status": "finished" }),
        json!({ "status": null }),
        json!({ "name": "心" }),
    ] {
        site.change(M::PATCH, &title, said).await;
    }
    site.change(M::POST, &format!("{title}/join"), json!({ "title": two })).await;
    assert_eq!(site.get("/titles").await["titles"].as_array().unwrap().len(), 1);
    site.change(M::POST, &format!("/titles/{two}/split"), json!({})).await;
    site.change(M::PATCH, &format!("{title}/facts"), json!({ "author": "夏目漱石" })).await;
    assert_eq!(site.get(&title).await["facts"]["author"], "夏目漱石");
    site.change(M::POST, &format!("{title}/facts/undo"), json!({})).await;

    let reading = id(&site.get("/activities").await["activities"][2]);
    site.change(M::PATCH, &format!("/activities/{reading}"), json!({ "name": "Books", "colour": 7 })).await;
    let keys: Vec<Value> = site.get("/milestones").await["reached"]
        .as_array()
        .unwrap()
        .iter()
        .map(|milestone| milestone["key"].clone())
        .collect();
    site.change(M::POST, "/milestones/seen", json!({ "keys": keys })).await;
}

#[tokio::test]
async fn nothing_is_an_old_answer_after_a_setting_or_another_time_zone() {
    let site = Site::new();
    // After midnight, so it is on another day with another first hour.
    site.change(Method::POST, "/entries", session("こころ", "2026-12-18T01:00:00Z", 60)).await;
    assert_eq!(site.seconds_today().await, 0);
    site.change(Method::PATCH, "/settings", json!({ "rollover_hour": 0 })).await;
    assert_eq!(site.seconds_today().await, 3600);
    site.change(Method::PATCH, "/settings", json!({ "rollover_hour": 4 })).await;
    site.change(Method::PATCH, "/settings", json!({ "time_zone": "Asia/Tokyo" })).await;
    assert_eq!(site.get("/today").await["day"], "2026-12-19");
    // That was a slip, and is taken back.
    go_to("2026-12-18T21:00:00Z");
    site.change(Method::PATCH, "/settings", json!({ "time_zone": "Europe/London" })).await;
    assert_eq!(site.get("/today").await["day"], "2026-12-18");
    site.change(Method::PATCH, "/settings", json!({ "achievements": false })).await;
}

#[tokio::test]
async fn nothing_is_an_old_answer_after_an_import_or_a_reading_of_anki() {
    let anki = common::three_days();
    let mut site = Site::new();
    let place = Place::Folder(anki.folder().to_owned());
    site.app.anki = Some(Anki { place, copies: site.folder.path().to_owned() });
    let at = |time: &str| time.parse::<DateTime<Utc>>().unwrap().timestamp();
    let line = |id: &str, time: &str| json!({ "id": id, "game_id": "g", "game_name": "Quest", "line_text": "今日は海へ行く。", "timestamp": at(time) });
    let rows = |lines: Vec<Value>| json!({ "rows": lines });
    let morning = vec![line("a", "2026-12-18T10:00:00Z"), line("b", "2026-12-18T10:01:00Z")];
    site.change(Method::POST, "/ingest/gsm", rows(morning)).await;
    let before = site.seconds_today().await;
    assert!(before > 0);
    let more = vec![line("c", "2026-12-18T10:02:00Z"), line("d", "2026-12-18T12:00:00Z")];
    site.change(Method::POST, "/ingest/gsm", rows(more)).await;
    assert!(site.seconds_today().await > before);

    site.change(Method::POST, "/ingest/anki", json!({})).await;
    assert_eq!(site.get("/today").await["cards"], 2);
    anki.card(6, common::MINING, common::REVIEW);
    anki.review("2026-12-18T11:00:00Z", 6, 3, 10, 1);
    site.change(Method::POST, "/ingest/anki", json!({})).await;
    assert_eq!(site.get("/today").await["cards"], 3);
    let deck = format!("/anki/decks/{}", common::MINING);
    site.change(Method::PATCH, &deck, json!({ "counts": false })).await;
    site.change(Method::POST, "/ingest/anki", json!({})).await;
}

#[tokio::test]
async fn nothing_is_an_old_answer_after_new_words() {
    let anki = common::three_days();
    let mut site = Site::new();
    let place = Place::Folder(anki.folder().to_owned());
    site.app.anki = Some(Anki { place, copies: site.folder.path().to_owned() });
    site.app.words = Some(dictionary::path());
    let words =
        async || site.get("/stats/words?by=day&from=2026-12-01&to=2026-12-31").await["new_words"].clone();
    let send = async |id: &str, game: &str, text: &str| {
        let at = "2026-12-18T10:00:00Z".parse::<DateTime<Utc>>().unwrap().timestamp();
        let row = json!({ "id": id, "game_id": game, "game_name": game, "line_text": text, "timestamp": at });
        site.change(Method::POST, "/ingest/gsm", json!({ "rows": [row] })).await;
    };
    send("a", "Quest", "夏の海").await;
    assert_eq!(words().await, 2);
    site.change(Method::PATCH, "/settings", json!({ "keep_lines": true })).await;
    // One of its words is there already, from another work.
    send("b", "Other", "海と雪").await;
    assert_eq!(words().await, 3);
    site.change(Method::POST, "/lines/recount", json!({})).await;
    site.change(Method::POST, "/ingest/anki", json!({})).await;
    // Some of these tables have no numbers for their rows, so SQLite names none.
    let other = db::open(&site.file).unwrap();
    for sql in [
        "UPDATE word_counts SET first_day = '2026-12-02'",
        "UPDATE word_works SET title = title || '!'",
        "REPLACE INTO anki_words (key, known) SELECT key, 1 FROM words",
        "UPDATE anki_words SET known = 1 - known",
        "UPDATE word_days SET chars = chars + 1",
        "DELETE FROM anki_words",
        "DELETE FROM word_counts WHERE word = (SELECT min(word) FROM word_counts)",
    ] {
        site.all().await;
        site.app.run(move |conn, _| Ok(conn.execute_batch(sql)?)).await.unwrap();
        site.check(sql).await;
        other.execute_batch(sql).unwrap();
        site.check(&format!("another program and {sql}")).await;
    }
}

#[tokio::test]
async fn a_day_ends_and_a_timer_goes_on_without_a_change() {
    let site = Site::new();
    site.change(Method::POST, "/entries", session("こころ", "2026-12-18T10:00:00Z", 60)).await;
    go_to("2026-12-19T03:59:59Z");
    assert_eq!(site.get("/today").await["day"], "2026-12-18");
    assert_eq!(site.seconds_today().await, 3600);
    go_to("2026-12-19T04:00:00Z");
    assert_eq!(site.get("/today").await["day"], "2026-12-19");
    assert_eq!(site.seconds_today().await, 0);
    site.check("the end of a day").await;

    site.change(Method::POST, "/timer/start", json!({ "activity": "Reading", "title": "こころ" })).await;
    for (time, seconds) in [("2026-12-19T04:10:00Z", 600), ("2026-12-19T05:00:00Z", 3600)] {
        go_to(time);
        assert_eq!(site.seconds_today().await, seconds);
        site.check("the timer went on").await;
    }
    // Through the night, into the next day.
    go_to("2026-12-20T04:30:00Z");
    assert_eq!(site.seconds_today().await, 1800);
    site.check("the timer ran into the next day").await;
    site.change(Method::POST, "/timer/stop", json!({})).await;
}

#[tokio::test]
async fn what_another_program_writes_is_there_at_once() {
    let site = Site::new();
    site.change(Method::POST, "/entries", session("こころ", "2026-12-18T10:00:00Z", 60)).await;
    let other = db::open(&site.file).unwrap();
    other.execute("UPDATE entries SET chars = 12345", []).unwrap();
    assert_eq!(site.get("/today").await["characters"], 12_345);
    site.check("another program changed an entry").await;
    db::set_setting(&other, "rollover_hour", "12").unwrap();
    assert_eq!(site.seconds_today().await, 0);
    site.check("another program changed a setting").await;
}

#[tokio::test]
async fn what_was_undone_is_never_kept() {
    let site = Site::new();
    site.change(Method::POST, "/entries", session("こころ", "2026-12-18T10:00:00Z", 60)).await;
    let characters = |conn: &michi::kept::Store, now| conn.log(now).unwrap().day(friday()).characters;
    let found = site.app.run(move |conn, now| {
        let before = characters(conn, now);
        let tx = conn.unchecked_transaction()?;
        tx.execute("UPDATE entries SET chars = 1", [])?;
        let within = characters(conn, now);
        tx.rollback()?;
        Ok([before, within, characters(conn, now)])
    });
    assert_eq!(found.await.unwrap(), [9000, 1, 9000]);
    site.check("a change that was undone").await;
}

/// A page can need the log and not the titles, or neither, between two changes.
#[tokio::test]
async fn nothing_is_an_old_answer_if_little_was_asked_for_between_two_changes() {
    let site = Site::new();
    let titles = async || site.get("/titles").await["titles"].as_array().unwrap().len();
    let add = async |title: &str, start: &str| {
        let answer = Site::ask(&site.app, Method::POST, "/entries", Some(session(title, start, 30))).await;
        assert_eq!(answer.0, 201);
    };
    // It changes the database, but nothing that a title comes from.
    let rest = async |day: &str| {
        let answer = Site::ask(&site.app, Method::PUT, "/rest-days", Some(json!({ "from": day }))).await;
        assert_eq!(answer.0, 200);
    };
    add("こころ", "2026-12-18T10:00:00Z").await;
    assert_eq!(titles().await, 1);
    add("坊っちゃん", "2026-12-18T11:00:00Z").await;
    site.get("/history?from=2026-12-01&to=2026-12-31").await;
    rest("2026-12-10").await;
    assert_eq!(titles().await, 2);
    add("三四郎", "2026-12-18T12:00:00Z").await;
    rest("2026-12-11").await;
    site.get("/history?from=2026-12-01&to=2026-12-31").await;
    rest("2026-12-12").await;
    site.get("/history?from=2026-12-01&to=2026-12-31").await;
    assert_eq!(titles().await, 3);
    site.check("little was asked for").await;
}

/// What SQLite does without naming the rows, or by numbering them anew.
#[tokio::test]
async fn nothing_is_an_old_answer_after_what_sqlite_doesnt_tell() {
    let site = Site::new();
    for (n, title) in ["こころ", "坊っちゃん", "三四郎", "それから"].iter().enumerate() {
        let start = format!("2026-12-18T1{n}:00:00Z");
        site.change(Method::POST, "/entries", session(title, &start, 30)).await;
    }
    let steps = [
        // The rows after it move up, so another entry has the number of one before.
        "DELETE FROM entries WHERE title = 'こころ'",
        "VACUUM",
        "UPDATE entries SET chars = 7 WHERE title = '三四郎'",
        // One statement that fails after its first row, and one that is undone.
        "UPDATE OR IGNORE entries SET id = 'the same'",
        "BEGIN; UPDATE entries SET chars = 8; ROLLBACK",
        "BEGIN; UPDATE entries SET chars = 9; SAVEPOINT s; DELETE FROM entries; ROLLBACK TO s; COMMIT",
        "REPLACE INTO entries SELECT * FROM entries",
        // Every row at once, which SQLite does without looking at them.
        "DELETE FROM entries",
    ];
    for sql in steps {
        site.all().await;
        site.app.run(move |conn, _| Ok(conn.execute_batch(sql)?)).await.unwrap();
        site.check(sql).await;
    }
    assert_eq!(site.get("/titles").await["titles"], json!([]));
}

/// More rows than are read one by one.
#[tokio::test]
async fn nothing_is_an_old_answer_after_many_changes() {
    let site = Site::new();
    site.change(Method::POST, "/entries", session("こころ", "2026-12-18T10:00:00Z", 60)).await;
    let add = |count: usize| {
        site.app.run(move |conn, _| {
            let first =
                conn.query_row("SELECT id FROM entries LIMIT 1", [], |row| row.get::<_, String>(0))?;
            let first = db::entry(conn, &first)?.expect("it is there");
            let tx = conn.transaction()?;
            for n in 0..count {
                let id = michi::model::new_id();
                let start_at = first.start_at - chrono::Duration::hours(n as i64);
                let end_at = Some(start_at + chrono::Duration::minutes(40));
                let entry = michi::model::Entry { id, start_at, end_at, source_key: None, ..first.clone() };
                db::insert_entry(&tx, &entry)?;
            }
            tx.commit()?;
            Ok(())
        })
    };
    for count in [499, 500, 501] {
        site.all().await;
        add(count).await.unwrap();
        site.check(&format!("{count} entries more")).await;
    }
}

fn friday() -> chrono::NaiveDate {
    "2026-12-18".parse().unwrap()
}

/// Starts a job that writes an entry and then waits. Sending something ends it.
async fn long_job(site: &Site) -> (tokio::task::JoinHandle<()>, mpsc::Sender<()>) {
    let (began, has_begun) = tokio::sync::oneshot::channel();
    let (end, wait) = mpsc::channel();
    let app = site.app.clone();
    // A clock of its own, since this one is only on the thread of the test.
    let job = tokio::spawn(async move {
        let run = app.job(move |conn, _| {
            let tx = conn.transaction()?;
            tx.execute("UPDATE entries SET chars = 200000", [])?;
            began.send(()).unwrap();
            wait.recv_timeout(Duration::from_secs(60)).expect("somebody ends it");
            tx.commit()?;
            Ok(())
        });
        run.await.unwrap();
    });
    has_begun.await.unwrap();
    (job, end)
}

#[tokio::test]
async fn an_import_doesnt_hold_up_the_pages() {
    let site = Site::new();
    site.change(Method::POST, "/entries", session("こころ", "2026-12-18T10:00:00Z", 60)).await;
    let token = devices::add(&Connection::open(&site.file).unwrap(), "Bot").unwrap();
    let before = site.all().await;

    let (job, end) = long_job(&site).await;
    let meanwhile = tokio::time::timeout(Duration::from_secs(30), site.all()).await;
    // Everything is as it was, also what isn't kept.
    assert_eq!(meanwhile.expect("no page waits for the import"), before);
    // A bot asks with a token, and when it was seen last can't be noted now.
    let request = Request::get("/api/v1/today")
        .header(header::HOST, "localhost")
        .header(header::AUTHORIZATION, format!("Bearer {token}"))
        .body(Body::empty())
        .unwrap();
    let answer =
        tokio::time::timeout(Duration::from_secs(30), api::router(site.app.clone()).oneshot(request));
    assert_eq!(answer.await.expect("nor does a bot").unwrap().status(), 200);

    // A change waits for its turn, and isn't lost.
    let app = site.app.clone();
    let change = tokio::spawn(async move {
        let title = session("坊っちゃん", "2026-12-18T12:00:00Z", 30);
        Site::ask(&app, Method::POST, "/entries", Some(title)).await
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(!change.is_finished());
    end.send(()).unwrap();
    job.await.unwrap();
    assert_eq!(change.await.unwrap().0, 201);
    assert_eq!(site.get("/today").await["characters"], 209_000);
    site.check("an import").await;
}

#[tokio::test]
async fn what_is_reached_during_an_import_is_noted_after_it() {
    let site = Site::new();
    site.get("/today").await;
    site.app
        .run(|conn, now| {
            let start: DateTime<Utc> = "2026-12-18T01:00:00Z".parse().unwrap();
            let fields = json!({ "activity": "Reading", "title": "こころ", "start": start, "minutes": 700 });
            michi::entries::add(conn, now, None, michi::fields::Fields::from_item(fields, "entry")?)?;
            Ok(())
        })
        .await
        .unwrap();
    let (job, end) = long_job(&site).await;
    assert_eq!(site.get("/today").await["milestones_new"], json!([]));
    end.send(()).unwrap();
    job.await.unwrap();
    let new = site.get("/today").await["milestones_new"].clone();
    assert!(new.as_array().unwrap().iter().any(|milestone| milestone["key"] == "hours:10"), "{new}");
}

#[tokio::test]
async fn a_job_that_fails_ends_too() {
    let site = Site::new();
    let failed = site.app.job(|conn, _| -> michi::error::Result<()> {
        conn.execute("INSERT INTO nowhere VALUES (1)", [])?;
        Ok(())
    });
    assert!(failed.await.is_err());
    let broken = site.app.job(|_, _| -> michi::error::Result<()> { panic!("a bug") });
    assert!(broken.await.is_err());
    let broken = site.app.look(|_, _| -> michi::error::Result<()> { panic!("a bug") });
    assert!(broken.await.is_err());
    site.change(Method::POST, "/entries", session("こころ", "2026-12-18T10:00:00Z", 60)).await;
}
