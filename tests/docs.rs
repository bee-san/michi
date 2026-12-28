//! Runs every example in docs/API.md with curl, in order, against a server on
//! a real port, and compares the answers with the ones in the document.
//!
//! After a change to the API, write the new answers into it with
//!     MICHI_UPDATE_DOCS=1 cargo test --test docs

mod common;
#[path = "common/dictionary.rs"]
mod dictionary;

use std::collections::HashMap;
use std::process::Command;
use std::sync::atomic::{AtomicI64, Ordering};

use chrono::{DateTime, Duration, Utc};
use michi::anki::Place;
use michi::api::{self, Anki, App};
use michi::lookup::Ask;
use michi::model::{Entry, Hidden, Source, new_id, utc_text};
use michi::{db, devices, goals, model::GoalKind};
use rusqlite::{Connection, params};
use serde_json::Value;

const DOCUMENT: &str = "docs/API.md";

/// The files the examples send.
const APPS: [(&str, &str); 6] = [
    ("gsm.db", include_str!("apps_data/gsm.sql")),
    ("lfg.db", include_str!("apps_data/lfg.sql")),
    ("bsm.db", include_str!("apps_data/bsm.sql")),
    ("reading-log.sqlite", include_str!("apps_data/gromit.sql")),
    ("telly-log.sqlite", include_str!("apps_data/telly.sql")),
    ("tidepool.db", include_str!("apps_data/tidepool.sql")),
];

/// Minutes that have passed since the examples began.
static PASSED: AtomicI64 = AtomicI64::new(0);

/// Friday 18 December 2026, 20:00 in London.
fn clock() -> DateTime<Utc> {
    at("2026-12-18T20:00:00Z") + Duration::minutes(PASSED.load(Ordering::Relaxed))
}

fn at(text: &str) -> DateTime<Utc> {
    text.parse().unwrap()
}

/// The log the examples ask about: a goal of two hours, reached every day
/// since the 7th.
fn fill(conn: &Connection) {
    let start = "2026-12-01".parse().unwrap();
    for (kind, target) in [(GoalKind::DailyMinutes, 120), (GoalKind::WeeklyMinutes, 960)] {
        goals::set(conn, kind, None, Some(target), start, at("2026-12-01T12:00:00Z")).unwrap();
    }
    let activities = db::activities(conn).unwrap();
    let add = |activity: usize, title: &str, source: Source, start: String, minutes: i64, chars: i64| {
        let start = at(&start);
        let entry = Entry {
            id: new_id(),
            activity_id: activities[activity].id.clone(),
            title: title.into(),
            start_at: start,
            end_at: Some(start + Duration::minutes(minutes)),
            utc_offset_min: 0,
            seconds: Some(minutes as f64 * 60.0),
            chars,
            lines: chars / 30,
            cards_mined: i64::from(chars > 0) * 3,
            source,
            via: None,
            device_id: None,
            detail: None,
            edited: false,
            hidden: Hidden::No,
            source_key: Some(format!("{}:{}", source.as_str(), utc_text(start))),
            updated_at: start,
        };
        db::insert_entry(conn, &entry).unwrap();
    };
    for day in 7..=17 {
        let time = |hour| format!("2026-12-{day:02}T{hour}:00:00Z");
        add(1, "Summer Pockets", Source::Gsm, time("18"), 90 + day, 9000 + day * 100);
        add(3, "Yuru Camp 3", Source::Telly, time("21"), 24, 0);
    }
    add(0, "", Source::Anki, "2026-12-18T08:10:00Z".into(), 25, 0);
    add(1, "Summer Pockets", Source::Gsm, "2026-12-18T13:05:00Z".into(), 55, 9800);
    add(3, "Yuru Camp 5", Source::Telly, "2026-12-18T18:15:00Z".into(), 48, 0);
    for day in 7..=18 {
        conn.execute(
            "INSERT INTO anki_days VALUES (?1, ?2, ?3, 1500, 0.9, 12, ?4, '')",
            params![format!("2026-12-{day:02}"), 190 + day, 122 + day, 800 + day],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO anki_reviews VALUES (?1, ?2, ?3, 1440)",
            params![format!("2026-12-{day:02}"), 90 + day, 78 + day],
        )
        .unwrap();
    }
    conn.execute_batch(
        "INSERT INTO anki_stages VALUES ('2026-12-07', 310, 9, 240, 560), ('2026-12-15', 298, 11, 246, 571);
         INSERT INTO anki_counts VALUES ('2026-12-18', 1290, 298, 11, 817, 164, '2026-12-18T19:52:10.000Z');
         INSERT INTO anki_due VALUES ('2026-12-17', 12), ('2026-12-18', 30), ('2026-12-19', 74), ('2026-12-22', 41), ('2027-01-09', 26);
         INSERT INTO anki_mined VALUES ('2026-11-08', 60, 41, 0, 2), ('2026-12-12', 33, 9, 18, 0);
         INSERT INTO anki_origins VALUES ('deck', 'Japanese::Mining', 1290, 818), ('game', 'SummerPockets', 210, 131),
             ('show', 'yuru camp', 24, 20);",
    )
    .unwrap();
}

