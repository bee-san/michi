//! Reading Anki, from the locked collection to what a device is told. The
//! rules for known cards and sittings have their own tests in
//! src/anki/history.rs.

mod common;

use std::path::Path;
use std::process::Command;
use std::time::Duration;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, header};
use chrono::{DateTime, Utc};
use common::{Collection, HISTORY, MINING, REVIEW, three_days};
use michi::anki::Place;
use michi::api::{self, Anki, App};
use michi::{anki, db, devices};
use rusqlite::types::Value as Cell;
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use tempfile::TempDir;
use tower::ServiceExt;

/// More of a card than the other tests need.
impl Collection {
    /// Adds a card made at a time, with a note and its tags. `due` counts days
    /// from 10 December 2026, when the collection was made.
    pub fn made(&self, at: &str, deck: i64, state: (i64, i64), interval: i64, due: i64, tags: &str) -> i64 {
        let id = at.parse::<DateTime<Utc>>().unwrap().timestamp_millis();
        let (kind, queue) = state;
        self.conn
            .execute(
                "INSERT INTO cards VALUES (?1, ?1, ?2, 0, 0, 0, ?3, ?4, ?5, ?6, 0, 0, 0, 0, 0, 0, 0, '')",
                params![id, deck, kind, queue, due, interval],
            )
            .unwrap();
        self.conn
            .execute(
                "INSERT INTO notes VALUES (?1, '', 1, 0, 0, ?2, 'a secret word', '', 0, 0, '')",
                params![id, tags],
            )
            .unwrap();
        id
    }

    /// Says when the collection was made, at 01:00 in Tokyo: 9 December in UTC.
    pub fn made_in_tokyo(&self) {
        let at = "2026-12-09T16:00:00Z".parse::<DateTime<Utc>>().unwrap().timestamp();
        self.conn
            .execute("INSERT INTO col VALUES (1, ?1, 0, 0, 18, 0, 0, 0, '', '', '', '', '')", [at])
            .unwrap();
        self.conn
            .execute("INSERT INTO config VALUES ('creationOffset', 0, 0, CAST('-540' AS BLOB))", [])
            .unwrap();
    }

    /// The same as `review`, with the interval before and after. Below zero is
    /// in seconds.
    pub fn answer(&self, at: &str, card: i64, rating: i64, kind: i64, (before, after): (i64, i64)) {
        self.review(at, card, rating, 10, kind);
        self.conn
            .execute(
                "UPDATE revlog SET lastIvl = ?1, ivl = ?2 WHERE id = (SELECT max(id) FROM revlog)",
                params![before, after],
            )
            .unwrap();
    }
}

/// Friday 18 December 2026, 20:00 in London.
fn friday() -> DateTime<Utc> {
    "2026-12-18T20:00:00Z".parse().unwrap()
}

struct Site {
    app: App,
    token: String,
    copies: TempDir,
}

impl Site {
    fn new(collection: &Path) -> Self {
        let mut conn = Connection::open_in_memory().unwrap();
        db::prepare(&mut conn).unwrap();
        let token = devices::add(&conn, "Pixel").unwrap();
        let copies = tempfile::tempdir().unwrap();
        let mut app = App::new(conn, "michi.example");
        app.clock = friday;
        app.anki =
            Some(Anki { place: Place::Folder(collection.to_owned()), copies: copies.path().to_owned() });
        Self { app, token, copies }
    }

    async fn call(&self, method: Method, path: &str, body: Value) -> (u16, Value) {
        let body = if body.is_null() { Body::empty() } else { Body::from(body.to_string()) };
        let request = Request::builder()
            .method(method)
            .uri(format!("/api/v1{path}"))
            .header(header::HOST, "michi.example")
            .header(header::AUTHORIZATION, format!("Bearer {}", self.token))
            .body(body)
            .unwrap();
        let response = api::router(self.app.clone()).oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        (status, serde_json::from_slice(&to_bytes(response.into_body(), 1 << 20).await.unwrap()).unwrap())
    }

    async fn get(&self, path: &str) -> Value {
        self.call(Method::GET, path, Value::Null).await.1
    }

