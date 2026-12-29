//! Reading the apps, from their files to what a device is told. The fixtures in
//! apps_data/ have the tables the apps really make. The rules for reading time
//! have their own tests in src/apps/.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::Command;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, header};
use chrono::{DateTime, Utc};
use michi::api::{self, App};
use michi::{db, devices};
use rusqlite::Connection;
use rusqlite::types::ValueRef;
use serde_json::{Value, json};
use tempfile::TempDir;
use tower::ServiceExt;

const GSM: &str = include_str!("apps_data/gsm.sql");
const TELLY: &str = include_str!("apps_data/telly.sql");
const LFG: &str = include_str!("apps_data/lfg.sql");
const BSM: &str = include_str!("apps_data/bsm.sql");
const GROMIT: &str = include_str!("apps_data/gromit.sql");
const TIDEPOOL: &str = include_str!("apps_data/tidepool.sql");

const APPS: [(&str, &str); 6] =
    [("gsm", GSM), ("telly", TELLY), ("lfg", LFG), ("bsm", BSM), ("gromit", GROMIT), ("tidepool", TIDEPOOL)];

/// Friday 18 December 2026, 20:00 in London.
fn friday() -> DateTime<Utc> {
    "2026-12-18T20:00:00Z".parse().unwrap()
}

/// An app's database in a folder of its own.
struct Data {
    folder: TempDir,
    conn: Connection,
}

impl Data {
    fn new(sql: &str) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let conn = Connection::open(folder.path().join("app.db")).unwrap();
        conn.execute_batch(sql).unwrap();
        Self { folder, conn }
    }

    fn path(&self) -> PathBuf {
        self.folder.path().join("app.db")
    }

    fn change(&self, sql: &str) -> &Self {
        self.conn.execute_batch(sql).unwrap();
        self
    }

    /// Every row of every table, as an app would send it.
    fn rows(&self) -> Vec<Value> {
        let tables: Vec<String> = self
            .conn
            .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        // Michi knows no others.
        let left_out = ["meta", "lines_played", "third_party_stats", "archived_game_days"];
        tables
            .iter()
            .filter(|table| !left_out.contains(&table.as_str()))
            .flat_map(|table| self.rows_of(table))
            .collect()
    }

    fn rows_of(&self, table: &str) -> Vec<Value> {
        let mut statement = self.conn.prepare(&format!("SELECT * FROM {table}")).unwrap();
        let names: Vec<String> = statement.column_names().map(str::to_owned).collect();
        let mut rows = statement.query([]).unwrap();
        let mut found = Vec::new();
        while let Some(row) = rows.next().unwrap() {
            let mut json = json!({ "table": table });
            for (index, name) in names.iter().enumerate() {
                json[name] = match row.get_ref(index).unwrap() {
                    ValueRef::Integer(number) => number.into(),
                    ValueRef::Real(number) => number.into(),
                    ValueRef::Text(text) => String::from_utf8(text.to_vec()).unwrap().into(),
                    ValueRef::Null | ValueRef::Blob(_) => Value::Null,
                };
            }
            found.push(json);
        }
        found
    }
}

struct Site {
    app: App,
    /// Empty to send without one.
    token: String,
}

impl Site {
    fn new() -> Self {
        let mut conn = Connection::open_in_memory().unwrap();
        db::prepare(&mut conn).unwrap();
        let token = devices::add(&conn, "PC").unwrap();
        let mut app = App::new(conn, "michi.example");
        app.clock = friday;
        Self { app, token }
    }

    async fn ask(&self, method: Method, path: &str, kind: &str, body: Vec<u8>) -> (u16, Value) {
        let mut request = Request::builder()
            .method(method)
            .uri(format!("/api/v1{path}"))
            .header(header::HOST, "michi.example")
            .header(header::CONTENT_TYPE, kind);
        if !self.token.is_empty() {
            request = request.header(header::AUTHORIZATION, format!("Bearer {}", self.token));
        }
        let request = request.body(Body::from(body)).unwrap();
        let response = api::router(self.app.clone()).oneshot(request).await.unwrap();
        let status = response.status().as_u16();
        (status, serde_json::from_slice(&to_bytes(response.into_body(), 1 << 20).await.unwrap()).unwrap())
    }

    async fn get(&self, path: &str) -> Value {
        self.ask(Method::GET, path, "", Vec::new()).await.1
    }