/// 130 words in two titles, and 110 of them on cards.
fn fill_words(conn: &Connection) {
    conn.execute_batch(
        "INSERT INTO word_works VALUES (1, 'gsm', 'a', 'Summer Pockets', 'visual_novels'), (2, 'gsm', 'b', 'こころ', 'reading');
         INSERT INTO word_days VALUES (1, '2026-12-08', 24000), (1, '2026-12-15', 21000), (2, '2026-12-16', 4000);
         INSERT INTO settings (key, value) VALUES ('words_since', '2026-12-08');",
    )
    .unwrap();
    for id in 1..=130 {
        let word = match id {
            129 => "灯台".to_owned(),
            130 => "面影".to_owned(),
            _ => format!("語{id}"),
        };
        conn.execute("INSERT INTO words VALUES (?1, ?2, ?2)", params![id, word]).unwrap();
        let day = if id <= 90 || id > 128 { "2026-12-08" } else { "2026-12-15" };
        conn.execute(
            "INSERT INTO word_counts (word, work, first_day, count) VALUES (?1, 1, ?2, ?3)",
            params![id, day, 3 + id % 5],
        )
        .unwrap();
        if id <= 110 {
            conn.execute("INSERT INTO anki_words VALUES (?1, ?2)", params![word, id <= 88]).unwrap();
        }
    }
    conn.execute_batch(
        "INSERT INTO word_counts (word, work, first_day, count) VALUES (129, 2, '2026-12-16', 4), (130, 2, '2026-12-16', 2);
         INSERT INTO words VALUES (131, '下宿', '下宿');
         INSERT INTO word_counts (word, work, first_day, count) VALUES (131, 2, '2026-12-16', 2);",
    )
    .unwrap();
}

/// Cards with a few kanji, and those of two days of reading.
fn fill_kanji(conn: &Connection) {
    conn.execute_batch(
        "INSERT INTO anki_card_words VALUES ('海', 4), ('青い', 4), ('海賊', 3), ('海岸', 2), ('航海', 1), ('嘘', 3);
         INSERT INTO anki_kanji_known VALUES ('海', '2026-10-02', 1), ('海', '2026-10-20', 0), ('海', '2026-11-03', 1),
             ('青', '2026-11-12', 1), ('賊', '2026-12-09', 1), ('嘘', '2026-12-15', 1);
         INSERT INTO kanji_read VALUES ('海', 1, '2026-12-08', 14), ('海', 2, '2026-12-16', 3), ('灯', 1, '2026-12-08', 11),
             ('灯', 2, '2026-12-16', 4), ('面', 2, '2026-12-16', 5), ('宿', 2, '2026-12-16', 2);",
    )
    .unwrap();
}

/// What the sites said to the requests in the document.
fn recorded(ask: &Ask) -> anyhow::Result<Vec<u8>> {
    let file = match ask.url.as_str() {
        "https://api.jiten.moe/api/media-deck/get-media-decks?deckIds=78" => "jiten-summer-pockets",
        "https://api.tvmaze.com/search/shows?q=Yuru%20Camp" => "tvmaze-yuru-camp",
        "https://api.tvmaze.com/shows/53783?embed=akas" => "tvmaze-show-53783",
        _ => return Ok(cover()),
    };
    Ok(std::fs::read(format!("tests/lookup_data/{file}.json"))?)
}

fn cover() -> Vec<u8> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(420, 600).write_to(&mut bytes, image::ImageFormat::Png).unwrap();
    bytes.into_inner()
}

/// Runs a command as it is in the document. Gives the status and the body.
fn run(command: &str, folder: &std::path::Path, variables: &HashMap<&str, String>) -> (String, String) {
    let script = format!("curl() {{ command curl -sS -w '\\n%{{http_code}}' \"$@\"; }}\n{command}");
    let output =
        Command::new("sh").arg("-c").arg(script).current_dir(folder).envs(variables).output().unwrap();
    assert!(output.status.success(), "{command}\n{}", String::from_utf8_lossy(&output.stderr));
    let text = String::from_utf8(output.stdout).unwrap();
    let (body, status) = text.rsplit_once('\n').unwrap();
    (status.to_owned(), body.to_owned())
}

