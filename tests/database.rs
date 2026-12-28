//! The database as the rest of Michi sees it.

use chrono::{DateTime, NaiveDate, Utc};
use michi::model::{Entry, GoalKind, Hidden, IngestSource, PlanUnit, Source, new_id, utc_text};
use michi::{db, devices, goals, ingest};
use rusqlite::{Connection, params};
use serde_json::json;

fn fresh() -> Connection {
    let mut conn = Connection::open_in_memory().unwrap();
    db::prepare(&mut conn).unwrap();
    conn
}

fn at(text: &str) -> DateTime<Utc> {
    text.parse().unwrap()
}

/// Everything in the database: the schema and every row.
fn dump(conn: &Connection) -> Vec<String> {
    let texts = |sql: &str| -> Vec<String> {
        conn.prepare(sql)
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap()
    };
    let mut all = texts("SELECT coalesce(sql, name) FROM sqlite_master ORDER BY name");
    for table in tables(conn) {
        let mut statement = conn.prepare(&format!("SELECT * FROM {table}")).unwrap();
        let columns = statement.column_count();
        let mut rows = statement.query([]).unwrap();
        while let Some(row) = rows.next().unwrap() {
            let values: Vec<_> = (0..columns).map(|i| row.get_ref(i).unwrap()).collect();
            all.push(format!("{table} {values:?}"));
        }
    }
    all
}

fn tables(conn: &Connection) -> Vec<String> {
    conn.prepare(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name",
    )
    .unwrap()
    .query_map([], |row| row.get(0))
    .unwrap()
    .collect::<rusqlite::Result<_>>()
    .unwrap()
}

/// An entry with every column filled in.
fn full_entry(conn: &Connection) -> Entry {
    let token = devices::add(conn, "Pixel").unwrap();
    assert!(token.starts_with("michi_"));
    Entry {
        id: new_id(),
        activity_id: db::activities(conn).unwrap()[1].id.clone(),
        title: "サマーポケッツ".into(),
        start_at: at("2026-12-18T13:05:00.250Z"),
        end_at: Some(at("2026-12-18T14:00:00Z")),
        utc_offset_min: 540,
        seconds: Some(3120.5),
        chars: 9800,
        lines: 310,
        cards_mined: 4,
        source: Source::Gsm,
        via: Some("tidepool".into()),
        device_id: Some(devices::devices(conn).unwrap()[0].id.clone()),
        detail: Some(json!({ "speed": 11300, "scene": "海" })),
        edited: true,
        hidden: Hidden::Copy,
        source_key: Some("gsm:1:1797599100250".into()),
        updated_at: at("2026-12-18T14:00:01.007Z"),
    }
}

fn added(conn: &Connection, start: &str, end: &str) -> Entry {
    Entry {
        end_at: Some(at(end)),
        start_at: at(start),
        seconds: Some((at(end) - at(start)).num_seconds() as f64),
        source: Source::Added,
        id: new_id(),
        activity_id: db::activities(conn).unwrap()[2].id.clone(),
        title: String::new(),
        utc_offset_min: 0,
        chars: 0,
        lines: 0,
        cards_mined: 0,
        via: None,
        device_id: None,
        detail: None,
        edited: false,
        hidden: Hidden::No,
        source_key: None,
        updated_at: at(end),
    }
}

#[test]
fn migrations_make_every_table_and_running_them_again_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("new/folder/michi.db");

    let conn = db::open(&path).unwrap();
    assert_eq!(db::schema_version(&conn).unwrap(), 17);
    assert_eq!(
        tables(&conn),
        [
            "achievements",
            "activities",
            "anki_card_words",
            "anki_counts",
            "anki_days",
            "anki_decks",
            "anki_due",
            "anki_kanji_known",
            "anki_known",
            "anki_mined",
            "anki_note_types",
            "anki_origins",
            "anki_read_days",
            "anki_reviews",
            "anki_stages",
            "anki_words",
            "app_records",
            "app_works",
            "covers",
            "covers_before",
            "day_chars",
            "devices",
            "entries",
            "goals",
            "ingest_runs",
            "ingest_sources",
            "kanji_lines",
            "kanji_read",
            "line_words",
            "lines",
            "lines_gone",
            "milestones",
            "plans",
            "rest_days",
            "settings",
            "title_facts",
            "title_facts_before",
            "title_suggestions",
            "title_suggestions_before",
            "titles",
            "word_counts",
            "word_days",
            "word_lines",
            "word_works",
            "words",
            "zones",
        ]
    );
    let before = dump(&conn);
    drop(conn);

    let conn = db::open(&path).unwrap();
    assert_eq!(dump(&conn), before);
}

