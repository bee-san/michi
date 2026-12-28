//! Words, from a line to what a device is told. The dictionary here has a few
//! words only (common/dictionary.rs).

mod common;
#[path = "common/site.rs"]
mod site;

use axum::http::Method;
use michi::api;
use michi::words::Splitter;
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use site::{Site, dictionary, line};

const GSM: &str = include_str!("apps_data/gsm.sql");
const LFG: &str = include_str!("apps_data/lfg.sql");

fn words(line: &str) -> Vec<String> {
    let splitter = Splitter::open(&dictionary::path()).unwrap();
    splitter.words(line).unwrap().into_iter().map(|word| word.word).collect()
}

#[test]
fn a_line_becomes_its_words_in_their_dictionary_form() {
    assert_eq!(words("夏の海は、とても青いね。"), ["夏", "海", "とても", "青い"]);
    assert_eq!(words("食べて散歩する"), ["食べる", "散歩"]);
    assert_eq!(words(""), [""; 0]);
}

#[test]
fn spellings_of_a_word_are_one() {
    let splitter = Splitter::open(&dictionary::path()).unwrap();
    let found = splitter.words("海うみ").unwrap();
    assert_eq!(found.iter().map(|word| word.key.as_str()).collect::<Vec<_>>(), ["海", "海"]);
    assert_eq!(found[1].word, "うみ");
}

#[test]
fn names_numbers_and_single_kana_are_no_words() {
    assert_eq!(words("東京は三"), [""; 0]);
    assert_eq!(words("太郎は夏目漱石"), [""; 0]);
    assert_eq!(words("え"), [""; 0]);
    assert_eq!(words("事"), [""; 0]);
    // Not in the dictionary.
    assert_eq!(words("鬱鬱"), [""; 0]);
    // Snow is a word, and here it is somebody.
    assert_eq!(words("雪は青い"), ["雪", "青い"]);
    assert_eq!(words("雪ちゃんは青い"), ["青い"]);
    assert_eq!(words("太郎雪"), [""; 0]);
    // Who says it isn't a part of it.
    assert_eq!(words("【雪】海"), ["海"]);
    assert_eq!(words("雪「海」"), ["海"]);
}

#[test]
fn a_verb_that_only_helps_another_doesnt_count() {
    assert_eq!(words("食べてみる"), ["食べる"]);
    assert_eq!(words("海みる"), ["海", "みる"]);
}

#[test]
fn a_very_long_line_is_split_in_parts() {
    assert_eq!(words(&"海は".repeat(30_000)).len(), 30_000);
}

#[test]
fn a_card_is_about_one_word_or_none() {
    let splitter = Splitter::open(&dictionary::path()).unwrap();
    let on_card = |text: &str| splitter.on_card(text).unwrap().map(|word| word.key);
    assert_eq!(on_card("うみ").as_deref(), Some("海"));
    assert_eq!(on_card("静かに").as_deref(), Some("静か"));
    assert_eq!(on_card("散歩する").as_deref(), Some("散歩"));
    assert_eq!(on_card("夏の海"), None);
    assert_eq!(on_card("東京"), None);
}

#[tokio::test]
async fn words_are_counted_when_lines_come_and_the_lines_are_not_kept() {
    let site = Site::new(true);
    site.rows(json!([
        line("a", "2026-12-16T10:00:00Z", "夏の海は、とても青いね。"),
        line("b", "2026-12-17T10:00:00Z", "夏の海と散歩"),
        // At night, so it still is the 17th.
        line("c", "2026-12-18T02:00:00Z", "雪"),
    ]))
    .await;
    let stats = site.stats("?from=2026-12-15&to=2026-12-18").await;
    let new: Vec<_> = stats["rows"].as_array().unwrap().iter().map(|row| row["new_words"].clone()).collect();
    assert_eq!(new, [0, 4, 2, 0]);
    assert_eq!(stats["new_words"], 6);
    assert_eq!(stats["characters"], 10 + 6 + 1);
    // Too little was read to say how many there are in 10,000 characters.
    assert_eq!(stats["per_10000"], Value::Null);
    assert_eq!(stats["met"], Value::Null);
    let title = &stats["titles"][0];
    assert_eq!((&title["title"], &title["new_words"]), (&json!("Quest"), &json!(6)));
    assert!(title["title_id"].is_string(), "{title}");

    let everything = site.everything().await;
    assert!(everything.contains("散歩"), "{everything}");
    for part in ["夏の", "の海", "青いね", "海と", "とても青い"] {
        assert!(!everything.contains(part), "{part} was kept");
    }
}

#[tokio::test]
async fn a_line_counts_once_however_often_it_comes() {
    let site = Site::new(true);
    let rows = json!([line("a", "2026-12-17T10:00:00Z", "夏の海")]);
    site.rows(rows.clone()).await;
    let before = site.stats("").await;
    site.rows(rows).await;
    assert_eq!(site.stats("").await, before);
    // Earlier days can come later. The word is from there then.
    site.rows(json!([line("z", "2026-12-10T10:00:00Z", "海")])).await;
    let after = site.stats("?from=2026-12-10&to=2026-12-10").await;
    assert_eq!((&after["new_words"], &after["first_day"]), (&json!(1), &json!("2026-12-10")));
}

