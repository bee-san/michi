//! Kanji, from their cards and from the lines of the apps to what a device is told.

mod common;

use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, header};
use chrono::{DateTime, Utc};
use michi::anki::Place;
use michi::api::{self, App};
use michi::db;
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use tempfile::TempDir;
use tower::ServiceExt;

const LFG: &str = include_str!("apps_data/lfg.sql");

fn friday() -> DateTime<Utc> {
    "2026-12-18T20:00:00Z".parse().unwrap()
}

/// A Michi without a dictionary: kanji need none.
struct Site {
    app: App,
    _copies: TempDir,
}

impl Site {
    fn new() -> Self {
        let mut conn = Connection::open_in_memory().unwrap();
        db::prepare(&mut conn).unwrap();
        let mut app = App::new(conn, "michi.example");
        app.clock = friday;
        Self { app, _copies: tempfile::tempdir().unwrap() }
    }

    fn with(anki: &common::Collection) -> Self {
        let mut site = Self::new();
        let place = Place::Folder(anki.folder().to_owned());
        site.app.anki = Some(api::Anki { place, copies: site._copies.path().to_owned() });
        site
    }

    async fn ask(&self, method: Method, path: &str, body: Value) -> (u16, Value) {
        let request = Request::builder()
            .method(method)
            .uri(format!("/api/v1{path}"))
            .header(header::HOST, "michi.example")
            .header(header::CONTENT_TYPE, "application/json")
            .body(if body.is_null() { Body::empty() } else { Body::from(body.to_string()) })
            .unwrap();
        let answer = api::router(self.app.clone()).oneshot(request).await.unwrap();
        let status = answer.status().as_u16();
        let bytes = to_bytes(answer.into_body(), usize::MAX).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap())
    }

    async fn get(&self, path: &str) -> Value {
        let (status, answer) = self.ask(Method::GET, path, Value::Null).await;
        assert_eq!(status, 200, "{answer}");
        answer
    }

    async fn one(&self, kanji: &str) -> Value {
        let address: String = kanji.bytes().map(|byte| format!("%{byte:02X}")).collect();
        self.get(&format!("/kanji/{address}")).await
    }

    async fn lines(&self, app: &str, rows: Value) {
        let (status, answer) =
            self.ask(Method::POST, &format!("/ingest/{app}"), json!({ "rows": rows })).await;
        assert_eq!((status, &answer["problems"]), (200, &json!([])), "{answer}");
    }

    async fn sql(&self, sql: &'static str) {
        self.app.run(move |conn, _| Ok(conn.execute_batch(sql)?)).await.unwrap();
    }
}

/// `three_days` with a word on each card. Cards 1 and 2 were seen, 3 is suspended,
/// 4 is new, and 5 is in another deck. The word is in the second field.
fn collection() -> common::Collection {
    let anki = common::three_days();
    anki.note_type(1, "Mining", &["Key", "Word", "Sentence"]);
    anki.note_type(2, "Questions", &["Front", "Back"]);
    for (note, word) in
        [(1001, "青い海"), (1002, "海[うみ]"), (1003, "<b>散</b>歩"), (1004, "青空"), (1005, "剝がす")]
    {
        anki.note(note, 1, &["a", word, "夏の、とても長い文です。まだまだ続きます。"]);
    }
    anki
}