/// The tables of migrations 16 to 10. 15 only adds columns to one of 13.
const ACHIEVEMENTS: &str = "achievements";
const LINES: [&str; 3] = ["line_words", "lines_gone", "lines"];
const PLANS: [&str; 2] = ["plans", "rest_days"];
const KANJI: [&str; 5] =
    ["kanji_read", "kanji_lines", "anki_kanji_known", "anki_card_words", "anki_note_types"];
const WORDS: [&str; 6] = ["word_counts", "word_days", "word_lines", "word_works", "anki_words", "words"];
const ANKI_CARDS: [&str; 5] = ["anki_reviews", "anki_stages", "anki_due", "anki_mined", "anki_origins"];

/// What a dump has of the first two. Other tables have a column with the name `lines`.
const OF_LINES: [&str; 6] =
    ["line_words", "lines_gone", "TABLE lines (", "ON lines (", "autoindex_lines", ACHIEVEMENTS];

fn without_achievements(conn: &Connection) {
    conn.execute_batch(&format!("DROP TABLE {ACHIEVEMENTS}")).unwrap();
}

fn without_finish(conn: &Connection) {
    without_achievements(conn);
    conn.execute_batch("ALTER TABLE plans DROP COLUMN unit; ALTER TABLE plans DROP COLUMN length").unwrap();
}

fn without_lines(conn: &Connection) {
    without_finish(conn);
    for table in LINES {
        conn.execute_batch(&format!("DROP TABLE {table}")).unwrap();
    }
    conn.execute_batch("ALTER TABLE word_counts DROP COLUMN kept").unwrap();
}

fn without_plans(conn: &Connection) {
    without_lines(conn);
    for table in PLANS {
        conn.execute_batch(&format!("DROP TABLE {table}")).unwrap();
    }
}

fn without_kanji(conn: &Connection) {
    without_plans(conn);
    for table in KANJI {
        conn.execute_batch(&format!("DROP TABLE {table}")).unwrap();
    }
}

fn without_words(conn: &Connection) {
    without_kanji(conn);
    for table in WORDS {
        conn.execute_batch(&format!("DROP TABLE {table}")).unwrap();
    }
}

fn without_anki_cards(conn: &Connection) {
    without_words(conn);
    for table in ANKI_CARDS {
        conn.execute_batch(&format!("DROP TABLE {table}")).unwrap();
    }
}

#[test]
fn a_deeper_look_at_anki_changes_no_number_from_before() {
    let mut conn = fresh();
    db::insert_entry(&conn, &full_entry(&conn)).unwrap();
    conn.execute_batch(
        "INSERT INTO anki_days VALUES ('2026-12-18', 210, 140, 1500, 0.9, 12, 800, 'x');
         INSERT INTO anki_known VALUES ('2026-12-18', 3);
         INSERT INTO anki_counts VALUES ('2026-12-18', 5, 1, 1, 2, 1, 'x');
         INSERT INTO anki_decks VALUES (1, 'Mining', 5);",
    )
    .unwrap();
    without_anki_cards(&conn);
    conn.execute_batch("PRAGMA user_version = 9").unwrap();
    let before = dump(&conn);
    db::prepare(&mut conn).unwrap();
    assert_eq!(db::schema_version(&conn).unwrap(), 17);
    let mut after = dump(&conn);
    after.retain(|line| {
        !ANKI_CARDS
            .iter()
            .chain(&WORDS)
            .chain(&KANJI)
            .chain(&PLANS)
            .chain(&OF_LINES)
            .any(|name| line.contains(name))
    });
    assert_eq!(after, before);
}