    async fn try_file(&self, source: &str, file: &[u8]) -> (u16, Value) {
        let head = "--XX\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.db\"\r\n\r\n";
        let body = [head.as_bytes(), file, b"\r\n--XX--\r\n"].concat();
        self.ask(Method::POST, &format!("/ingest/{source}"), "multipart/form-data; boundary=XX", body).await
    }

    async fn try_rows(&self, source: &str, rows: Value) -> (u16, Value) {
        let body = json!({ "rows": rows }).to_string().into_bytes();
        self.ask(Method::POST, &format!("/ingest/{source}"), "application/json", body).await
    }

    /// Sends a file. Gives (added, updated, skipped).
    async fn file(&self, source: &str, data: &Data) -> (i64, i64, i64) {
        counts(self.try_file(source, &std::fs::read(data.path()).unwrap()).await)
    }

    async fn rows(&self, source: &str, rows: Value) -> (i64, i64, i64) {
        counts(self.try_rows(source, rows).await)
    }

    /// seconds, characters, cards mined and sources of a day.
    async fn day(&self, day: &str) -> (i64, i64, i64, Vec<String>) {
        let day = self.get(&format!("/days/{day}")).await;
        let number = |name: &str| day[name].as_i64().unwrap();
        let sources = serde_json::from_value(day["sources"].clone()).unwrap();
        (number("seconds"), number("characters"), number("cards_mined"), sources)
    }

    /// The entries of a day: activity, title, start, seconds, characters, lines
    /// and cards mined.
    async fn entries(&self, day: &str) -> Vec<(String, String, String, i64, i64, i64, i64)> {
        let day = self.get(&format!("/days/{day}")).await;
        let entries = day["entries"].as_array().unwrap().iter();
        entries
            .map(|entry| {
                let text = |name: &str| entry[name].as_str().unwrap().to_owned();
                let number = |name: &str| entry[name].as_i64().unwrap();
                (
                    text("activity"),
                    text("title"),
                    text("start")[11..19].to_owned(),
                    number("seconds"),
                    number("characters"),
                    number("lines"),
                    number("cards_mined"),
                )
            })
            .collect()
    }

    async fn history(&self) -> Value {
        self.get("/history?from=2026-12-14&to=2026-12-18").await["days"].clone()
    }

    async fn sql(&self, sql: &'static str) {
        self.app.run(move |conn, _| Ok(conn.execute_batch(sql)?)).await.unwrap();
    }

    async fn number(&self, sql: &'static str) -> i64 {
        self.app.run(move |conn, _| Ok(conn.query_row(sql, [], |row| row.get(0))?)).await.unwrap()
    }
}

fn counts((status, json): (u16, Value)) -> (i64, i64, i64) {
    assert_eq!((status, &json["problems"]), (200, &json!([])), "{json}");
    let number = |name: &str| json[name].as_i64().unwrap();
    (number("added"), number("updated"), number("skipped"))
}

type Shown<'a> = (&'a str, &'a str, &'a str, i64, i64, i64, i64);