    /// `POST /ingest/anki` without a body. Gives (added, updated, skipped).
    async fn sync(&self) -> (i64, i64, i64) {
        let (status, json) = self.call(Method::POST, "/ingest/anki", Value::Null).await;
        assert_eq!((status, &json["problems"]), (200, &json!([])), "{json}");
        let number = |name: &str| json[name].as_i64().unwrap();
        (number("added"), number("updated"), number("skipped"))
    }

    async fn status(&self) -> Value {
        self.get("/ingest/status").await["sources"][0].clone()
    }

    async fn sql(&self, sql: &'static str) {
        self.app.run(move |conn, _| Ok(conn.execute_batch(sql)?)).await.unwrap();
    }

    /// Every row a question has.
    async fn rows(&self, sql: &'static str) -> Vec<Vec<Cell>> {
        self.app
            .run(move |conn, _| {
                let mut statement = conn.prepare(sql)?;
                let columns = statement.column_count();
                let rows = statement
                    .query_map([], |row| (0..columns).map(|column| row.get(column)).collect())?
                    .collect::<rusqlite::Result<_>>()?;
                Ok(rows)
            })
            .await
            .unwrap()
    }

    /// day, reviews, cards, seconds, retention, new cards, known cards.
    async fn days(&self) -> Vec<(String, i64, i64, f64, f64, i64, i64)> {
        self.app
            .run(|conn, _| {
                let days = conn
                    .prepare(
                        "SELECT day, reviews, cards, seconds, retention, new_cards, known_cards
                         FROM anki_days ORDER BY day",
                    )?
                    .query_map([], |row| row.try_into())?
                    .collect::<rusqlite::Result<_>>()?;
                Ok(days)
            })
            .await
            .unwrap()
    }

    /// The days on which the number of known cards changed.
    async fn net(&self) -> Vec<(String, i64)> {
        self.app
            .run(|conn, _| {
                let net = conn
                    .prepare("SELECT day, net FROM anki_known ORDER BY day")?
                    .query_map([], |row| row.try_into())?
                    .collect::<rusqlite::Result<_>>()?;
                Ok(net)
            })
            .await
            .unwrap()
    }
}

#[tokio::test]
async fn each_day_has_its_reviews_retention_new_and_known_cards() {
    let anki = three_days();
    let site = Site::new(anki.folder());
    assert_eq!(site.sync().await, (4, 0, 0));
    assert_eq!(
        site.days().await,
        [
            // Known: only card 1. Card 2 was missed at first, 3 is suspended, 99 is deleted.
            ("2026-12-16".into(), 5, 4, 50.0, 0.8, 4, 1),
            // Card 1 is lost again. Card 2 was right once only.
            ("2026-12-17".into(), 2, 2, 15.0, 0.0, 0, 0),
            // Card 2 was right on its last two days.
            ("2026-12-18".into(), 2, 2, 20.0, 1.0, 0, 1),
        ]
    );
    let net = [("2026-12-16", 1), ("2026-12-17", -1), ("2026-12-18", 1)];
    assert_eq!(site.net().await, net.map(|(day, net)| (day.to_owned(), net)));

    // Time comes from the log, so the reviews are in there too.
    let today = site.get("/today").await;
    assert_eq!((&today["seconds"], &today["cards"]), (&json!(20), &json!(2)));
    assert_eq!(
        (&today["entries"][0]["activity"], &today["entries"][0]["source"]),
        (&json!("Anki"), &json!("anki"))
    );
    assert_eq!(site.get("/days/2026-12-17").await["seconds"], 15);

    let status = site.status().await;
    assert_eq!((&status["source"], &status["status"]), (&json!("anki"), &json!("ok")));
    assert_eq!(status["detail"], "9 reviews on 3 days, the last one on 2026-12-18. 1 card known.");
    assert_eq!((&status["last_run"]["ok"], &status["last_run"]["added"]), (&json!(true), &json!(4)));
}