#[test]
fn counting_words_changes_nothing_from_before() {
    let mut conn = fresh();
    db::insert_entry(&conn, &full_entry(&conn)).unwrap();
    without_words(&conn);
    conn.execute_batch("PRAGMA user_version = 10").unwrap();
    let before = dump(&conn);
    db::prepare(&mut conn).unwrap();
    assert_eq!(db::schema_version(&conn).unwrap(), 17);
    let mut after = dump(&conn);
    after.retain(|line| {
        !WORDS.iter().chain(&KANJI).chain(&PLANS).chain(&OF_LINES).any(|name| line.contains(name))
    });
    assert_eq!(after, before);
}

#[test]
fn plans_and_rest_days_change_nothing_from_before() {
    let mut conn = fresh();
    db::insert_entry(&conn, &full_entry(&conn)).unwrap();
    without_plans(&conn);
    conn.execute_batch("PRAGMA user_version = 12").unwrap();
    let before = dump(&conn);
    db::prepare(&mut conn).unwrap();
    assert_eq!(db::schema_version(&conn).unwrap(), 17);
    let mut after = dump(&conn);
    after.retain(|line| {
        !PLANS.iter().chain(&OF_LINES).chain(&["word_counts"]).any(|name| line.contains(name))
    });
    // That one has a column more since migration 14.
    let before: Vec<_> = before.into_iter().filter(|line| !line.contains("word_counts")).collect();
    assert_eq!(after, before);
}

#[test]
fn a_goal_to_finish_a_title_from_before_stays_in_characters() {
    let mut conn = fresh();
    conn.execute_batch(
        "INSERT INTO plans (id, kind, target, title, from_day, to_day, created_at)
             VALUES ('a', 'title', NULL, 'x', '2026-12-18', '2027-03-03', 'x'),
                    ('b', 'cards', 5, NULL, '2026-12-18', '2027-03-03', 'x');",
    )
    .unwrap();
    without_finish(&conn);
    conn.execute_batch("PRAGMA user_version = 14").unwrap();
    db::prepare(&mut conn).unwrap();
    let plans = michi::plans::all(&conn).unwrap();
    let units: Vec<_> = plans.iter().map(|plan| (plan.id.as_str(), plan.unit, plan.length)).collect();
    assert_eq!(units, [("a", Some(PlanUnit::Characters), None), ("b", None, None)]);
}

#[test]
fn kanji_change_nothing_from_before() {
    let mut conn = fresh();
    db::insert_entry(&conn, &full_entry(&conn)).unwrap();
    conn.execute_batch(
        "INSERT INTO word_works VALUES (1, 'gsm', 'a', 'Quest', 'visual_novels');
         INSERT INTO word_days VALUES (1, '2026-12-18', 100);
         INSERT INTO words VALUES (1, '海', '海');
         INSERT INTO word_counts (word, work, first_day, count) VALUES (1, 1, '2026-12-18', 3);
         INSERT INTO word_lines VALUES (7);
         INSERT INTO anki_words VALUES ('海', 1);",
    )
    .unwrap();
    without_kanji(&conn);
    conn.execute_batch("PRAGMA user_version = 11").unwrap();
    let before = dump(&conn);
    db::prepare(&mut conn).unwrap();
    assert_eq!(db::schema_version(&conn).unwrap(), 17);
    let mut after = dump(&conn);
    after.retain(|line| !KANJI.iter().chain(&PLANS).chain(&OF_LINES).any(|name| line.contains(name)));
    // The words have a column more, and nothing in it.
    let old = |line: &String| !line.contains("word_counts");
    assert!(
        after.iter().any(|line| line.starts_with("word_counts") && line.ends_with("Integer(3), Integer(0)]"))
    );
    after.retain(old);
    assert_eq!(after, before.into_iter().filter(old).collect::<Vec<_>>());
}