#[tokio::test]
async fn a_kanji_is_known_as_well_as_the_best_card_with_it() {
    let anki = collection();
    let site = Site::with(&anki);
    site.app.read_anki(false, None).await.unwrap();
    let all = site.get("/kanji").await;
    // Card 2 is known since the 18th. Card 1 was, and was missed in the night.
    assert_eq!((&all["in_anki"], &all["known"]), (&json!(6), &json!(1)));
    assert_eq!(
        all["joyo"],
        json!({ "kanji": 2136, "known": 1, "text": "You know 1 of the 2,136 jōyō kanji." })
    );
    let levels: Vec<_> =
        [("海", "known"), ("青", "studied"), ("散", "new"), ("空", "new"), ("剥", "studied")].into();
    for (kanji, level) in levels {
        let one = site.one(kanji).await;
        assert_eq!(one["level"], level, "{one}");
    }
    let sea = site.one("海").await;
    assert_eq!(
        sea["words"],
        json!([{ "word": "海", "level": "known" }, { "word": "青い海", "level": "studied" }])
    );
    assert_eq!((&sea["grade"], &sea["jlpt"], &sea["common"]), (&json!("Grade 2"), &json!("N4"), &json!(200)));
    // Known by card 1 from the 16th to the night of the 17th, and then by card 2.
    assert_eq!((&sea["first_known"], &sea["known_since"]), (&json!("2026-12-16"), &json!("2026-12-18")));
    let blue = site.one("青").await;
    assert_eq!((&blue["first_known"], &blue["known_since"]), (&json!("2026-12-16"), &Value::Null));

    let time = site.get("/stats/kanji?from=2026-12-15&to=2026-12-19").await;
    let row = |day: &str, known: Value| json!({ "from": day, "to": day, "known": known, "joyo": known, "cards_reset": false });
    let expected = [
        row("2026-12-15", Value::Null),
        row("2026-12-16", json!(2)),
        row("2026-12-17", json!(0)),
        row("2026-12-18", json!(1)),
        row("2026-12-19", Value::Null),
    ];
    assert_eq!(time["rows"], json!(expected));
}

#[tokio::test]
async fn every_group_has_each_kanji_once() {
    let anki = collection();
    let site = Site::with(&anki);
    site.sql("INSERT INTO settings (key, value) VALUES ('anki_decks_left_out', '[200]')").await;
    site.app.read_anki(false, None).await.unwrap();
    for (by, groups) in [("grade", 7), ("jlpt", 5), ("common", 5)] {
        let all = site.get(&format!("/kanji?by={by}")).await;
        let groups_there = all["groups"].as_array().unwrap();
        assert_eq!(groups_there.len(), groups, "{by}");
        for group in groups_there {
            let mut whole: Vec<char> = group["all"].as_str().unwrap().chars().collect();
            assert_eq!(group["kanji"], whole.len());
            let levels = group["levels"].as_object().unwrap().values();
            let mut parts: Vec<char> = levels.flat_map(|level| level.as_str().unwrap().chars()).collect();
            whole.sort_unstable();
            parts.sort_unstable();
            assert_eq!(whole, parts, "{by} {}", group["name"]);
        }
        // The deck of card 5 is left out.
        assert_eq!(all["in_anki"], 5);
    }
    // 嘘 is on none of the lists of school, so there is a group for it.
    site.sql("INSERT INTO anki_card_words VALUES ('嘘', 4)").await;
    let all = site.get("/kanji").await;
    let rest = all["groups"].as_array().unwrap().last().unwrap().clone();
    assert_eq!((&rest["name"], &rest["all"], &rest["known"]), (&json!("Not Jōyō"), &json!("嘘"), &json!(1)));
    assert_eq!((&all["known"], &all["joyo"]["known"]), (&json!(2), &json!(1)));
}