#[tokio::test]
async fn cards_notes_and_decks_are_counted_as_they_are_now() {
    let anki = three_days();
    // In a filtered deck for now. It still belongs to its own.
    anki.conn.execute("UPDATE cards SET odid = did, did = 300 WHERE id = 5", []).unwrap();
    let site = Site::new(anki.folder());
    site.sync().await;
    let numbers = |numbers: &[i64]| numbers.iter().map(|number| Cell::Integer(*number)).collect::<Vec<_>>();
    let counts = "SELECT notes, new, learning, review, suspended FROM anki_counts WHERE day = '2026-12-18'";
    assert_eq!(site.rows(counts).await, [numbers(&[5, 1, 1, 2, 1])]);
    let decks = site.app.run(|conn, _| Ok(anki::decks(conn)?)).await.unwrap();
    let decks: Vec<_> = decks.iter().map(|deck| (deck.id, deck.name.as_str(), deck.cards)).collect();
    assert_eq!(decks, [(MINING, "Japanese::Mining", 4), (HISTORY, "歴史", 1)]);
}

#[tokio::test]
async fn a_day_starts_at_four_in_the_morning_where_they_are() {
    let anki = Collection::new();
    for (time, card) in [
        // Winter: London is on UTC.
        ("2026-01-10T03:59:59Z", 1),
        ("2026-01-10T04:00:00Z", 2),
        // Summer: one hour ahead.
        ("2026-07-10T02:30:00Z", 3),
        ("2026-07-10T03:00:00Z", 4),
    ] {
        anki.card(card, MINING, REVIEW);
        anki.review(time, card, 3, 5, 0);
    }
    let site = Site::new(anki.folder());
    site.sync().await;
    let days: Vec<_> = site.days().await.into_iter().map(|day| (day.0, day.1)).collect();
    let expected = ["2026-01-09", "2026-01-10", "2026-07-09", "2026-07-10"];
    assert_eq!(days, expected.map(|day| (day.to_owned(), 1)));
}

#[tokio::test]
async fn a_look_that_does_not_reschedule_is_a_review_but_no_test_of_the_card() {
    let anki = Collection::new();
    anki.card(1, MINING, REVIEW);
    anki.review("2026-12-18T10:00:10Z", 1, 3, 10, 3);
    anki.conn.execute("UPDATE revlog SET factor = 0", []).unwrap();
    let site = Site::new(anki.folder());
    site.sync().await;
    assert_eq!(site.days().await, [("2026-12-18".into(), 1, 1, 10.0, 1.0, 0, 0)]);
}

#[tokio::test]
async fn reading_again_changes_nothing() {
    let anki = three_days();
    let site = Site::new(anki.folder());
    // A day the collection says nothing about, from an earlier one.
    site.sql(
        "INSERT INTO anki_days VALUES ('2024-05-01', 7, 7, 70, 1, 7, 7, '');
         INSERT INTO anki_known VALUES ('2024-05-01', 7)",
    )
    .await;
    site.sync().await;
    let everything = [
        "SELECT * FROM anki_days ORDER BY day",
        "SELECT * FROM anki_known ORDER BY day",
        "SELECT * FROM entries ORDER BY start_at",
    ];
    let mut before = Vec::new();
    for table in everything {
        before.push(site.rows(table).await);
    }
    assert_eq!((before[0].len(), before[1].len(), before[2].len()), (4, 4, 4));

    assert_eq!(site.sync().await, (0, 0, 4));
    for (table, before) in everything.iter().zip(before) {
        assert_eq!(site.rows(table).await, before, "{table}");
    }
    assert_eq!(site.rows("SELECT id FROM ingest_runs").await.len(), 2);
    // No copy stays behind.
    assert_eq!(site.copies.path().read_dir().unwrap().count(), 0);
}

#[tokio::test]
async fn new_rows_in_the_wal_are_read_while_the_collection_is_locked() {
    let anki = three_days();
    let file = anki.folder().join("collection.anki2");
    // This is why Michi copies the files.
    let error = Connection::open(&file)
        .unwrap()
        .query_row("SELECT count(*) FROM revlog", [], |row| row.get::<_, i64>(0))
        .unwrap_err();
    assert_eq!(error.sqlite_error_code(), Some(rusqlite::ErrorCode::DatabaseBusy), "{error}");
    // The main file alone has none of the reviews.
    let alone = tempfile::tempdir().unwrap();
    std::fs::copy(&file, alone.path().join("collection.anki2")).unwrap();
    let place = Place::Folder(alone.path().to_owned());
    let copy = place.copy(alone.path(), None).unwrap().unwrap();
    assert_eq!(anki::Collection::read(&copy.file(), &anki::Chosen::new()).unwrap().answers.len(), 0);

    // In the middle of a write: what isn't finished doesn't count yet.
    anki.conn.execute_batch("BEGIN IMMEDIATE").unwrap();
    anki.review("2026-12-18T11:00:00Z", 1, 3, 10, 1);
    let site = Site::new(anki.folder());
    site.sync().await;
    assert_eq!(site.days().await.last().unwrap().1, 2);
    anki.conn.execute_batch("COMMIT").unwrap();
    assert_eq!(site.sync().await, (1, 0, 4));
    assert_eq!(site.days().await.last().unwrap().1, 3);
}