#[test]
fn the_text_of_lines_is_off_and_changes_nothing_from_before() {
    let mut conn = fresh();
    db::insert_entry(&conn, &full_entry(&conn)).unwrap();
    conn.execute_batch(
        "INSERT INTO word_works VALUES (1, 'gsm', 'a', 'Quest', 'visual_novels');
         INSERT INTO words VALUES (1, '海', '海');
         INSERT INTO word_counts (word, work, first_day, count) VALUES (1, 1, '2026-12-18', 3);
         INSERT INTO kanji_read VALUES ('海', 1, '2026-12-18', 3);",
    )
    .unwrap();
    without_lines(&conn);
    conn.execute_batch("PRAGMA user_version = 13").unwrap();
    let before = dump(&conn);
    db::prepare(&mut conn).unwrap();
    assert!(!michi::lines::keeps(&conn).unwrap());
    // The goals have two columns more since migration 15.
    let old = |line: &String| {
        !OF_LINES.iter().chain(&["word_counts", "TABLE plans"]).any(|name| line.contains(name))
    };
    let kept = |all: Vec<String>| all.into_iter().filter(old).collect::<Vec<_>>();
    assert_eq!(kept(dump(&conn)), kept(before));
    let count = "SELECT count FROM word_counts WHERE kept = 0";
    assert_eq!(conn.query_row(count, [], |row| row.get::<_, i64>(0)).unwrap(), 3);
}

#[test]
fn achievements_change_nothing_from_before() {
    let mut conn = fresh();
    db::insert_entry(&conn, &full_entry(&conn)).unwrap();
    without_achievements(&conn);
    conn.execute_batch("PRAGMA user_version = 15").unwrap();
    let before = dump(&conn);
    db::prepare(&mut conn).unwrap();
    assert!(michi::achievements::shows(&conn).unwrap());
    let mut after = dump(&conn);
    after.retain(|line| !line.contains(ACHIEVEMENTS));
    assert_eq!(after, before);
}

/// Takes away what migrations 9 to 16 made, to be at an older version again.
fn without_fixes(conn: &Connection) {
    without_anki_cards(conn);
    conn.execute_batch(
        "DROP TABLE title_suggestions_before; DROP TABLE covers_before; DROP TABLE title_facts_before;
         ALTER TABLE covers DROP COLUMN medium; ALTER TABLE title_facts DROP COLUMN own",
    )
    .unwrap();
}

#[test]
fn the_tables_for_covers_come_to_a_database_from_before_and_change_nothing_else() {
    let mut conn = fresh();
    db::insert_entry(&conn, &full_entry(&conn)).unwrap();
    without_fixes(&conn);
    conn.execute_batch(
        "DROP TABLE title_suggestions; DROP TABLE covers; DROP TABLE title_facts; PRAGMA user_version = 5",
    )
    .unwrap();
    let before = dump(&conn);
    db::prepare(&mut conn).unwrap();
    assert_eq!(db::schema_version(&conn).unwrap(), 17);
    let mut after = dump(&conn);
    after.retain(|line| {
        let new = ["covers", "title_facts", "title_suggestions"]
            .into_iter()
            .chain(ANKI_CARDS)
            .chain(WORDS)
            .chain(KANJI)
            .chain(PLANS)
            .chain(OF_LINES);
        !new.into_iter().any(|name| line.contains(name))
    });
    assert_eq!(after, before);
}