#[tokio::test]
async fn they_can_choose_the_field_with_the_word() {
    let anki = collection();
    let site = Site::with(&anki);
    site.app.read_anki(false, None).await.unwrap();
    let types = site.get("/anki/note-types").await;
    // Nothing is made with the second type, so it isn't shown.
    let expected = json!([{
        "id": 1, "name": "Mining", "notes": 5, "fields": ["Key", "Word", "Sentence"], "field": "Word",
        "chosen": false, "waits": false, "examples": ["剝がす", "青空", "散歩"],
    }]);
    assert_eq!(types["note_types"], expected);

    let (status, wrong) = site.ask(Method::PATCH, "/anki/note-types/1", json!({ "field": "Wort" })).await;
    assert_eq!(status, 400);
    assert_eq!(wrong["error"], "“field” is “Wort”. Send one of Key, Word, Sentence, or null.");
    let (status, _) = site.ask(Method::PATCH, "/anki/note-types/1", json!({})).await;
    assert_eq!(status, 400);
    let (status, _) = site.ask(Method::PATCH, "/anki/note-types/9", json!({ "field": null })).await;
    assert_eq!(status, 404);

    // The next look reads it again, though the collection is the same.
    assert!(site.app.read_anki(false, None).await.unwrap().is_none());
    let (status, none) = site.ask(Method::PATCH, "/anki/note-types/1", json!({ "field": null })).await;
    assert_eq!((status, &none["field"], &none["waits"]), (200, &Value::Null, &json!(true)));
    assert!(site.app.read_anki(false, None).await.unwrap().is_some());
    let all = site.get("/kanji").await;
    assert_eq!((&all["in_anki"], &all["joyo"]["text"]), (&json!(0), &Value::Null));

    site.ask(Method::PATCH, "/anki/note-types/1", json!({ "field": "Word" })).await;
    site.app.read_anki(false, None).await.unwrap();
    assert_eq!(site.get("/kanji").await["in_anki"], 6);
    assert_eq!(site.get("/anki/note-types").await["note_types"][0]["chosen"], true);
}

#[tokio::test]
async fn an_empty_collection_takes_no_kanji_away() {
    let anki = collection();
    let site = Site::with(&anki);
    site.app.read_anki(false, None).await.unwrap();
    anki.conn.execute_batch("DELETE FROM cards; DELETE FROM notes; DELETE FROM revlog").unwrap();
    site.app.read_anki(true, None).await.unwrap();
    assert_eq!(site.get("/kanji").await["in_anki"], 6);
}

fn line(id: &str, at: &str, text: &str) -> Value {
    let at = at.parse::<DateTime<Utc>>().unwrap().timestamp();
    json!({ "id": id, "game_id": "g", "game_name": "Quest", "line_text": text, "timestamp": at })
}

#[tokio::test]
async fn kanji_are_counted_when_lines_come_and_the_lines_are_not_kept() {
    let anki = collection();
    let site = Site::with(&anki);
    let before = site.get("/kanji").await;
    assert_eq!(
        before["read"],
        json!({ "first_day": null, "last_day": null, "kanji": 0, "not_in_anki": [], "not_in_anki_in_all": 0 })
    );
    site.app.read_anki(false, None).await.unwrap();
    let rows = json!([
        line("a", "2026-12-16T10:00:00Z", "夏の夏の海は、とても青いね。"),
        // At night, so it still is the 17th.
        line("b", "2026-12-18T02:00:00Z", "夏と雪"),
        line("c", "2026-12-18T03:00:00Z", "うん"),
    ]);
    site.lines("gsm", rows.clone()).await;
    // Sent again, a line counts once.
    site.lines("gsm", rows).await;
    // An app that sends no text can send the kanji in it, and one with neither
    // is no reason to stop.
    let at = "2026-12-18T10:00:00Z".parse::<DateTime<Utc>>().unwrap().timestamp();
    site.lines("lfg", json!([
        { "id": "l1", "game_id": "q", "game_name": "Isles", "chars": 12, "kanji": "夏雪", "timestamp": at },
        { "id": "l2", "game_id": "q", "game_name": "Isles", "chars": 12, "timestamp": at + 5 },
    ]))
    .await;

    let summer = site.one("夏").await;
    let read = &summer["read"];
    assert_eq!(
        (&read["times"], &read["first_day"], &read["last_day"]),
        (&json!(4), &json!("2026-12-16"), &json!("2026-12-18"))
    );
    let titles: Vec<_> =
        read["titles"].as_array().unwrap().iter().map(|title| (&title["title"], &title["times"])).collect();
    assert_eq!(titles, [(&json!("Quest"), &json!(3)), (&json!("Isles"), &json!(1))]);
    assert!(read["titles"][0]["title_id"].is_string(), "{read}");
    // 雪 was there twice, which can be a mistake. 海 and 青 are on cards.
    let all = site.get("/kanji").await;
    assert_eq!(
        all["read"],
        json!({
            "first_day": "2026-12-16", "last_day": "2026-12-18", "kanji": 4,
            "not_in_anki": [{ "kanji": "夏", "times": 4, "titles": ["Quest", "Isles"] }], "not_in_anki_in_all": 1,
        })
    );

    let rows: Vec<(String, String, i64)> = site
        .app
        .run(|conn, _| {
            let mut all =
                conn.prepare("SELECT kanji, day, count FROM kanji_read ORDER BY day, kanji, work")?;
            let all = all.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
            Ok(all.collect::<rusqlite::Result<_>>()?)
        })
        .await
        .unwrap();
    let expected = [
        ("夏", "2026-12-16", 2),
        ("海", "2026-12-16", 1),
        ("青", "2026-12-16", 1),
        ("夏", "2026-12-17", 1),
        ("雪", "2026-12-17", 1),
        ("夏", "2026-12-18", 1),
        ("雪", "2026-12-18", 1),
    ];
    assert_eq!(rows, expected.map(|(kanji, day, count)| (kanji.to_owned(), day.to_owned(), count)));
}