#[tokio::test]
async fn michi_leaves_the_collection_as_it_is() {
    let anki = three_days();
    let look = || {
        let mut files: Vec<_> = anki
            .folder()
            .read_dir()
            .unwrap()
            .map(|file| file.unwrap().path())
            .map(|path| (path.metadata().unwrap().modified().unwrap(), std::fs::read(&path).unwrap(), path))
            .collect();
        files.sort_by(|a, b| a.2.cmp(&b.2));
        files
    };
    let before = look();
    assert_eq!(before.len(), 2);
    Site::new(anki.folder()).sync().await;
    assert!(look() == before);
}

#[tokio::test]
async fn an_empty_collection_is_no_error_and_takes_nothing_away() {
    let full = three_days();
    let mut site = Site::new(full.folder());
    site.sync().await;
    let empty = Collection::new();
    site.app.anki.as_mut().unwrap().place = Place::Folder(empty.folder().to_owned());
    assert_eq!(site.sync().await, (0, 0, 0));
    assert_eq!(site.status().await["status"], "ok");
    assert_eq!(site.status().await["detail"], "0 reviews; collection has no review history yet.");
    assert_eq!(site.days().await.len(), 3);
    assert_eq!(site.get("/today").await["seconds"], 20);
}

#[tokio::test]
async fn a_sitting_grows_and_what_they_changed_stays() {
    let anki = three_days();
    let site = Site::new(anki.folder());
    site.sync().await;
    let entry = site.get("/today").await["entries"][0].clone();
    let path = format!("/entries/{}", entry["id"].as_str().unwrap());

    // More reviews in the same sitting, one of them before the first: a phone
    // that synced later.
    anki.review("2026-12-18T09:59:50Z", 5, 3, 10, 0);
    anki.review("2026-12-18T10:00:30Z", 5, 3, 10, 0);
    assert_eq!(site.sync().await, (0, 1, 3));
    let today = site.get("/today").await;
    assert_eq!((&today["entries"][0]["id"], &today["seconds"]), (&entry["id"], &json!(40)));

    let (status, _) = site.call(Method::PATCH, &path, json!({ "title": "Mining" })).await;
    assert_eq!(status, 200);
    anki.review("2026-12-18T10:00:40Z", 5, 3, 10, 0);
    assert_eq!(site.sync().await, (0, 0, 4));
    let today = site.get("/today").await;
    assert_eq!((&today["entries"][0]["title"], &today["seconds"]), (&json!("Mining"), &json!(40)));
    assert_eq!(today["entries"].as_array().unwrap().len(), 1);

    site.call(Method::DELETE, &path, Value::Null).await;
    assert_eq!(site.sync().await, (0, 0, 4));
    assert_eq!(site.get("/today").await["seconds"], 0);
}

#[tokio::test]
async fn two_sittings_that_become_one_count_once() {
    let anki = Collection::new();
    anki.card(1, MINING, REVIEW);
    anki.review("2026-12-18T10:00:00Z", 1, 3, 10, 1);
    anki.review("2026-12-18T10:08:00Z", 1, 3, 10, 1);
    let site = Site::new(anki.folder());
    assert_eq!(site.sync().await, (2, 0, 0));
    anki.review("2026-12-18T10:04:00Z", 1, 3, 10, 1);
    // One grows and the other goes.
    assert_eq!(site.sync().await, (0, 2, 0));
    let today = site.get("/today").await;
    assert_eq!((today["entries"].as_array().unwrap().len(), &today["seconds"]), (1, &json!(30)));
}