#[test]
fn jiten_can_be_a_source_and_every_cover_from_before_stays() {
    let mut conn = fresh();
    db::insert_entry(&conn, &full_entry(&conn)).unwrap();
    without_fixes(&conn);
    conn.execute_batch("DROP TABLE title_suggestions; DROP TABLE covers; DROP TABLE title_facts;").unwrap();
    conn.execute_batch(include_str!("../src/schema/006_covers.sql")).unwrap();
    let rows = "
        INSERT INTO title_facts VALUES
            ('0000000000000001', 'gsm', 'g1', '{\"name\": \"A\"}', 0, 'source', '2026-12-18T20:00:00.000Z', 'x'),
            ('0000000000000002', 'vndb', 'v1', '{}', 1, 'own', NULL, 'x'),
            ('0000000000000003', NULL, NULL, NULL, 1, 'none', NULL, 'x'),
            ('0000000000000004', NULL, NULL, NULL, 0, NULL, 'y', 'x');
        INSERT INTO covers VALUES
            ('0000000000000001', 'aa', 600, 900, 'gsm', NULL, 'gsm:1', x'0102', x'030405'),
            ('0000000000000002', 'bb', 300, 420, NULL, 'https://vndb.org/v1', 'upload', x'06', x'07');
        INSERT INTO title_suggestions VALUES
            ('0000000000000004', 0, 'tvmaze', '7', '{}', NULL, x'08'),
            ('0000000000000004', 1, 'openlibrary', 'OL1W', '{}', 'sexual', NULL);
        PRAGMA user_version = 6;";
    conn.execute_batch(rows).unwrap();
    // Only the rows: the tables themselves get another CHECK.
    let rows = |conn: &Connection| -> Vec<String> {
        dump(conn).into_iter().filter(|line| !line.starts_with("CREATE ")).collect()
    };
    let before = rows(&conn);
    assert!(conn.execute("UPDATE title_facts SET source = 'jiten' WHERE source = 'vndb'", []).is_err());

    db::prepare(&mut conn).unwrap();
    assert_eq!(db::schema_version(&conn).unwrap(), 17);
    // What migrations 8 and 9 add has tests of its own.
    without_fixes(&conn);
    conn.execute_batch("ALTER TABLE covers DROP COLUMN colours").unwrap();
    assert!(rows(&conn) == before, "a row has changed");
    let broken = conn.prepare("PRAGMA foreign_key_check").unwrap().exists([]).unwrap();
    assert!(!broken);
    for table in ["title_facts", "covers", "title_suggestions"] {
        conn.execute(&format!("UPDATE {table} SET source = 'jiten' WHERE source IS NOT NULL"), []).unwrap();
        assert!(conn.execute(&format!("UPDATE {table} SET source = 'anilist'"), []).is_err());
    }
    // The two tables still belong to the first.
    conn.execute("DELETE FROM title_facts WHERE title_id IN ('0000000000000001', '0000000000000004')", [])
        .unwrap();
    let count = |table: &str| -> i64 {
        conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |row| row.get(0)).unwrap()
    };
    assert_eq!((count("covers"), count("title_suggestions")), (1, 0));
}

#[test]
fn covers_from_before_get_their_colours_and_middle_size_and_keep_everything_else() {
    let mut conn = fresh();
    let mut png = std::io::Cursor::new(Vec::new());
    let sea = image::RgbImage::from_pixel(300, 420, image::Rgb([20, 120, 200]));
    sea.write_to(&mut png, image::ImageFormat::Png).unwrap();
    let cover = michi::pictures::cover(png.get_ref()).unwrap();
    without_fixes(&conn);
    conn.execute_batch("ALTER TABLE covers DROP COLUMN colours; PRAGMA user_version = 7").unwrap();
    let add = |id: &str, small: &[u8]| {
        conn.execute("INSERT INTO title_facts (title_id, cover, updated_at) VALUES (?1, 'own', 'x')", [id])
            .unwrap();
        conn.execute(
            "INSERT INTO covers VALUES (?1, ?1, 300, 420, NULL, NULL, 'upload', ?2, ?3)",
            params![id, small, cover.large],
        )
        .unwrap();
    };
    let (good, broken) = ("00000000000000aa", "00000000000000bb");
    add(good, &cover.small);
    add(broken, b"no picture");
    let rows = |conn: &Connection| -> Vec<(String, String, Vec<u8>, Vec<u8>)> {
        let mut all =
            conn.prepare("SELECT title_id, tag, small, large FROM covers ORDER BY title_id").unwrap();
        let all = all.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))).unwrap();
        all.map(Result::unwrap).collect()
    };
    let before = rows(&conn);

    db::prepare(&mut conn).unwrap();
    assert_eq!(rows(&conn), before);
    let colours = |id: &str| -> Option<serde_json::Value> {
        conn.query_row("SELECT colours FROM covers WHERE title_id = ?1", [id], |row| row.get(0)).unwrap()
    };
    // The same as if the cover came today.
    assert_eq!(colours(good), Some(serde_json::json!(cover.colours)));
    assert_eq!(colours(broken), None);
    let medium = |id: &str| -> Option<Vec<u8>> {
        conn.query_row("SELECT medium FROM covers WHERE title_id = ?1", [id], |row| row.get(0)).unwrap()
    };
    assert!(medium(good).is_some_and(|picture| picture.starts_with(&[0xff, 0xd8])));
    // It is made from the large picture, and that one is good.
    assert_eq!(medium(broken), medium(good));
    // Rows are copied as they are for Undo, so the columns have to be alike.
    let columns = |table: &str| -> Vec<String> {
        let mut all = conn.prepare(&format!("SELECT name FROM pragma_table_info('{table}')")).unwrap();
        all.query_map([], |row| row.get(0)).unwrap().map(Result::unwrap).collect()
    };
    for table in ["title_facts", "covers", "title_suggestions"] {
        assert_eq!(columns(table), columns(&format!("{table}_before")));
    }
}