#[tokio::test]
async fn a_file_is_read_for_its_words_and_changes_nothing_in_the_log() {
    let site = Site::new(true);
    for (sql, source, lines) in [(GSM, "gsm", 15), (LFG, "lfg", 3)] {
        let (status, told) = site.upload("/words", sql).await;
        assert_eq!(status, 200, "{told}");
        assert_eq!((&told["source"], &told["lines"]), (&json!(source), &json!(lines)), "{told}");
        let (_, again) = site.upload("/words", sql).await;
        assert_eq!((&again["lines"], &again["new_words"]), (&json!(0), &json!(0)));
        assert_eq!(again["note"], "Nothing new in this file.");
    }
    let stats = site.stats("?from=2026-12-01").await;
    assert_eq!(stats["new_words"], 4);
    // It isn't in the log, so it has no page, but its name.
    assert_eq!(stats["titles"][0]["title"], "サマーポケッツ");
    assert_eq!(stats["titles"][0]["title_id"], Value::Null);
    let (_, status) = site.ask(Method::GET, "/ingest/status", "text/plain", vec![]).await;
    assert!(
        status["sources"].as_array().unwrap().iter().all(|source| source["status"] == "never"),
        "{status}"
    );
    let (_, titles) = site.ask(Method::GET, "/titles", "text/plain", vec![]).await;
    assert_eq!(titles["titles"], json!([]));
}

#[tokio::test]
async fn a_file_whose_words_were_counted_before_kanji_were_still_brings_its_kanji() {
    let site = Site::new(true);
    site.upload("/words", GSM).await;
    site.sql("DELETE FROM kanji_read; DELETE FROM kanji_lines".into()).await;
    let (_, told) = site.upload("/words", GSM).await;
    assert_eq!((&told["lines"], &told["new_words"]), (&json!(0), &json!(0)));
    assert_eq!(told["note"], "Added the kanji of 15 lines. The words were there already.");
    assert_eq!(site.stats("?from=2026-12-01").await["new_words"], 4);
    let (_, kanji) = site.ask(Method::GET, "/kanji/%E6%B5%B7", "text/plain", vec![]).await;
    assert_eq!(kanji["read"]["times"], 15);
    let (_, again) = site.upload("/words", GSM).await;
    assert_eq!(again["note"], "Nothing new in this file.");
}

#[tokio::test]
async fn the_copy_of_a_line_in_the_other_app_is_the_same_line() {
    let site = Site::new(true);
    site.upload("/words", LFG).await;
    let copies = LFG_IN_GSM.replace("ID", "phone|l1");
    let (_, told) = site.upload("/words", &format!("{GSM}{copies}")).await;
    assert_eq!(told["lines"], 15, "{told}");
}

const LFG_IN_GSM: &str = "INSERT INTO game_lines (id, game_name, line_text, timestamp, game_id)
    VALUES ('ID', 'Quest', '夏の海は、とても青いね。', unixepoch('2026-12-18 16:00:00'), 'g3');";

#[tokio::test]
async fn an_ordinary_import_counts_words_too_and_the_upload_after_it_adds_none() {
    let site = Site::new(true);
    let (status, _) = site.upload("/ingest/gsm", GSM).await;
    assert_eq!(status, 200);
    assert_eq!(site.stats("").await["new_words"], 4);
    let (_, told) = site.upload("/words", GSM).await;
    assert_eq!(told["lines"], 0);
}

#[tokio::test]
async fn without_a_dictionary_the_rest_goes_on() {
    let site = Site::new(false);
    let answer = site.rows(json!([line("a", "2026-12-17T10:00:00Z", "夏の海")])).await;
    assert_eq!(answer["problems"], json!([]));
    let stats = site.stats("").await;
    assert_eq!((&stats["counting"], &stats["new_words"]), (&json!(false), &json!(0)));
    let (status, told) = site.upload("/words", GSM).await;
    assert_eq!(status, 501, "{told}");
}

#[tokio::test]
async fn a_dictionary_that_cant_be_read_stops_no_import() {
    let mut site = Site::new(true);
    let broken = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(broken.path(), "not a dictionary").unwrap();
    site.0.words = Some(broken.path().to_owned());
    let answer = site.rows(json!([line("a", "2026-12-17T10:00:00Z", "夏の海")])).await;
    assert_eq!((&answer["added"], &answer["problems"]), (&json!(1), &json!([])));
    // It isn't noted as counted, so it can be once there is a good one.
    site.0.words = Some(dictionary::path());
    site.rows(json!([line("a", "2026-12-17T10:00:00Z", "夏の海")])).await;
    assert_eq!(site.stats("").await["new_words"], 2);
}

#[tokio::test]
async fn other_files_are_refused_with_what_to_do() {
    let site = Site::new(true);
    let (status, told) = site.upload("/words", include_str!("apps_data/telly.sql")).await;
    assert_eq!(status, 400);
    assert!(told["error"].as_str().unwrap().contains("gsm.db"), "{told}");
    let (status, told) = site.ask(Method::POST, "/words", "application/json", b"{}".to_vec()).await;
    assert_eq!((status, &told["field"]), (400, &json!("file")));
}