#[tokio::test]
async fn a_deck_that_is_left_out_does_not_count_until_it_does_again() {
    let anki = three_days();
    anki.review("2026-12-18T15:00:00Z", 5, 3, 60, 0);
    let site = Site::new(anki.folder());
    site.sync().await;
    let all = site.days().await;
    assert_eq!((all[2].1, all[2].6), (3, 2));

    let count = async |counts: bool| {
        site.app.run(move |conn, _| Ok(anki::count_deck(conn, HISTORY, counts)?)).await.unwrap();
        // The collection is the same, but what counts isn't.
        assert!(site.app.read_anki(false, None).await.unwrap().is_some());
    };
    count(false).await;
    assert_eq!(site.days().await[2], ("2026-12-18".into(), 2, 2, 20.0, 1.0, 0, 1));
    assert_eq!(site.get("/today").await["seconds"], 20);
    count(true).await;
    assert_eq!(site.days().await, all);
    assert_eq!(site.get("/today").await["seconds"], 80);
}

#[tokio::test]
async fn a_collection_that_cannot_be_read_is_an_error_that_says_what_to_do() {
    let anki = three_days();
    let mut site = Site::new(anki.folder());
    site.sync().await;
    let nowhere = tempfile::tempdir().unwrap();
    let anki_at = |folder: &Path| Place::Folder(folder.to_owned());
    site.app.anki.as_mut().unwrap().place = anki_at(nowhere.path());
    let (code, json) = site.call(Method::POST, "/ingest/anki", Value::Null).await;
    assert_eq!(code, 502, "{json}");
    let status = site.status().await;
    assert_eq!((&status["status"], &status["detail"]), (&json!("error"), &json["error"]));
    assert_eq!((&status["last_run"]["ok"], &status["last_run"]["error"]), (&json!(false), &json["error"]));

    // Another kind of file, and nothing that was there is gone.
    std::fs::write(nowhere.path().join("collection.anki2"), "hello").unwrap();
    assert_eq!(site.call(Method::POST, "/ingest/anki", Value::Null).await.0, 502);
    assert_eq!(site.days().await.len(), 3);

    // After an error the next look reads it, also if it hasn't changed.
    site.app.anki.as_mut().unwrap().place = anki_at(anki.folder());
    assert!(site.app.read_anki(false, None).await.unwrap().is_some());
    assert_eq!(site.status().await["status"], "ok");

    // A device doesn't get to choose the collection.
    let (code, json) = site.call(Method::POST, "/ingest/anki", json!({ "rows": [] })).await;
    assert_eq!(code, 400, "{json}");
    assert_eq!(site.call(Method::POST, "/ingest/anki", json!({ "path": "/etc" })).await.1["field"], "path");
    site.app.anki = None;
    assert_eq!(site.call(Method::POST, "/ingest/anki", Value::Null).await.0, 501);
}