#[cfg(unix)]
#[test]
fn a_new_data_folder_is_private() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    db::open(&dir.path().join("data/michi.db")).unwrap();
    let mode = std::fs::metadata(dir.path().join("data")).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
}

#[test]
fn two_programs_can_start_on_a_new_database_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("michi.db");
    std::thread::scope(|scope| {
        let opens: Vec<_> = (0..8).map(|_| scope.spawn(|| db::open(&path).map(drop))).collect();
        for open in opens {
            open.join().unwrap().unwrap();
        }
    });
    assert_eq!(db::activities(&db::open(&path).unwrap()).unwrap().len(), 6);
}

#[test]
fn a_database_from_a_newer_michi_is_left_alone() {
    let mut conn = fresh();
    conn.pragma_update(None, "user_version", 99).unwrap();
    let error = db::prepare(&mut conn).unwrap_err().to_string();
    assert!(error.contains("version 99"), "{error}");
    assert_eq!(db::schema_version(&conn).unwrap(), 99);
}

#[test]
fn a_new_database_has_the_six_activities_in_their_colours() {
    let conn = fresh();
    let found: Vec<_> = db::activities(&conn)
        .unwrap()
        .into_iter()
        .map(|a| (a.name, a.colour, a.builtin.unwrap(), a.archived))
        .collect();
    let expected = [
        ("Anki", 0, "anki"),
        ("Visual novels", 1, "visual_novels"),
        ("Reading", 2, "reading"),
        ("Watching", 3, "watching"),
        ("Listening", 4, "listening"),
        ("Study", 5, "study"),
    ]
    .map(|(name, colour, builtin)| (name.to_owned(), colour, builtin.to_owned(), false));
    assert_eq!(found, expected);
}

#[test]
fn a_renamed_activity_stays_renamed_and_the_defaults_dont_come_back() {
    let mut conn = fresh();
    conn.execute("UPDATE activities SET name = 'Novels', archived = 1 WHERE builtin = 'visual_novels'", [])
        .unwrap();
    conn.execute("DELETE FROM activities WHERE builtin = 'study'", []).unwrap();
    db::prepare(&mut conn).unwrap();
    let all = db::activities(&conn).unwrap();
    assert_eq!(all.len(), 5);
    assert_eq!((all[1].name.as_str(), all[1].archived), ("Novels", true));
}

#[test]
fn a_new_database_starts_days_at_four_in_london() {
    let conn = fresh();
    let cal = db::calendar(&conn).unwrap();
    assert_eq!(cal.rollover(), 4);
    assert_eq!(cal.zone_at(at("2026-07-01T00:00:00Z")), chrono_tz::Europe::London);
    // 03:59 and 04:00 British Summer Time.
    assert_eq!(cal.day_of(at("2026-07-10T02:59:00Z")), "2026-07-09".parse::<NaiveDate>().unwrap());
    assert_eq!(cal.day_of(at("2026-07-10T03:00:00Z")), "2026-07-10".parse::<NaiveDate>().unwrap());

    conn.execute("UPDATE settings SET value = '6' WHERE key = 'rollover_hour'", []).unwrap();
    conn.execute("INSERT INTO zones VALUES ('2026-08-01T00:00:00.000Z', 'Asia/Tokyo')", []).unwrap();
    let cal = db::calendar(&conn).unwrap();
    assert_eq!(cal.rollover(), 6);
    assert_eq!(cal.zone_at(at("2026-08-02T00:00:00Z")), chrono_tz::Asia::Tokyo);

    conn.execute("UPDATE settings SET value = 'four' WHERE key = 'rollover_hour'", []).unwrap();
    assert!(db::calendar(&conn).unwrap_err().to_string().contains("four"));
}