#[tokio::test]
async fn menus_practice_and_other_languages_have_no_kanji() {
    let site = Site::new();
    let folder = tempfile::tempdir().unwrap();
    let file = Connection::open(folder.path().join("lfg.db")).unwrap();
    file.execute_batch(LFG).unwrap();
    let rows: Vec<Value> = file
        .prepare("SELECT id, game_id, line_text, timestamp, language, source, interface_text FROM game_lines")
        .unwrap()
        .query_map([], |row| {
            Ok(json!({
                "id": row.get::<_, String>(0)?, "game_id": row.get::<_, String>(1)?,
                "line_text": row.get::<_, String>(2)?, "timestamp": row.get::<_, f64>(3)?,
                "language": row.get::<_, String>(4)?, "source": row.get::<_, String>(5)?,
                "interface_text": row.get::<_, i64>(6)?,
            }))
        })
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    site.lines("lfg", json!(rows)).await;
    assert_eq!(site.one("夏").await["read"]["times"], 3);
    // Without their cards, none is said to be missing there.
    assert_eq!(site.get("/kanji").await["read"]["not_in_anki_in_all"], 0);
}

#[tokio::test]
async fn what_isnt_one_kanji_is_refused() {
    let site = Site::new();
    for path in ["/kanji/abc", "/kanji/%E3%81%86", "/kanji/%E6%B5%B7%E6%B5%B7"] {
        let (status, answer) = site.ask(Method::GET, path, Value::Null).await;
        assert_eq!((status, &answer["field"]), (400, &json!("kanji")), "{answer}");
    }
    let (status, answer) = site.ask(Method::GET, "/kanji?by=radical", Value::Null).await;
    assert_eq!((status, &answer["error"]), (400, &json!("“by” is “radical”. Send grade, jlpt or common.")));
    // One that is nowhere is an answer too.
    let nowhere = site.one("龘").await;
    assert_eq!((&nowhere["level"], &nowhere["words"]), (&json!("not_in_anki"), &json!([])));
}

#[tokio::test]
async fn at_most_a_hundred_words_are_sent() {
    let site = Site::new();
    site.app
        .run(|conn, _| {
            for n in 0..130 {
                conn.execute(
                    "INSERT INTO anki_card_words VALUES (?1, ?2)",
                    params![format!("海{n}"), 1 + n % 4],
                )?;
            }
            Ok(())
        })
        .await
        .unwrap();
    let sea = site.one("海").await;
    assert_eq!((sea["words"].as_array().unwrap().len(), &sea["words_in_all"]), (100, &json!(130)));
    // The best known first, and of those the shortest.
    assert_eq!(sea["words"][0], json!({ "word": "海3", "level": "well_known" }));
}