async fn assert_entries(site: &Site, day: &str, expected: &[Shown<'_>]) {
    let found = site.entries(day).await;
    let found: Vec<Shown> = found
        .iter()
        .map(|entry| {
            (entry.0.as_str(), entry.1.as_str(), entry.2.as_str(), entry.3, entry.4, entry.5, entry.6)
        })
        .collect();
    assert_eq!(found, expected, "{day}");
}

fn of(source: &str) -> Vec<String> {
    vec![source.to_owned()]
}

#[tokio::test]
async fn telly_gives_an_entry_for_each_sitting() {
    let site = Site::new();
    assert_eq!(site.file("telly", &Data::new(TELLY)).await, (4, 0, 0));
    assert_entries(
        &site,
        "2026-12-17",
        &[
            ("Watching", "Yuru Camp, episode 4", "21:00:00", 1380, 3600, 300, 0),
            ("Watching", "Frieren, episode 2", "03:50:00", 1200, 2000, 100, 0),
        ],
    )
    .await;
    assert_entries(
        &site,
        "2026-12-18",
        &[
            ("Watching", "Frieren, episode 2", "03:50:00", 1200, 2000, 100, 0),
            // A card made the day after is on the day it was made.
            ("Watching", "Yuru Camp, episode 4", "12:00:00", 0, 0, 0, 1),
            ("Watching", "Yuru Camp, episode 5", "18:15:00", 1380, 3700, 310, 2),
        ],
    )
    .await;
    // The sitting across 04:00 is split in half.
    assert_eq!(site.day("2026-12-17").await, (1380 + 600, 3600 + 1000, 0, of("telly")));
    assert_eq!(site.day("2026-12-18").await, (1380 + 600, 3700 + 1000, 3, of("telly")));
}

#[tokio::test]
async fn gsm_gives_an_entry_for_each_session_with_gsms_reading_time() {
    let site = Site::new();
    assert_eq!(site.file("gsm", &Data::new(GSM)).await, (6, 0, 0));
    assert_entries(
        &site,
        "2026-12-17",
        &[
            ("Visual novels", "サマーポケッツ", "23:59:30", 20, 30, 3, 0),
            ("Visual novels", "サマーポケッツ", "00:00:00", 10, 20, 2, 0),
        ],
    )
    .await;
    assert_entries(
        &site,
        "2026-12-18",
        &[
            // With the line that was alone at 16:00.
            ("Visual novels", "サマーポケッツ", "13:05:00", 30, 50, 5, 2),
            ("Reading", "よつばと！", "14:00:00", 45, 30, 3, 0),
            ("Reading", "よつばと！", "14:07:00", 10, 20, 2, 0),
        ],
    )
    .await;
    assert_eq!(site.day("2026-12-18").await, (85, 100, 2, of("gsm")));
    // From GSM's archive, which has no text any more.
    assert_eq!(site.day("2026-12-13").await, (20, 60, 1, of("gsm")));
}

#[tokio::test]
async fn learnfromgames_gives_reading_time_and_cards() {
    let site = Site::new();
    assert_eq!(site.file("lfg", &Data::new(LFG)).await, (2, 0, 0));
    assert_entries(
        &site,
        "2026-12-18",
        &[
            ("Visual novels", "ドラゴンクエスト", "16:00:00", 10, 30, 3, 1),
            ("Visual novels", "ドラゴンクエスト", "19:00:00", 0, 0, 0, 1),
        ],
    )
    .await;
    assert_eq!(site.day("2026-12-18").await, (10, 30, 2, of("lfg")));
}

#[tokio::test]
async fn learnfromgames_desktop_gives_reading_time_and_cards() {
    let site = Site::new();
    assert_eq!(site.file("bsm", &Data::new(BSM)).await, (2, 0, 0));
    assert_entries(
        &site,
        "2026-12-18",
        &[
            ("Visual novels", "ドラゴンクエスト", "16:00:00", 10, 36, 4, 1),
            ("Visual novels", "ドラゴンクエスト", "19:00:00", 0, 0, 0, 1),
        ],
    )
    .await;
    assert_eq!(site.day("2026-12-18").await, (10, 36, 2, of("bsm")));
}

#[tokio::test]
async fn gromit_gives_an_entry_for_each_stretch_of_reading() {
    let site = Site::new();
    assert_eq!(site.file("gromit", &Data::new(GROMIT)).await, (4, 0, 0));
    assert_entries(&site, "2026-12-17", &[("Reading", "無題", "22:00:00", 90, 200, 1, 0)]).await;
    assert_entries(
        &site,
        "2026-12-18",
        &[
            ("Reading", "こころ", "09:00:00", 360, 850, 2, 0),
            ("Reading", "こころ", "09:11:01", 120, 380, 1, 0),
            // In another mode.
            ("Reading", "こころ", "09:13:01", 60, 100, 1, 0),
        ],
    )
    .await;
}

#[tokio::test]
async fn tidepools_log_is_copied() {
    let site = Site::new();
    // Six entries, and two days with subtitles.
    assert_eq!(site.file("tidepool", &Data::new(TIDEPOOL)).await, (8, 0, 0));
    assert_entries(
        &site,
        "2026-12-18",
        &[
            ("Reading", "夜は短し", "04:30:00", 1800, 0, 0, 0),
            ("Anki", "80 reviews", "08:00:00", 600, 0, 0, 0),
            ("Watching", "Frieren", "10:00:00", 1800, 0, 0, 0),
            ("Podcasts", "Nihongo con Teppei", "11:00:00", 2700, 0, 0, 0),
            // “VNs” in Tidepool.
            ("Visual novels", "サマーポケッツ", "13:05:00", 30, 40, 4, 2),
            ("Watching", "Yuru Camp", "18:15:00", 1380, 3700, 310, 0),
        ],
    )
    .await;
    let (seconds, characters, cards, _) = site.day("2026-12-18").await;
    assert_eq!((seconds, characters, cards), (8310, 40 + 3700 + 200, 2));
    assert_eq!(site.day("2026-12-17").await, (0, 50, 0, of("tidepool")));
    // Podcasts is new. It gets the first colour nothing has.
    let activities = site.get("/activities").await["activities"].clone();
    assert_eq!((&activities[6]["name"], &activities[6]["colour"]), (&json!("Podcasts"), &json!(6)));
    assert_eq!(activities.as_array().unwrap().len(), 7);
}

#[tokio::test]
async fn rows_give_the_same_as_the_file_and_twice_adds_nothing() {
    for (source, sql) in APPS {
        let data = Data::new(sql);
        // What is archived is only in the file.
        if source == "gsm" {
            data.change("DELETE FROM archived_game_days");
        }
        let (by_file, by_rows) = (Site::new(), Site::new());
        let (added, updated, skipped) = by_file.file(source, &data).await;
        assert!(added > 0 && updated == 0 && skipped == 0, "{source}");
        let rows = json!(data.rows());
        assert_eq!(by_rows.rows(source, rows.clone()).await, (added, 0, 0), "{source}");

        // The activity Tidepool brought has another ID in each database.
        let plain = |mut days: Value| {
            for day in days.as_array_mut().unwrap() {
                for activity in day["activities"].as_array_mut().unwrap() {
                    activity["id"].take();
                }
            }
            days
        };
        let days = plain(by_file.history().await);
        assert_eq!(plain(by_rows.history().await), days, "{source}");
        assert!(days[4]["seconds"].as_i64().unwrap() > 0, "{source}");

        assert_eq!(by_file.file(source, &data).await, (0, 0, added), "{source}");
        assert_eq!(by_file.rows(source, rows).await, (0, 0, added), "{source}");
        assert_eq!(by_rows.file(source, &data).await, (0, 0, added), "{source}");
        assert_eq!(plain(by_file.history().await), days, "{source}");

        let status = by_file.get("/ingest/status").await["sources"].clone();
        let status = status.as_array().unwrap().iter().find(|row| row["source"] == source).unwrap().clone();
        assert_eq!((&status["status"], &status["last_run"]["skipped"]), (&json!("ok"), &json!(added)));
        assert!(status["detail"].as_str().unwrap().contains("the last one on 2026-12-18"), "{status}");
    }
}

#[tokio::test]
async fn lines_sent_a_few_at_a_time_make_one_session() {
    let data = Data::new(GSM);
    let rows = data.rows_of("game_lines");
    let games = data.rows_of("games");
    let site = Site::new();
    let line = |index: usize| rows[index].clone();
    // The end of a session before its beginning, and the game's title last.
    assert_eq!(site.rows("gsm", json!([line(7), line(8)])).await, (1, 0, 0));
    assert_entries(&site, "2026-12-18", &[("Visual novels", "SiglusEngine", "13:05:20", 10, 20, 2, 0)]).await;
    assert_eq!(site.rows("gsm", json!([line(5), line(6)])).await, (0, 1, 0));
    assert_eq!(site.rows("gsm", json!(games)).await, (0, 1, 0));
    assert_entries(&site, "2026-12-18", &[("Visual novels", "サマーポケッツ", "13:05:00", 30, 40, 4, 2)])
        .await;

    // Without the text, if the app counts the characters itself.
    let mut counted = line(9);
    counted.as_object_mut().unwrap().remove("line_text");
    counted["chars"] = json!(10);
    assert_eq!(site.rows("gsm", json!([counted, line(10)])).await, (1, 0, 1));
}

#[tokio::test]
async fn what_they_changed_or_deleted_stays_as_the_session_grows() {
    let rows = Data::new(GSM).rows_of("game_lines");
    let site = Site::new();
    // Lines of the visual novel and of the manga, without the last of each.
    let early = json!([&rows[5], &rows[6], &rows[9], &rows[10]]);
    assert_eq!(site.rows("gsm", early).await, (2, 0, 0));
    let entries = site.get("/days/2026-12-18").await["entries"].clone();
    let path = |index: usize| format!("/entries/{}", entries[index]["id"].as_str().unwrap());
    let body = json!({ "title": "Summer Pockets RB" }).to_string().into_bytes();
    assert_eq!(site.ask(Method::PATCH, &path(0), "application/json", body).await.0, 200);
    assert_eq!(site.ask(Method::DELETE, &path(1), "", Vec::new()).await.0, 200);

    // An earlier line comes too, so the session starts before the entry does.
    let mut first = rows[5].clone();
    (first["id"], first["timestamp"]) = (json!("b0"), json!(rows[5]["timestamp"].as_f64().unwrap() - 10.0));
    let more = json!([first, &rows[7], &rows[8], &rows[11]]);
    assert_eq!(site.rows("gsm", more).await, (0, 0, 2));
    assert_entries(&site, "2026-12-18", &[("Visual novels", "Summer Pockets RB", "13:05:00", 10, 20, 2, 2)])
        .await;
}

#[tokio::test]
async fn the_app_itself_wins_over_tidepools_copy_in_either_order() {
    let tidepool = Data::new(TIDEPOOL);
    let apps = [("gsm", Data::new(GSM)), ("telly", Data::new(TELLY))];
    let mut found = Vec::new();
    for tidepool_first in [true, false] {
        let site = Site::new();
        if tidepool_first {
            site.file("tidepool", &tidepool).await;
        }
        for (source, data) in &apps {
            site.file(source, data).await;
        }
        if !tidepool_first {
            site.file("tidepool", &tidepool).await;
        }
        let (seconds, characters, cards, sources) = site.day("2026-12-18").await;
        // Everything of Tidepool's but its two copies, and the apps' own day.
        assert_eq!(seconds, (8310 - 30 - 1380) + 85 + 1980);
        assert_eq!(characters, (3940 - 40 - 3700) + 100 + 4700);
        assert_eq!(cards, 2 + 3);
        assert_eq!(sources, ["added", "anki", "auto", "gsm", "telly", "tidepool", "toggl"]);
        assert_eq!(site.number("SELECT count(*) FROM entries WHERE hidden = 1").await, 2);
        // Sending it again doesn't bring the copies back.
        assert_eq!(site.file("tidepool", &tidepool).await, (0, 0, 8));
        assert_eq!(site.number("SELECT count(*) FROM entries WHERE hidden = 1").await, 2);
        found.push(site.day("2026-12-18").await);
    }
    assert_eq!(found[0], found[1]);
}

#[tokio::test]
async fn tidepools_copy_counts_on_days_the_app_sent_nothing_for() {
    let site = Site::new();
    let telly = Data::new(TELLY);
    // Telly's own log stops after the 17th.
    telly.change("DELETE FROM episodes_played WHERE id > 1; DELETE FROM cards_mined");
    site.file("tidepool", &Data::new(TIDEPOOL)).await;
    site.file("telly", &telly).await;
    assert_eq!(site.number("SELECT count(*) FROM entries WHERE hidden = 1").await, 0);
    assert_eq!(site.day("2026-12-18").await.0, 8310);
}

#[tokio::test]
async fn a_copy_they_deleted_and_restore_still_isnt_counted_twice() {
    let site = Site::new();
    site.file("tidepool", &Data::new(TIDEPOOL)).await;
    let entries = site.get("/days/2026-12-18").await["entries"].clone();
    let telly = entries.as_array().unwrap().iter().find(|entry| entry["source"] == "telly").unwrap();
    let path = format!("/entries/{}", telly["id"].as_str().unwrap());
    site.ask(Method::DELETE, &path, "", Vec::new()).await;
    site.file("telly", &Data::new(TELLY)).await;
    site.file("tidepool", &Data::new(TIDEPOOL)).await;
    assert_eq!(site.number("SELECT hidden FROM entries WHERE source_key = 'tidepool:telly:3'").await, 2);
    let before = site.day("2026-12-18").await;
    assert_eq!(site.ask(Method::POST, &format!("{path}/restore"), "", Vec::new()).await.0, 200);
    assert_eq!(site.day("2026-12-18").await, before);
}

#[tokio::test]
async fn tidepools_anki_time_is_hidden_on_days_anki_was_read() {
    let site = Site::new();
    // Also if everything that came up is in a deck that doesn't count, so
    // that there is no entry for the day.
    site.sql("INSERT INTO anki_read_days VALUES ('2026-12-18')").await;
    site.file("tidepool", &Data::new(TIDEPOOL)).await;
    assert_eq!(site.day("2026-12-18").await.0, 8310 - 600);
}

#[tokio::test]
async fn lines_that_gsm_took_over_from_telly_and_learnfromgames_count_once() {
    let site = Site::new();
    let gsm = Data::new(GSM);
    gsm.change(
        "DELETE FROM game_lines; DELETE FROM archived_game_days;
         INSERT INTO game_lines (id, game_name, line_text, timestamp, game_id) VALUES
         ('lfg-q|l1', 'Quest', '夏の海は、とても青いね。', unixepoch('2026-12-18 16:00:00'), 'x'),
         ('lfg-q|l2', 'Quest', '夏の海は、とても青いね。', unixepoch('2026-12-18 16:00:05'), 'x'),
         ('telly-anilist-1|telly-9', 'Yuru Camp', '夏の海は、とても青いね。', unixepoch('2026-12-18 18:20:00'), 'y'),
         ('telly-anilist-1|telly-10', 'Yuru Camp', '夏の海は、とても青いね。', unixepoch('2026-12-18 18:20:05'), 'y')",
    );
    site.file("gsm", &gsm).await;
    assert_eq!(site.day("2026-12-18").await, (10, 40, 0, of("gsm")));
    site.file("lfg", &Data::new(LFG)).await;
    assert_eq!(site.day("2026-12-18").await.1, 20 + 30);
    site.file("telly", &Data::new(TELLY)).await;
    let (seconds, characters, _, sources) = site.day("2026-12-18").await;
    assert_eq!((seconds, characters), (10 + 1980, 30 + 4700));
    assert_eq!(sources, ["lfg", "telly"]);
}

#[tokio::test]
async fn a_file_also_takes_away_what_was_deleted_in_the_app() {
    let site = Site::new();
    for (source, sql) in APPS {
        site.file(source, &Data::new(sql)).await;
    }
    let gromit = Data::new(GROMIT);
    gromit.change("DELETE FROM pages_read WHERE id = 6");
    assert_eq!(site.file("gromit", &gromit).await, (0, 1, 3));
    // A new log that starts later takes nothing away from before.
    gromit.change("DELETE FROM pages_read WHERE id < 5");
    assert_eq!(site.file("gromit", &gromit).await, (0, 0, 3));
    gromit.change("DELETE FROM pages_read");
    assert_eq!(site.file("gromit", &gromit).await, (0, 0, 3));

    let tidepool = Data::new(TIDEPOOL);
    // One deleted, one hidden, and one worked out again with a new ID.
    tidepool.change(
        "DELETE FROM log_entries WHERE id = 'e4'; UPDATE log_entries SET hidden = 1 WHERE id = 'e3';
         UPDATE log_entries SET id = 'new' WHERE id = 'e7'",
    );
    assert_eq!(site.file("tidepool", &tidepool).await, (0, 2, 6));
    // Rows only ever say what they say.
    assert_eq!(site.rows("tidepool", json!(tidepool.rows_of("subtitle_counts"))).await, (0, 0, 2));
}

/// An app that had a key, and sends without one after its update.
#[tokio::test]
async fn an_app_without_its_token_is_still_the_same_app() {
    for (source, sql) in APPS {
        let data = Data::new(sql);
        if source == "gsm" {
            data.change("DELETE FROM archived_game_days");
        }
        let rows = json!(data.rows());
        for token_first in [true, false] {
            let mut site = Site::new();
            let mut other = String::new();
            if !token_first {
                std::mem::swap(&mut site.token, &mut other);
            }
            let (added, ..) = site.rows(source, rows.clone()).await;
            let (entries, days) = (site.number("SELECT count(*) FROM entries").await, site.history().await);
            assert!(added > 0, "{source}");
            for _ in 0..2 {
                std::mem::swap(&mut site.token, &mut other);
                assert_eq!(site.rows(source, rows.clone()).await, (0, 0, added), "{source}, {token_first}");
                assert_eq!(site.file(source, &data).await, (0, 0, added), "{source}, {token_first}");
            }
            assert_eq!(site.number("SELECT count(*) FROM entries").await, entries, "{source}");
            assert_eq!(site.history().await, days, "{source}");
        }
    }
}

/// Tidepool gives an entry another key if it works a day out again. The old
/// one has to go, whoever sent it, or that time is there twice.
#[tokio::test]
async fn a_file_without_a_token_takes_the_place_of_one_with_it() {
    let mut site = Site::new();
    let (tidepool, gromit) = (Data::new(TIDEPOOL), Data::new(GROMIT));
    assert_eq!(site.file("tidepool", &tidepool).await, (8, 0, 0));
    assert_eq!(site.file("gromit", &gromit).await, (4, 0, 0));
    let before = site.day("2026-12-18").await;
    site.token.clear();
    // Sending it as it is doesn't make Michi forget whose it was.
    assert_eq!(site.file("tidepool", &tidepool).await, (0, 0, 8));
    tidepool.change("UPDATE log_entries SET id = 'again' WHERE id = 'e4'");
    assert_eq!(site.file("tidepool", &tidepool).await, (1, 1, 7));
    assert_eq!(site.day("2026-12-18").await, before);
    gromit.change("UPDATE pages_read SET id = 60 WHERE id = 6");
    site.file("gromit", &gromit).await;
    assert_eq!(site.day("2026-12-18").await, before);
}

/// Without tokens, nothing says that a file from the PC has nothing to do
/// with what the phone sent.
#[tokio::test]
async fn a_file_from_the_pc_leaves_what_a_phone_sent() {
    for (source, sql, change) in [
        (
            "telly",
            TELLY,
            "UPDATE episodes_played SET started_at = started_at + 1000, ended_at = ended_at + 1000",
        ),
        ("lfg", LFG, "UPDATE game_lines SET id = 'pc-' || id, timestamp = timestamp + 3600"),
    ] {
        let mut site = Site::new();
        site.token.clear();
        site.rows(source, json!(Data::new(sql).rows())).await;
        let records = "SELECT count(*) FROM app_records WHERE kind IN ('line', 'episode')";
        let from_the_phone = site.number(records).await;
        let pc = Data::new(sql);
        pc.change(change);
        site.file(source, &pc).await;
        assert_eq!(site.number(records).await, 2 * from_the_phone, "{source}");
    }
}

#[tokio::test]
async fn days_follow_the_time_zone_they_were_in() {
    let site = Site::new();
    site.sql("INSERT INTO zones VALUES ('2026-12-16T00:00:00.000Z', 'Asia/Tokyo')").await;
    site.file("telly", &Data::new(TELLY)).await;
    // 21:00 in London is 06:00 the next morning in Tokyo, and 18:15 is 03:15.
    assert_eq!(site.day("2026-12-17").await.0, 0);
    let day = site.day("2026-12-18").await;
    assert_eq!((day.0, day.1), (1380 + 1200 + 1380, 3600 + 2000 + 3700));
    let entries = site.entries("2026-12-18").await;
    assert_eq!(entries[0].2, "06:00:00");
}

#[tokio::test]
async fn what_isnt_the_apps_data_is_refused() {
    let site = Site::new();
    let telly = std::fs::read(Data::new(TELLY).path()).unwrap();
    let (status, json) = site.try_file("gsm", &telly).await;
    assert_eq!((status, &json["field"]), (400, &json!("file")));
    assert_eq!(
        json["error"],
        "This isn’t GameSentenceMiner’s data: it has no table “game_lines”. Send gsm.db."
    );
    let changed = Data::new(GROMIT);
    changed.change("ALTER TABLE pages_read DROP COLUMN mode");
    let (status, json) = site.try_file("gromit", &std::fs::read(changed.path()).unwrap()).await;
    assert_eq!(status, 400);
    assert!(json["error"].as_str().unwrap().contains("“pages_read” has no column “mode”"), "{json}");
    // Cut off on the way.
    let (status, json) = site.try_file("telly", &telly[..5000]).await;
    assert_eq!((status, &json["field"]), (400, &json!("file")), "{json}");

    for (rows, field) in [(json!([5]), "rows"), (json!([{ "table": "users", "id": 1 }]), "table")] {
        let (status, json) = site.try_rows("telly", rows).await;
        assert_eq!((status, &json["field"]), (400, &json!(field)), "{json}");
    }
    for (source, _) in APPS {
        assert_eq!(site.ask(Method::POST, &format!("/ingest/{source}"), "", Vec::new()).await.0, 400);
        assert_eq!(site.rows(source, json!([])).await, (0, 0, 0), "{source}");
    }
    assert_eq!(site.number("SELECT count(*) FROM entries").await, 0);
}

#[tokio::test]
async fn a_bad_row_is_left_out_with_a_sentence_and_the_others_go_in() {
    let site = Site::new();
    let good = json!({ "id": 1, "show_title": "Yuru Camp", "episode": 5, "seconds": 1380, "lines": 310, "chars": 3700,
        "started_at": 1797617700000_i64, "ended_at": 1797619140000_i64 });
    let with = |id: i64, field: &str, value: Value| {
        let mut row = good.clone();
        row["id"] = id.into();
        row[field] = value;
        row
    };
    let rows = json!([
        good,
        with(2, "started_at", Value::Null),
        with(3, "started_at", json!("yesterday")),
        with(4, "ended_at", json!(1797617600000_i64)),
        with(5, "ended_at", json!(1897617700000_i64)),
        with(6, "chars", json!(-5)),
        // Seconds in place of milliseconds are in 1970.
        with(7, "started_at", json!(1797617700)),
    ]);
    let (status, json) = site.try_rows("telly", rows).await;
    assert_eq!((status, &json["added"]), (200, &json!(1)), "{json}");
    assert_eq!(
        json["problems"],
        json!([
            "episodes_played 2: “started_at” is missing. It was left out.",
            "episodes_played 3: “started_at” is “yesterday”, not a time. It was left out.",
            "episodes_played 4: It ends before it starts. It was left out.",
            "episodes_played 5: “ended_at” is in the future. Check the device’s clock. It was left out.",
            "episodes_played 6: “chars” is -5, which can’t be right. It was left out.",
            "episodes_played 7: “started_at” is 1797617700, not a time. It was left out.",
        ])
    );
    // A list of the same thing over and over is cut.
    let many: Vec<_> = (0..60).map(|id| with(id, "started_at", Value::Null)).collect();
    let problems = site.try_rows("telly", json!(many)).await.1["problems"].clone();
    assert_eq!((problems.as_array().unwrap().len(), &problems[50]), (51, &json!("10 more rows like these.")));
}

#[test]
fn the_command_reads_a_file_and_what_is_still_in_its_wal() {
    let folder = tempfile::tempdir().unwrap();
    let michi = |arguments: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_michi"))
            .arg("--db")
            .arg(folder.path().join("michi.db"))
            .args(arguments)
            .output()
            .unwrap();
        let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();
        (output.status.success(), text(output.stdout), text(output.stderr))
    };
    // Telly is open, and its last sitting is only in the WAL.
    let telly = Data::new(TELLY);
    telly.conn.pragma_update_and_check(None, "journal_mode", "WAL", |_| Ok(())).unwrap();
    telly.change(
        "INSERT INTO episodes_played (id, show_id, show_title, show_title_native, episode, started_at, ended_at, seconds)
         VALUES (5, 7, 'Yuru Camp', '', 6, unixepoch('2026-12-18 19:00') * 1000, unixepoch('2026-12-18 19:24') * 1000, 1400)",
    );
    let path = telly.path();
    let before = std::fs::read(&path).unwrap();
    let (ok, answer, error) = michi(&["ingest", "telly", path.to_str().unwrap()]);
    assert!(ok, "{error}");
    assert_eq!(
        answer,
        "5 entries on 2 days, the last one on 2026-12-18. 9,300 characters and 3 cards mined.\n\
         Entries: 5 added, 0 updated, 0 as before.\n"
    );
    // The original is as it was, and no copy is left.
    assert_eq!(std::fs::read(&path).unwrap(), before);
    let left: BTreeMap<String, u64> = std::fs::read_dir(folder.path())
        .unwrap()
        .map(|file| file.unwrap())
        .map(|file| (file.file_name().into_string().unwrap(), file.metadata().unwrap().len()))
        .collect();
    assert!(left.keys().all(|name| name.starts_with("michi.db")), "{left:?}");

    let (ok, _, error) = michi(&["ingest", "gsm", path.to_str().unwrap()]);
    assert!(!ok && error.contains("This isn’t GameSentenceMiner’s data"), "{error}");
    let (ok, _, error) = michi(&["ingest", "anki", path.to_str().unwrap()]);
    assert!(!ok && error.contains("michi anki sync"), "{error}");
}