#[test]
fn an_entry_comes_back_as_it_went_in() {
    let conn = fresh();
    let entry = full_entry(&conn);
    db::insert_entry(&conn, &entry).unwrap();
    assert_eq!(db::entry(&conn, &entry.id).unwrap(), Some(entry.clone()));
    assert_eq!(db::entry(&conn, "nothing").unwrap(), None);

    let stored: String = conn.query_row("SELECT start_at FROM entries", [], |row| row.get(0)).unwrap();
    assert_eq!(stored, "2026-12-18T13:05:00.250Z");

    // The same thing from the same source isn't added twice.
    let again = Entry { id: new_id(), ..entry };
    assert!(db::insert_entry(&conn, &again).is_err());
}

#[test]
fn a_running_timer_comes_back_and_there_is_only_one() {
    let conn = fresh();
    let timer = |start: &str| Entry {
        end_at: None,
        seconds: None,
        source: Source::Timer,
        ..added(&conn, start, "2026-12-18T20:00:00Z")
    };
    let first = timer("2026-12-18T10:00:00Z");
    db::insert_entry(&conn, &first).unwrap();
    assert_eq!(db::entry(&conn, &first.id).unwrap(), Some(first));
    assert!(db::insert_entry(&conn, &timer("2026-12-18T11:00:00Z")).is_err());

    // Stopped timers don't get in each other's way.
    conn.execute("UPDATE entries SET end_at = '2026-12-18T10:30:00.000Z', seconds = 1800", []).unwrap();
    db::insert_entry(&conn, &timer("2026-12-18T11:00:00Z")).unwrap();
}

#[test]
fn entries_between_finds_the_ones_that_overlap() {
    let conn = fresh();
    for (start, end) in [
        ("2026-12-18T03:00:00Z", "2026-12-18T04:00:00Z"), // ends as the day starts
        ("2026-12-18T03:30:00Z", "2026-12-18T04:30:00Z"), // runs into the day
        ("2026-12-18T12:00:00Z", "2026-12-18T13:00:00Z"),
        ("2026-12-19T03:30:00Z", "2026-12-19T04:30:00Z"), // runs out of it
        ("2026-12-19T04:00:00Z", "2026-12-19T05:00:00Z"), // starts as it ends
    ] {
        db::insert_entry(&conn, &added(&conn, start, end)).unwrap();
    }
    let cal = db::calendar(&conn).unwrap();
    let day: NaiveDate = "2026-12-18".parse().unwrap();
    let found =
        db::entries_between(&conn, cal.day_start(day), cal.day_start(day.succ_opt().unwrap())).unwrap();
    let starts: Vec<_> = found.iter().map(|e| utc_text(e.start_at)).collect();
    assert_eq!(starts, ["2026-12-18T03:30:00.000Z", "2026-12-18T12:00:00.000Z", "2026-12-19T03:30:00.000Z"]);
}

#[test]
fn the_database_refuses_entries_that_make_no_sense() {
    let conn = fresh();
    let good = added(&conn, "2026-12-18T10:00:00Z", "2026-12-18T11:00:00Z");
    let bad = [
        ("ends before it starts", Entry { end_at: Some(at("2026-12-18T09:00:00Z")), ..good.clone() }),
        ("never ends, but isn't a timer", Entry { end_at: None, seconds: None, ..good.clone() }),
        ("ended without a time", Entry { seconds: None, ..good.clone() }),
        ("less than no time", Entry { seconds: Some(-1.0), ..good.clone() }),
        ("no such activity", Entry { activity_id: "gone".into(), ..good.clone() }),
        ("no such offset", Entry { utc_offset_min: 6000, ..good.clone() }),
        ("detail that isn't an object", Entry { detail: Some(json!([1])), ..good.clone() }),
    ];
    for (why, entry) in bad {
        assert!(db::insert_entry(&conn, &entry).is_err(), "{why}");
    }
    db::insert_entry(&conn, &good).unwrap();
    // A time in another format would sort wrongly.
    for time in ["2026-12-18 10:00:00", "2026-12-18T10:00:00Z", "2026-12-18T10:00:00.000+00:00"] {
        assert!(conn.execute("UPDATE entries SET start_at = ?1", [time]).is_err(), "{time}");
    }
}