#[tokio::test]
async fn michi_keeps_looking_and_reads_only_what_changed() {
    let anki = Collection::new();
    anki.card(1, MINING, REVIEW);
    let site = Site::new(anki.folder());
    let looking = tokio::spawn(site.app.clone().keep_reading_anki(Duration::from_millis(20)));
    let wait_for_days = async |days: usize| {
        for _ in 0..500 {
            if site.status().await["status"] == "ok" && site.days().await.len() == days {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("{days} days never came");
    };
    wait_for_days(0).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(site.rows("SELECT id FROM ingest_runs").await.len(), 1);

    anki.review("2026-12-18T10:00:00Z", 1, 3, 10, 0);
    wait_for_days(1).await;
    let runs = site.rows("SELECT id FROM ingest_runs").await.len();
    assert_eq!(runs, 2);
    looking.abort();
}

/// Runs the program itself, the way a server does.
fn michi(db: &Path, collection: &Path, arguments: &[&str]) -> (bool, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_michi"))
        .args(arguments)
        .env("MICHI_DB", db)
        .env("MICHI_ANKI_DIR", collection)
        .env_remove("RUST_LOG")
        .output()
        .unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (output.status.success(), text(output.stdout), text(output.stderr))
}

#[test]
fn the_command_line_reads_anki_and_chooses_decks() {
    let folder = tempfile::tempdir().unwrap();
    let db = folder.path().join("michi.db");
    let empty = Collection::new();
    let (ok, said, _) = michi(&db, empty.folder(), &["anki", "sync"]);
    assert!(ok);
    assert_eq!(
        said,
        "0 reviews; collection has no review history yet.\nSittings: 0 added, 0 updated, 0 as before.\n"
    );

    let anki = three_days();
    let (ok, said, _) = michi(&db, anki.folder(), &["anki", "sync"]);
    assert!(ok && said.starts_with("9 reviews on 3 days"), "{said}");
    assert!(michi(&db, anki.folder(), &["anki", "skip", "歴史"]).0);
    let (_, said, _) = michi(&db, anki.folder(), &["anki", "decks"]);
    assert_eq!(said, "Counts    Cards  Deck\nyes           4  Japanese::Mining\nno            1  歴史\n");
    let (ok, _, error) = michi(&db, anki.folder(), &["anki", "skip", "Klingon"]);
    assert!(!ok && error.contains("michi anki decks"), "{error}");
    let (ok, _, error) = michi(&db, folder.path(), &["anki", "sync"]);
    assert!(!ok && error.contains("Check that the server is running"), "{error}");
}

#[tokio::test]
async fn a_day_with_only_a_deck_that_doesnt_count_still_was_read() {
    let anki = Collection::new();
    anki.card(1, HISTORY, REVIEW);
    anki.review("2026-12-18T10:00:10Z", 1, 3, 10, 1);
    let site = Site::new(anki.folder());
    site.app.run(|conn, _| Ok(anki::count_deck(conn, HISTORY, false)?)).await.unwrap();
    // Tidepool saw the same reviews, and doesn't know which decks count.
    let row = json!({ "id": "t", "activity": "Anki", "source": "anki", "source_key": "anki:1",
        "start_at": "2026-12-18T10:00:00Z", "end_at": "2026-12-18T10:10:00Z" });
    let (status, json) = site.call(Method::POST, "/ingest/tidepool", json!({ "rows": [row] })).await;
    assert_eq!((status, &json["added"]), (200, &json!(1)), "{json}");
    assert_eq!(site.get("/today").await["seconds"], 600);
    site.sync().await;
    assert_eq!(site.get("/today").await["seconds"], 0);
}

#[tokio::test]
async fn retention_counts_what_was_due_and_the_old_number_stays() {
    let anki = Collection::new();
    anki.card(1, MINING, REVIEW);
    // Learned, missed after a day, relearned, and right after another day.
    anki.answer("2026-12-15T10:00:00Z", 1, 1, 0, (-60, -60));
    anki.answer("2026-12-15T10:05:00Z", 1, 3, 0, (-60, 1));
    anki.answer("2026-12-16T10:00:00Z", 1, 1, 1, (1, -600));
    anki.answer("2026-12-16T10:10:00Z", 1, 3, 2, (-600, 1));
    anki.answer("2026-12-17T10:00:00Z", 1, 2, 1, (1, 4));
    // Learning steps of a day and more are due as well, and a look isn't.
    anki.answer("2026-12-18T10:00:00Z", 1, 3, 0, (-90_000, 4));
    anki.answer("2026-12-18T10:10:00Z", 1, 1, 3, (4, 4));
    anki.conn.execute("UPDATE revlog SET factor = 0 WHERE type = 3", []).unwrap();
    let site = Site::new(anki.folder());
    site.sync().await;
    let answer = site.get("/stats/anki?from=2026-12-15&to=2026-12-18").await;
    let of = |name: &str| -> Vec<Value> {
        answer["rows"].as_array().unwrap().iter().map(|row| row[name].clone()).collect()
    };
    assert_eq!(
        (of("due"), of("remembered")),
        (vec![0.into(), 1.into(), 1.into(), 1.into()], vec![0.into(), 0.into(), 1.into(), 1.into()])
    );
    // Three answers are too few to say anything.
    assert_eq!(
        (&answer["due"], &answer["retention"], &answer["text"]),
        (&json!(3), &Value::Null, &Value::Null)
    );
    assert_eq!(site.days().await.iter().map(|day| day.4).collect::<Vec<_>>(), [0.5, 0.5, 0.0, 0.5]);
}

#[tokio::test]
async fn enough_answers_make_a_sentence() {
    let anki = Collection::new();
    for card in 1..=60 {
        anki.card(card, MINING, REVIEW);
        let day = if card <= 25 { 17 } else { 18 };
        let rating = if card % 5 == 0 { 1 } else { 3 };
        anki.answer(&format!("2026-12-{day}T10:{:02}:30Z", card % 60), card, rating, 1, (5, 9));
    }
    let site = Site::new(anki.folder());
    site.sync().await;
    let answer = site.get("/stats/anki?from=2026-12-17&to=2026-12-18").await;
    assert_eq!(
        (&answer["due"], &answer["remembered"], &answer["retention"]),
        (&json!(60), &json!(48), &json!(80))
    );
    assert_eq!(
        answer["text"],
        "Of 100 cards that came back after a day or more, 80 were remembered right away."
    );
    assert_eq!((&answer["seconds"], &answer["seconds_a_card"]), (&json!(600), &json!(10.0)));
    assert_eq!(
        (&answer["rows"][0]["retention"], &answer["rows"][0]["retention_trend"]),
        (&json!(80), &Value::Null)
    );
    // 25 are enough for a day, and not for a week.
    let answer = site.get("/stats/anki?by=week&from=2026-12-07&to=2026-12-17").await;
    assert_eq!((&answer["rows"][1]["due"], &answer["rows"][1]["retention"]), (&json!(25), &Value::Null));
}

/// Twelve cards are known on the 15th, eleven of them are set back to new on the
/// 17th, and one of those is right again on the 18th.
#[tokio::test]
async fn cards_that_were_set_back_were_known_until_then() {
    let anki = Collection::new();
    let cards: Vec<i64> = (10..22)
        .map(|second| {
            let state = if second < 12 { REVIEW } else { common::NEW };
            anki.made(&format!("2026-12-15T10:00:{second}Z"), MINING, state, 3, 20, "")
        })
        .collect();
    for (second, card) in (10..).zip(&cards) {
        anki.answer(&format!("2026-12-15T12:00:{second}Z"), *card, 3, 0, (-600, 3));
    }
    anki.answer("2026-12-17T12:00:00Z", cards[0], 3, 1, (3, 9));
    for (second, card) in (10..).zip(&cards[1..]) {
        anki.answer(&format!("2026-12-17T13:00:{second}Z"), *card, 0, 4, (3, 0));
    }
    anki.answer("2026-12-18T12:00:00Z", cards[1], 3, 0, (-600, 3));
    let site = Site::new(anki.folder());
    site.sync().await;
    let answer = site.get("/stats/series?by=day&from=2026-12-14&to=2026-12-18").await;
    let rows: Vec<_> = answer["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| (row["known_cards"].as_i64(), row["cards_reset"].as_bool().unwrap()))
        .collect();
    assert_eq!(
        rows,
        [(None, false), (Some(12), false), (Some(12), false), (Some(1), true), (Some(2), false)]
    );
    let month = site.get("/stats/series?by=month&from=2026-12-01&to=2026-12-31").await;
    assert_eq!(month["rows"][0]["cards_reset"], true);
}

#[tokio::test]
async fn the_cards_say_where_they_stand_and_when_they_come_back() {
    let anki = Collection::new();
    anki.made_in_tokyo();
    let first = anki.made("2026-12-15T18:00:00Z", MINING, REVIEW, 30, 12, "GSM Game::Summer_Pockets");
    anki.made("2026-12-15T19:00:00Z", MINING, common::NEW, 0, 4, "GSM Game::SummerPockets");
    let away = anki.made("2026-12-16T19:00:00Z", MINING, common::SUSPENDED, 5, 8, "telly telly::yuru_camp");
    anki.made("2026-12-16T20:00:00Z", MINING, REVIEW, 3, 7, "");
    anki.made("2026-12-16T21:00:00Z", HISTORY, REVIEW, 3, 9, "Game::Bridges");
    anki.answer("2026-12-15T20:00:00Z", first, 3, 0, (-600, 1));
    anki.answer("2026-12-16T20:00:00Z", first, 3, 1, (1, 30));
    anki.answer("2026-12-17T20:00:00Z", away, 3, 0, (-600, 5));
    let mut site = Site::new(anki.folder());
    site.app.run(|conn, _| Ok(anki::count_deck(conn, HISTORY, false)?)).await.unwrap();
    let row = json!({ "id": "g", "activity": "Visual novels", "source": "gsm", "source_key": "gsm:1",
        "title": "Summer Pockets", "detail": { "chars": 12_000, "mined": 3 },
        "start_at": "2026-12-18T10:00:00Z", "end_at": "2026-12-18T11:00:00Z" });
    let (status, json) = site.call(Method::POST, "/ingest/tidepool", json!({ "rows": [row] })).await;
    assert_eq!(status, 200, "{json}");
    site.sync().await;

    let answer = site.get("/stats/anki?from=2026-12-14&to=2026-12-18").await;
    let of = |row: usize| {
        ["new", "learning", "young", "mature", "suspended"].map(|name| answer["rows"][row][name].as_i64())
    };
    assert_eq!(of(0), [None; 5]);
    assert_eq!(of(1), [Some(1), Some(0), Some(1), Some(0), None]);
    // Two more were made on this day: one without a history, and the one that is
    // suspended now. That one counts up to its last answer, on the 17th.
    assert_eq!(of(2), [Some(3), Some(0), Some(0), Some(1), None]);
    assert_eq!(of(3), [Some(2), Some(0), Some(0), Some(1), None]);
    assert_eq!(of(4), [Some(1), Some(0), Some(1), Some(1), Some(1)]);
    assert_eq!(
        (&answer["characters"], &answer["cards_mined"], &answer["mined_per_10000"]),
        (&json!(12_000), &json!(3), &json!(2.5))
    );

    // Day 7 was the 17th and still waits, day 12 is the 22nd.
    let coming = site.get("/anki/coming").await;
    assert_eq!(
        (&coming["ready"], &coming["next_7_days"], &coming["next_30_days"]),
        (&json!(1), &json!(1), &json!(1))
    );
    assert_eq!(coming["days"][3], json!({ "day": "2026-12-22", "cards": 1 }));
    assert_eq!(coming["days"].as_array().unwrap().len(), 30);

    let cards = site.get("/anki/cards").await;
    assert_eq!(
        cards["cards"],
        json!({ "all": 4, "new": 1, "learning": 0, "young": 1, "mature": 1, "suspended": 1 })
    );
    assert_eq!(cards["decks"], json!([{ "name": "Japanese::Mining", "cards": 4, "known": 1 }]));
    assert_eq!(
        cards["mined"],
        json!([{ "month": "2026-12", "cards": 4, "known": 1, "studied": 1, "new": 1, "suspended": 1 }])
    );
    let titles = cards["titles"].as_array().unwrap();
    // Both ways to write it are the title in the log. The other one isn't there.
    assert_eq!(
        (titles.len(), &titles[0]["title"], &titles[0]["cards"]),
        (2, &json!("Summer Pockets"), &json!(2))
    );
    assert_eq!((&titles[1]["title"], &titles[1]["title_id"]), (&json!("Yuru Camp"), &Value::Null));
    let title = site.get(&format!("/titles/{}", titles[0]["title_id"].as_str().unwrap())).await;
    assert_eq!(title["anki"], json!({ "cards": 2, "known": 1, "text": "2 cards in Anki, 1 known." }));
    // Nothing that is on a card is kept, and nothing of a deck that is left out.
    let all = site.rows("SELECT group_concat(name) FROM anki_origins").await;
    assert_eq!(all, [[Cell::Text("Japanese::Mining,Summer Pockets,SummerPockets,yuru camp".into())]]);

    // An empty collection takes nothing away.
    let empty = Collection::new();
    site.app.anki.as_mut().unwrap().place = Place::Folder(empty.folder().to_owned());
    site.sync().await;
    assert_eq!(site.get("/anki/cards").await["cards"]["all"], 3);
}

#[tokio::test]
async fn without_a_collection_there_is_nothing_and_no_error() {
    let anki = Collection::new();
    let site = Site::new(anki.folder());
    let cards = site.get("/anki/cards").await;
    assert_eq!(
        cards,
        json!({ "read_at": null, "cards": null, "known": null, "decks": [], "titles": [], "mined": [] })
    );
    let coming = site.get("/anki/coming").await;
    assert_eq!(
        (&coming["read_at"], &coming["ready"], &coming["next_30_days"]),
        (&Value::Null, &json!(0), &json!(0))
    );
    let answer = site.get("/stats/anki").await;
    assert_eq!((&answer["retention"], &answer["rows"][0]["mature"]), (&Value::Null, &Value::Null));
}