/// 120 words in two games. The first 100 are on cards, 60 of them known.
async fn full() -> Site {
    let site = Site::new(true);
    let mut sql = String::from(
        "INSERT INTO word_works VALUES (1, 'gsm', 'a', 'Quest', 'visual_novels'), (2, 'lfg', 'b', 'Isles', 'visual_novels');
         INSERT INTO word_days VALUES (1, '2026-12-08', 20000), (2, '2026-12-16', 4000);",
    );
    for n in 1..=120 {
        sql += &format!("INSERT INTO words VALUES ({n}, 'k{n}', '語{n}');");
        sql += &format!(
            "INSERT INTO word_counts (word, work, first_day, count) VALUES ({n}, 1, '2026-12-08', 3);"
        );
        if n <= 100 {
            sql += &format!("INSERT INTO anki_words VALUES ('k{n}', {});", i64::from(n <= 60));
        }
    }
    sql += "INSERT INTO word_counts (word, work, first_day, count) VALUES (110, 2, '2026-12-16', 2), (111, 2, '2026-12-16', 1), (112, 2, '2026-12-07', 9);
            UPDATE words SET word = 'かける' WHERE id = 112;";
    site.sql(sql).await;
    site
}

#[tokio::test]
async fn the_numbers_are_what_they_say() {
    let stats = full().await.stats("?by=week&from=2026-12-07&to=2026-12-20").await;
    assert_eq!(stats["new_words"], 120);
    assert_eq!(stats["per_10000"], 50.0);
    assert_eq!(stats["rows"][0]["per_10000"], 60.0);
    assert_eq!(stats["rows"][1]["per_10000"], Value::Null);
    // One word was in the other game a day earlier.
    let titles: Vec<_> = stats["titles"].as_array().unwrap().iter().map(|t| t["new_words"].clone()).collect();
    assert_eq!(titles, [119, 1]);
    assert_eq!(stats["titles_in_all"], 2);
    // 100 × 3 of 372 words as they come.
    let met =
        json!({ "words": 120, "on_cards": 100, "known": 60, "of_100": { "on_cards": 81, "known": 48 } });
    assert_eq!(stats["met"], met);
    // 5 times in two games. One was there 4 times, and one could be on a card
    // in another spelling.
    assert_eq!(
        stats["to_learn"],
        json!([{ "id": 110, "word": "語110", "times": 5, "titles": ["Quest", "Isles"], "lines": 0 }])
    );
}

#[tokio::test]
async fn the_words_on_their_cards_come_from_anki() {
    let anki = common::three_days();
    // Cards 1 and 2 are known. Card 5 is in a deck that is left out later.
    let fields = [(1001, "うみ"), (1002, "夏の海は青い？"), (1003, "<b>散歩</b>する"), (1005, "雪[ゆき]")];
    for (note, first) in fields {
        let fields = format!("{first}\u{1f}夏の海は、とても青いね。");
        let add = "INSERT INTO notes VALUES (?1, '', 1, 0, 0, '', ?2, '', 0, 0, '')";
        anki.conn.execute(add, params![note, fields]).unwrap();
    }
    let mut site = Site::new(true);
    let copies = tempfile::tempdir().unwrap();
    let place = michi::anki::Place::Folder(anki.folder().to_owned());
    site.0.anki = Some(api::Anki { place, copies: copies.path().to_owned() });
    let on_cards = async |site: &Site| -> Vec<(String, bool)> {
        let read = |conn: &mut Connection, _| -> michi::error::Result<Vec<(String, bool)>> {
            let mut all = conn.prepare("SELECT key, known FROM anki_words ORDER BY key")?;
            let all = all.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
            Ok(all.collect::<rusqlite::Result<_>>()?)
        };
        site.0.run(read).await.unwrap()
    };
    site.0.read_anki(false, None).await.unwrap();
    let words = on_cards(&site).await;
    let keys: Vec<_> = words.iter().map(|(key, _)| key.as_str()).collect();
    assert_eq!(keys, ["散歩", "海", "雪"]);
    assert!(!site.everything().await.contains("夏の海"), "a field was kept");

    site.sql(format!(
        "INSERT INTO settings (key, value) VALUES ('anki_decks_left_out', '[{}]')",
        common::HISTORY
    ))
    .await;
    site.0.read_anki(false, None).await.unwrap();
    assert_eq!(on_cards(&site).await.len(), 2);
    // A dictionary that comes or goes is a reason to look again.
    assert!(site.0.read_anki(false, None).await.unwrap().is_none());
    site.0.words = None;
    assert!(site.0.read_anki(false, None).await.unwrap().is_some());
    assert_eq!(on_cards(&site).await.len(), 2);
}

#[tokio::test]
async fn without_anki_nothing_is_said_about_cards() {
    let site = full().await;
    site.sql("DELETE FROM anki_words".into()).await;
    let stats = site.stats("").await;
    assert_eq!((&stats["met"], &stats["to_learn"]), (&Value::Null, &json!([])));
}