#[test]
fn every_word_the_code_knows_is_one_the_database_takes() {
    let conn = fresh();
    for &source in Source::ALL {
        let entry = Entry { source, ..added(&conn, "2026-12-18T10:00:00Z", "2026-12-18T11:00:00Z") };
        db::insert_entry(&conn, &entry).unwrap();
        assert_eq!(db::entry(&conn, &entry.id).unwrap().unwrap().source, source);
    }
    for &kind in GoalKind::ALL {
        conn.execute(
            "INSERT INTO goals (id, kind, target, effective_from, created_at) VALUES (?1, ?2, 5, '2026-12-01', '')",
            params![new_id(), kind],
        )
        .unwrap();
    }
    let sources: Vec<IngestSource> = conn
        .prepare("SELECT name FROM ingest_sources ORDER BY rowid")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap();
    assert_eq!(sources, IngestSource::ALL);
}

#[test]
fn a_changed_goal_leaves_earlier_days_with_the_old_one() {
    let conn = fresh();
    let add = |target: i64, from: &str, to: Option<&str>| {
        conn.execute(
            "INSERT INTO goals (id, kind, target, effective_from, effective_to, created_at)
             VALUES (?1, 'daily_minutes', ?2, ?3, ?4, '')",
            params![new_id(), target, from, to],
        )
    };
    add(60, "2026-12-01", Some("2026-12-18")).unwrap();
    add(120, "2026-12-18", None).unwrap();
    let target = |day: &str| -> Vec<i64> {
        goals::goals_on(&conn, day.parse().unwrap()).unwrap().iter().map(|g| g.target).collect()
    };
    assert_eq!(target("2026-11-30"), [0; 0]);
    assert_eq!(target("2026-12-17"), [60]);
    assert_eq!(target("2026-12-18"), [120]);

    assert!(add(90, "2026-12-20", None).is_err(), "two current goals of one kind");
    assert!(add(0, "2026-12-20", Some("2026-12-21")).is_err(), "a goal of nothing");
    assert!(add(90, "2026-12-20", Some("2026-12-20")).is_err(), "a goal for no days");
}

#[test]
fn a_token_is_kept_only_as_a_hash_and_can_be_revoked_and_replaced() {
    let conn = fresh();
    let token = devices::add(&conn, " Pixel ").unwrap();
    assert_eq!(token.len(), "michi_".len() + 64);
    assert!(!dump(&conn).iter().any(|row| row.contains(&token["michi_".len()..])));
    let kept: String =
        conn.query_row("SELECT token_hash FROM devices WHERE name = 'Pixel'", [], |row| row.get(0)).unwrap();
    assert_eq!(kept, devices::token_hash(&token));
    // The known SHA-256 of "abc".
    assert_eq!(
        devices::token_hash("abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );

    assert!(devices::add(&conn, "pixel").unwrap_err().to_string().contains("already"));
    assert!(devices::add(&conn, "  ").is_err());
    devices::revoke(&conn, "pixel").unwrap();
    assert!(devices::revoke(&conn, "Pixel").is_err());
    assert_ne!(devices::add(&conn, "Pixel").unwrap(), token);

    let all = devices::devices(&conn).unwrap();
    assert_eq!(all.iter().map(|d| d.revoked_at.is_some()).collect::<Vec<_>>(), [true, false]);
}

#[test]
fn a_run_is_noted_on_itself_and_on_its_source() {
    let mut conn = fresh();
    let state = |conn: &Connection| -> (String, Option<String>) {
        conn.query_row("SELECT status, detail FROM ingest_sources WHERE name = 'telly'", [], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .unwrap()
    };
    assert_eq!(state(&conn), ("never".into(), None));

    let run = ingest::start_run(&conn, IngestSource::Telly).unwrap();
    ingest::finish_run(&mut conn, &run, Err("The file isn't a Telly log.")).unwrap();
    assert_eq!(state(&conn), ("error".into(), Some("The file isn't a Telly log.".into())));

    let run = ingest::start_run(&conn, IngestSource::Telly).unwrap();
    let counts = ingest::Counts { added: 12, updated: 1, skipped: 340 };
    let report = ingest::Report { counts, ..Default::default() };
    ingest::finish_run(&mut conn, &run, Ok(&report)).unwrap();
    assert_eq!(state(&conn), ("ok".into(), None));
    let kept: (i64, i64, i64, bool) = conn
        .query_row("SELECT added, updated, skipped, ok FROM ingest_runs WHERE id = ?1", [&run], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })
        .unwrap();
    assert_eq!(kept, (12, 1, 340, true));
}