/// The ID of a title comes from that of its activity: 16 hex digits.
fn is_title_id(text: &str) -> bool {
    text.len() == 16 && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// IDs are new each time, runs are noted with the real time, and the version
/// changes with every release.
fn without_ids(mut value: Value) -> Value {
    match &mut value {
        Value::String(text) if uuid::Uuid::parse_str(text).is_ok() || is_title_id(text) => {
            return "an ID".into();
        }
        // The address of a picture has the ID of its title in it.
        Value::String(text) if text.starts_with("/api/v1/titles/") => return "an address".into(),
        Value::Array(items) => items.iter_mut().for_each(|item| *item = without_ids(item.take())),
        Value::Object(fields) => {
            for (name, field) in fields.iter_mut() {
                *field = match name.as_str() {
                    "version" => "a version".into(),
                    "checked_at" | "started_at" | "finished_at" if field.is_string() => "a time".into(),
                    _ => without_ids(field.take()),
                };
            }
        }
        _ => {}
    }
    value
}

#[tokio::test(flavor = "multi_thread")]
async fn every_example_in_the_document_answers_as_it_says() {
    let folder = tempfile::tempdir().unwrap();
    let conn = db::open(&folder.path().join("michi.db")).unwrap();
    let token = devices::add(&conn, "Study bot").unwrap();
    let reader = devices::add_read_only(&conn, "Desk display").unwrap();
    devices::add(&conn, "Old bot").unwrap();
    conn.execute("UPDATE devices SET created_at = '2026-12-01T12:00:00.000Z'", []).unwrap();
    let old_bot = devices::devices(&conn).unwrap().pop().unwrap().id;
    fill(&conn);
    fill_words(&conn);
    fill_kanji(&conn);
    for (name, sql) in APPS {
        Connection::open(folder.path().join(name)).unwrap().execute_batch(sql).unwrap();
    }
    let mut app = App::new(conn, "michi.example");
    app.clock = clock;
    app.ask = Some(std::sync::Arc::new(recorded));
    app.words = Some(dictionary::path());
    std::fs::write(folder.path().join("cover.png"), cover()).unwrap();
    let anki = common::three_days();
    anki.note_type(1794000000000, "Mining", &["Expression", "Reading", "Sentence"]);
    for (note, word, reading) in [(1001, "海", "うみ"), (1002, "青い", "あおい"), (1003, "海賊", "かいぞく")]
    {
        anki.note(note, 1794000000000, &[word, reading, "夏の海は、とても青いね。"]);
    }
    app.anki =
        Some(Anki { place: Place::Folder(anki.folder().to_owned()), copies: folder.path().to_owned() });
    let site = app.clone();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, api::router(app)).await });

    let document = std::fs::read_to_string(DOCUMENT).unwrap();
    let mut variables = HashMap::from([("MICHI", address), ("READER", reader.clone()), ("DEVICE", old_bot)]);
    let mut updated = String::new();
    let mut rest = document.as_str();
    let mut examples = 0;
    // A command in a block of `sh`, then its status and answer in one of
    // `json`. Other blocks are left alone.
    while let Some((before, after)) = rest.split_once("```sh\ncurl ") {
        let (command, after) = after.split_once("\n```\n").expect("a block ends");
        let (between, after) = after.split_once("```json ").expect("an answer comes after a command");
        let (status, after) = after.split_once('\n').unwrap();
        let (answer, after) = after.split_once("\n```").expect("a block ends");
        rest = after;
        examples += 1;

        if command.contains("/timer/stop") {
            PASSED.fetch_add(25, Ordering::Relaxed);
        }
        if command.contains("/ingest/telly") && command.contains("file=") {
            // The log the other examples ask about didn't come from an app.
            site.run(|conn, _| Ok(conn.execute_batch("DELETE FROM entries")?)).await.unwrap();
        }
        let command = format!("curl {command}");
        let (found_status, body) = run(&command, folder.path(), &variables);
        let found: Value = serde_json::from_str(&body).unwrap_or_else(|_| panic!("{command}\n{body}"));
        if let Some(titles) = found["titles"].as_array().filter(|_| command.contains("/titles\"")) {
            let id = |title: &Value| title["id"].as_str().unwrap().to_owned();
            variables.insert("TITLE", id(&titles[0]));
            variables.insert("OTHER", id(titles.last().unwrap()));
        }
        if let Some(id) = found["id"].as_str().filter(|id| !is_title_id(id)) {
            let name = match () {
                () if found.get("position").is_some() => "ACTIVITY",
                () if found.get("days_left").is_some() => "PLAN",
                () => "ENTRY",
            };
            variables.insert(name, id.to_owned());
        }

        let same = found_status == status
            && serde_json::from_str::<Value>(answer)
                .is_ok_and(|answer| without_ids(answer) == without_ids(found.clone()));
        let answer = if same { answer.to_owned() } else { serde_json::to_string_pretty(&found).unwrap() };
        if !same && std::env::var_os("MICHI_UPDATE_DOCS").is_none() {
            panic!("{DOCUMENT} has another answer for\n{command}\nThe real one is {found_status}\n{answer}");
        }
        updated += &format!("{before}```sh\n{command}\n```\n{between}```json {found_status}\n{answer}\n```");
    }
    updated += rest;
    assert_eq!(examples, document.matches("```sh\n").count(), "a block of sh isn't one curl");
    assert!(!updated.contains(&token) && !updated.contains(&reader));
    if updated != document {
        std::fs::write(DOCUMENT, updated).unwrap();
    }

    // Every call the server has is in the document.
    let router = std::fs::read_to_string("src/api/mod.rs").unwrap();
    let calls: Vec<_> = router
        .split(".route(\"")
        .skip(1)
        .map(|route| route.split('"').next().unwrap())
        .filter(|path| path.len() > 1 && !path.starts_with("/api"))
        .collect();
    assert!(calls.len() >= 15, "{calls:?}");
    for path in calls {
        assert!(document.contains(&format!("{path}`")), "{path} isn't in {DOCUMENT}");
    }
}
