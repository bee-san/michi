//! The text of lines: kept only if they want it, once for each line, and gone
//! when they delete it.

#[path = "common/site.rs"]
mod site;

use axum::http::Method;
use michi::db;
use rusqlite::Connection;
use serde_json::{Value, json};
use site::{Site, dictionary, friday, line};

const GSM: &str = include_str!("apps_data/gsm.sql");

/// Parts of lines here that are in no word, title or name.
const TEXT: &str = "夏の海は、とても青いね。";

impl Site {
    async fn keeping() -> Self {
        let site = Self::new(true);
        site.keep(true).await;
        site
    }

    async fn call(&self, method: Method, path: &str, body: Value) -> Value {
        let body = if body.is_null() { vec![] } else { body.to_string().into_bytes() };
        let (status, answer) = self.ask(method.clone(), path, "application/json", body).await;
        assert_eq!(status, 200, "{method} {path}: {answer}");
        answer
    }

    async fn keep(&self, on: bool) {
        let settings = self.call(Method::PATCH, "/settings", json!({ "keep_lines": on })).await;
        assert_eq!(settings["keep_lines"], on);
    }

    async fn lfg(&self, rows: Value) {
        let answer = self.call(Method::POST, "/ingest/lfg", json!({ "rows": rows })).await;
        assert_eq!(answer["problems"], json!([]));
    }

    async fn search(&self, text: &str) -> Value {
        self.call(Method::POST, "/lines/search", json!({ "search": text })).await
    }

    async fn texts(&self) -> Vec<String> {
        self.rows_of("SELECT text FROM lines ORDER BY at_us, id").await
    }

    /// The first column of a query, as text.
    async fn rows_of(&self, sql: &'static str) -> Vec<String> {
        self.0
            .run(move |conn, _| {
                let mut statement = conn.prepare(sql)?;
                let rows = statement.query_map([], |row| row.get(0))?;
                Ok(rows.collect::<rusqlite::Result<_>>()?)
            })
            .await
            .unwrap()
    }

    /// Every number that comes from lines, whatever the IDs are.
    async fn numbers(&self) -> Vec<String> {
        self.rows_of(
            "SELECT 'word ' || w.key || ' ' || k.work || ' ' || c.first_day || ' ' || c.count
                 FROM word_counts c JOIN words w ON w.id = c.word JOIN word_works k ON k.id = c.work
             UNION ALL SELECT 'day ' || k.work || ' ' || d.day || ' ' || d.chars
                 FROM word_days d JOIN word_works k ON k.id = d.work
             UNION ALL SELECT 'kanji ' || r.kanji || ' ' || k.work || ' ' || r.day || ' ' || r.count
                 FROM kanji_read r JOIN word_works k ON k.id = r.work
             UNION ALL SELECT 'lines ' || (SELECT count(*) FROM word_lines) || ' ' || (SELECT count(*) FROM kanji_lines)
             ORDER BY 1",
        )
        .await
    }
}

fn from_lfg(id: &str, text: &str, interface: i64) -> Value {
    json!({ "table": "game_lines", "id": id, "game_id": "g", "game_name": "Quest", "line_text": text,
            "timestamp": friday().timestamp() - 3600, "interface_text": interface })
}

#[tokio::test]
async fn nothing_is_kept_until_they_switch_it_on() {
    let site = Site::new(true);
    assert_eq!(site.call(Method::GET, "/settings", Value::Null).await["keep_lines"], false);
    site.rows(json!([line("a", "2026-12-17T10:00:00Z", TEXT)])).await;
    site.upload("/words", GSM).await;
    let status = site.call(Method::GET, "/lines", Value::Null).await;
    assert_eq!(status, json!({ "keep": false, "lines": 0, "first_day": null, "last_day": null }));
    assert!(!site.everything().await.contains("海は"));
}

#[tokio::test]
async fn a_line_is_kept_once_with_its_words_counted_as_ever() {
    let (without, site) = (Site::new(true), Site::keeping().await);
    let rows = json!([line("a", "2026-12-17T10:00:00Z", TEXT), line("b", "2026-12-18T10:00:00Z", "海と海")]);
    for site in [&without, &site] {
        site.rows(rows.clone()).await;
        site.rows(rows.clone()).await;
        site.upload("/words", GSM).await;
        site.upload("/words", GSM).await;
    }
    assert_eq!(site.numbers().await, without.numbers().await);
    assert_eq!(site.texts().await.len(), 17);
    let same = "SELECT 'no' FROM word_counts WHERE kept <> count";
    assert_eq!(site.rows_of(same).await, [""; 0]);
    let status = site.call(Method::GET, "/lines", Value::Null).await;
    assert_eq!((&status["keep"], &status["lines"]), (&json!(true), &json!(17)));
}

#[tokio::test]
async fn lines_that_were_counted_before_get_their_text_and_count_no_second_time() {
    let site = Site::new(true);
    site.upload("/words", GSM).await;
    let before = site.numbers().await;
    site.keep(true).await;
    let (_, told) = site.upload("/words", GSM).await;
    assert_eq!((&told["lines"], &told["new_words"], &told["text_kept"]), (&json!(0), &json!(0), &json!(15)));
    assert_eq!(told["note"], "Added the text of 15 lines. The words were there already.");
    assert_eq!(site.numbers().await, before);
    assert_eq!(site.texts().await.len(), 15);
    assert_eq!(site.rows_of("SELECT 'no' FROM lines WHERE counted = 0").await, [""; 0]);
    let (_, again) = site.upload("/words", GSM).await;
    assert_eq!(again["note"], "Nothing new in this file.");
    // So they can be counted again, with the same numbers.
    let told = site.call(Method::POST, "/lines/recount", Value::Null).await;
    assert_eq!((&told["lines"], &told["changed"]), (&json!(15), &json!(0)), "{told}");
    assert_eq!(site.numbers().await, before);
}

/// How often each kanji was read, and how many lines were counted for them.
async fn kanji(site: &Site) -> Vec<String> {
    site.rows_of(
        "SELECT kanji || ' ' || sum(count) FROM kanji_read GROUP BY kanji
         UNION ALL SELECT 'lines ' || count(*) FROM kanji_lines ORDER BY 1",
    )
    .await
}

#[tokio::test]
async fn the_kanji_of_a_kept_line_count_once_whenever_it_comes() {
    let once = ["lines 1", "夏 1", "海 1", "青 1"];
    let rows = || json!([from_lfg("l1", TEXT, 0)]);
    // Counted when it came, and kept or counted again later.
    let site = Site::new(true);
    site.lfg(rows()).await;
    assert_eq!(kanji(&site).await, once);
    site.keep(true).await;
    site.lfg(rows()).await;
    assert_eq!(site.texts().await, [TEXT]);
    assert_eq!(kanji(&site).await, once);
    site.rows(json!([line("phone|l1", "2026-12-18T19:00:00Z", TEXT)])).await;
    site.call(Method::POST, "/lines/recount", Value::Null).await;
    assert_eq!(kanji(&site).await, once);

    // Counted by its kanji alone, before the app sent any text.
    let site = Site::keeping().await;
    let mut bare = from_lfg("l1", "", 0);
    (bare["chars"], bare["kanji"]) = (json!(10), json!("夏海青"));
    site.lfg(json!([bare])).await;
    assert_eq!(site.texts().await, [""; 0]);
    assert_eq!(kanji(&site).await, once);
    site.lfg(rows()).await;
    assert_eq!(site.texts().await, [TEXT]);
    assert_eq!(kanji(&site).await, once);

    // Kept from the start, as from before there were counts for kanji, and changed.
    let site = Site::keeping().await;
    site.lfg(rows()).await;
    site.sql("DELETE FROM kanji_read; DELETE FROM kanji_lines".into()).await;
    site.lfg(json!([from_lfg("l1", "夏の海", 0)])).await;
    assert_eq!(kanji(&site).await, ["lines 1", "夏 1", "海 1"]);
}

#[tokio::test]
async fn a_line_from_both_apps_is_one() {
    let site = Site::keeping().await;
    site.lfg(json!([from_lfg("l1", TEXT, 0)])).await;
    let before = site.numbers().await;
    // GameSentenceMiner cleans its copy, and the one from the app stays.
    site.rows(json!([line("phone|l1", "2026-12-18T19:00:00Z", "夏の海はとても青いね")])).await;
    assert_eq!(site.texts().await, [TEXT]);
    assert_eq!(site.numbers().await, before);

    // The other way round the app's own takes the place of the copy.
    let site = Site::keeping().await;
    site.rows(json!([line("phone|l1", "2026-12-18T19:00:00Z", "夏の海はとても青いね")])).await;
    site.lfg(json!([from_lfg("l1", TEXT, 0)])).await;
    assert_eq!(site.texts().await, [TEXT]);
    assert_eq!(site.rows_of("SELECT source FROM lines l JOIN word_works w ON w.id = l.work").await, ["lfg"]);
    assert_eq!(site.numbers().await, before);
}

#[tokio::test]
async fn a_changed_line_takes_the_place_of_the_old_one_everywhere() {
    let site = Site::keeping().await;
    site.lfg(json!([from_lfg("l1", "夏の海", 0), from_lfg("l2", "海", 0)])).await;
    site.lfg(json!([from_lfg("l1", "雪の海と散歩", 0)])).await;
    let direct = Site::keeping().await;
    direct.lfg(json!([from_lfg("l1", "雪の海と散歩", 0), from_lfg("l2", "海", 0)])).await;
    assert_eq!(site.numbers().await, direct.numbers().await);
    assert_eq!(site.texts().await, ["雪の海と散歩", "海"]);
    assert_eq!(site.search("夏の").await["lines"], 0);
}

#[tokio::test]
async fn a_line_the_app_takes_back_loses_its_text_and_no_copy_brings_it_again() {
    let site = Site::keeping().await;
    site.lfg(json!([from_lfg("l2", "海", 0)])).await;
    let before = site.numbers().await;
    site.lfg(json!([from_lfg("l1", TEXT, 0)])).await;
    // Also if nothing new is kept any more.
    site.keep(false).await;
    site.lfg(json!([from_lfg("l1", TEXT, 1)])).await;
    assert_eq!(site.texts().await, ["海"]);
    assert_eq!(site.numbers().await, before);
    site.keep(true).await;
    site.rows(json!([line("phone|l1", "2026-12-18T19:00:00Z", TEXT)])).await;
    assert_eq!(site.texts().await, ["海"]);
    // The app itself can: they marked it by mistake.
    site.lfg(json!([from_lfg("l1", TEXT, 0)])).await;
    assert_eq!(site.texts().await.len(), 2);
}

#[tokio::test]
async fn switched_off_it_keeps_the_old_ones_and_takes_no_new_ones() {
    let site = Site::keeping().await;
    site.lfg(json!([from_lfg("l1", "夏の海", 0)])).await;
    site.keep(false).await;
    site.lfg(json!([from_lfg("l1", "夏の雪", 0), from_lfg("l2", "散歩", 0)])).await;
    assert_eq!(site.texts().await, ["夏の海"]);
    // Counted without its text, so it is known not to be from a kept line.
    let kept = "SELECT w.key || ' ' || c.count || ' ' || c.kept FROM word_counts c JOIN words w ON w.id = c.word ORDER BY 1";
    assert_eq!(site.rows_of(kept).await, ["夏 1 1", "散歩 1 0", "海 1 1"]);
}

/// Makes it look as if an older Michi had found other words in the kept lines.
async fn as_if_counted_otherwise(site: &Site) {
    site.sql(
        "INSERT INTO words (id, key, word) VALUES (900, '間違い', '間違い');
         UPDATE line_words SET word = 900 WHERE word = (SELECT id FROM words WHERE key = '夏');
         INSERT INTO word_counts (word, work, first_day, count, kept)
             SELECT 900, work, first_day, kept, kept FROM word_counts
             WHERE word = (SELECT id FROM words WHERE key = '夏') AND kept > 0;
         UPDATE word_counts SET count = count - kept, kept = 0
             WHERE word = (SELECT id FROM words WHERE key = '夏') AND count > kept;
         DELETE FROM word_counts WHERE count = kept AND word = (SELECT id FROM words WHERE key = '夏');"
            .into(),
    )
    .await;
}

#[tokio::test]
async fn counting_again_corrects_kept_lines_and_leaves_the_words_of_others() {
    let site = Site::new(true);
    site.rows(json!([line("old", "2026-12-10T10:00:00Z", "夏の散歩")])).await;
    site.keep(true).await;
    site.rows(json!([line("a", "2026-12-17T10:00:00Z", TEXT), line("b", "2026-12-18T10:00:00Z", "夏")]))
        .await;
    let right = site.numbers().await;
    as_if_counted_otherwise(&site).await;
    assert_ne!(site.numbers().await, right);
    let told = site.call(Method::POST, "/lines/recount", Value::Null).await;
    assert_eq!((&told["lines"], &told["changed"]), (&json!(2), &json!(2)), "{told}");
    assert_eq!(site.numbers().await, right);
    assert_eq!(site.rows_of("SELECT key FROM words WHERE key = '間違い'").await, [""; 0]);
    let again = site.call(Method::POST, "/lines/recount", Value::Null).await;
    assert_eq!(again["note"], "2 lines counted again, and every number is as before.");
}

#[tokio::test]
async fn counting_again_goes_through_more_lines_than_it_takes_at_once() {
    let site = Site::keeping().await;
    let rows: Vec<_> = (0..4100).map(|n| line(&format!("n{n}"), "2026-12-17T10:00:00Z", "夏の海")).collect();
    for rows in rows.chunks(2000) {
        site.rows(json!(rows)).await;
    }
    let right = site.numbers().await;
    as_if_counted_otherwise(&site).await;
    let told = site.call(Method::POST, "/lines/recount", Value::Null).await;
    assert_eq!((&told["lines"], &told["changed"]), (&json!(4100), &json!(4100)));
    assert_eq!(site.numbers().await, right);
}

#[tokio::test]
async fn a_line_that_was_counted_in_another_way_is_left_alone() {
    let site = Site::new(true);
    site.rows(json!([line("a", "2026-12-17T10:00:00Z", "夏の海")])).await;
    site.keep(true).await;
    // The app has another text for it now, so its old words can't be found.
    site.rows(json!([line("a", "2026-12-17T10:00:00Z", "雪の散歩")])).await;
    let before = site.numbers().await;
    let told = site.call(Method::POST, "/lines/recount", Value::Null).await;
    assert_eq!(told["changed"], 0, "{told}");
    assert_eq!(site.numbers().await, before);
    assert_eq!(site.texts().await, ["雪の散歩"]);
}

#[tokio::test]
async fn without_a_dictionary_text_is_kept_and_its_words_come_with_one() {
    let mut site = Site::new(false);
    site.keep(true).await;
    let rows = json!([line("a", "2026-12-17T10:00:00Z", TEXT), line("b", "2026-12-17T11:00:00Z", "海")]);
    site.rows(rows.clone()).await;
    assert_eq!(site.texts().await.len(), 2);
    let (status, _) = site.ask(Method::POST, "/lines/recount", "text/plain", vec![]).await;
    assert_eq!(status, 501);
    site.0.words = Some(dictionary::path());
    // Either by coming again, or by counting again.
    site.rows(json!([rows[0]])).await;
    site.call(Method::POST, "/lines/recount", Value::Null).await;
    let direct = Site::keeping().await;
    direct.rows(rows).await;
    assert_eq!(site.numbers().await, direct.numbers().await);
}

#[tokio::test]
async fn a_word_opens_its_lines_newest_first_and_in_pages() {
    let site = Site::keeping().await;
    site.rows(json!([
        line("a", "2026-12-15T10:00:00Z", "夏のうみ"),
        // At night, so it still is the 16th.
        line("b", "2026-12-17T02:00:00Z", "𠮟る。海と海"),
        line("c", "2026-12-17T10:00:00Z", "散歩"),
    ]))
    .await;
    let word = &site.search("海").await["words"][0];
    assert_eq!((&word["times"], &word["lines"]), (&json!(3), &json!(2)));
    let path = format!("/words/{}/lines", word["id"]);
    let all = site.call(Method::GET, &path, Value::Null).await;
    let found = all["found"].as_array().unwrap();
    assert_eq!(found.len(), 2);
    assert_eq!((&found[0]["text"], &found[0]["day"]), (&json!("𠮟る。海と海"), &json!("2026-12-16")));
    assert_eq!((&found[0]["title"], &found[0]["at"]), (&json!("Quest"), &json!("2026-12-17T02:00:00+00:00")));
    assert!(found[0]["title_id"].is_string());
    // Counted in characters, also after one that takes two in JavaScript.
    assert_eq!(found[0]["marks"], json!([[3, 1]]));
    assert_eq!(found[1]["marks"], json!([[2, 2]]));
    let second = site.call(Method::GET, &format!("{path}?skip=1&most=1"), Value::Null).await;
    assert_eq!(second["found"], json!([found[1]]));
    for (path, status) in
        [("/words/77777/lines", 404), ("/words/x/lines", 404), ("/words/1/lines?most=900", 400)]
    {
        assert_eq!(site.ask(Method::GET, path, "text/plain", vec![]).await.0, status, "{path}");
    }
}

#[tokio::test]
async fn a_search_finds_lines_with_every_part() {
    let site = Site::keeping().await;
    site.rows(json!([
        line("a", "2026-12-15T10:00:00Z", "ＡＢＣのサマー"),
        line("b", "2026-12-16T10:00:00Z", "abcと100%_海"),
        line("c", "2026-12-17T10:00:00Z", "<b>海</b>"),
    ]))
    .await;
    let ids = async |text: &str| -> Vec<String> {
        let found = site.search(text).await;
        let texts = found["found"].as_array().unwrap().iter();
        texts.map(|line| line["text"].as_str().unwrap().chars().take(3).collect()).collect()
    };
    assert_eq!(ids("ABC").await, ["abc", "ＡＢＣ"]);
    assert_eq!(ids("さまー　abc").await, ["ＡＢＣ"]);
    // Nothing in it means anything else than itself.
    assert_eq!(ids("%_").await, ["abc"]);
    assert_eq!(ids("%").await, ["abc"]);
    assert_eq!(ids("<b>").await, ["<b>"]);
    assert_eq!(ids("海 _").await, ["abc"]);
    for body in [json!({}), json!({ "search": " " }), json!({ "search": "海".repeat(101) })] {
        let (status, answer) =
            site.ask(Method::POST, "/lines/search", "application/json", body.to_string().into_bytes()).await;
        assert_eq!((status, &answer["field"]), (400, &json!("search")), "{answer}");
    }
}

#[tokio::test]
async fn deleting_takes_every_text_out_of_the_files_and_leaves_the_numbers() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("michi.db");
    let mut site = Site::new(true);
    site.0 = michi::api::App::new(db::open(&path).unwrap(), "michi.example");
    site.0.clock = friday;
    site.0.words = Some(dictionary::path());
    site.keep(true).await;
    let rows: Vec<_> =
        (0..500).map(|n| line(&format!("n{n}"), "2026-12-17T10:00:00Z", &format!("夏の海は{n}"))).collect();
    site.rows(json!(rows)).await;
    let there = || {
        let is_in = |name: &str| {
            let bytes = std::fs::read(folder.path().join(name)).unwrap_or_default();
            bytes.windows("海は".len()).any(|part| part == "海は".as_bytes())
        };
        is_in("michi.db") || is_in("michi.db-wal")
    };
    assert!(there());
    let before = site.numbers().await;
    let told = site.call(Method::DELETE, "/lines", Value::Null).await;
    assert_eq!((&told["deleted"], &told["keep"]), (&json!(500), &json!(true)));
    assert!(!there(), "text is left in a file");
    assert_eq!(site.numbers().await, before);
    // They can come again, and still count once.
    site.rows(json!(rows)).await;
    assert_eq!(site.numbers().await, before);
    assert_eq!(site.texts().await.len(), 500);
    assert_eq!(site.rows_of("SELECT 'no' FROM word_counts WHERE kept <> count").await, [""; 0]);
}

#[tokio::test]
async fn no_answer_but_those_for_lines_has_any_text() {
    let site = Site::keeping().await;
    site.rows(json!([line("a", "2026-12-17T10:00:00Z", TEXT)])).await;
    let file = tempfile::NamedTempFile::new().unwrap();
    Connection::open(file.path()).unwrap().execute_batch(GSM).unwrap();
    let mut answers = vec![site.send("/words", file.path()).await.1];
    for path in [
        "/health",
        "/lines",
        "/settings",
        "/stats/words",
        "/ingest/status",
        "/titles",
        "/history?from=2026-12-01&to=2026-12-18",
    ] {
        answers.push(site.call(Method::GET, path, Value::Null).await);
    }
    // A row with something wrong in it.
    let mut wrong = line("w", "2026-12-17T10:00:00Z", TEXT);
    wrong["timestamp"] = json!("no time");
    answers.push(site.rows(json!([wrong])).await);
    for answer in answers {
        assert!(!answer.to_string().contains("海は"), "{answer}");
    }
}

#[tokio::test]
async fn a_call_that_is_refused_leaves_no_text_in_the_database() {
    let site = Site::keeping().await;
    for rows in [json!([TEXT]), json!([{ "table": TEXT, "line_text": TEXT }]), json!(TEXT)] {
        let body = json!({ "rows": rows }).to_string().into_bytes();
        for app in ["gsm", "lfg"] {
            let path = format!("/ingest/{app}");
            let (status, answer) = site.ask(Method::POST, &path, "application/json", body.clone()).await;
            assert_eq!(status, 400, "{answer}");
        }
    }
    assert!(!site.everything().await.contains("海は"));
}

thread_local! {
    static NOW: std::cell::Cell<chrono::DateTime<chrono::Utc>> = std::cell::Cell::new(friday());
}

fn set_time(now: &str) {
    NOW.set(now.parse().unwrap());
}

impl Site {
    async fn use_zone(&self, now: &str, zone: &str) {
        set_time(now);
        self.call(Method::PATCH, "/settings", json!({ "time_zone": zone })).await;
    }

    /// The numbers, and the day of each line.
    async fn numbers_and_days(&self) -> Vec<String> {
        let mut all = self.numbers().await;
        all.extend(self.rows_of("SELECT app_id || ' ' || day || ' ' || counted FROM lines ORDER BY 1").await);
        all
    }
}

/// Lines come while Michi is in a wrong zone for an hour, and then the zone is
/// put right. Everything after that has to be as if it had never been wrong.
#[tokio::test]
async fn lines_that_came_under_a_wrong_time_zone_are_on_their_own_day() {
    let at = |id: &str, at: &str, text: &str| {
        let at = at.parse::<chrono::DateTime<chrono::Utc>>().unwrap().timestamp();
        json!({ "table": "game_lines", "id": id, "game_id": "g", "game_name": "Quest", "line_text": text,
                "timestamp": at, "interface_text": 0 })
    };
    for (from, zone, back) in [
        // The 19th begins in Tokyo.
        ("2026-12-18T18:30:00Z", "Asia/Tokyo", "2026-12-18T19:30:00Z"),
        // It has begun there, and begins in London, and then not yet in New York.
        ("2026-12-19T03:30:00Z", "Asia/Tokyo", "2026-12-19T04:30:00Z"),
        ("2026-12-19T03:30:00Z", "America/New_York", "2026-12-19T04:30:00Z"),
        // They see it the next morning.
        ("2026-12-18T20:00:00Z", "Asia/Tokyo", "2026-12-19T09:30:00Z"),
    ] {
        let start = from.parse::<chrono::DateTime<chrono::Utc>>().unwrap();
        let after = |minutes| (start + chrono::Duration::minutes(minutes)).to_rfc3339();
        let mut found = Vec::new();
        for slips in [true, false] {
            let mut site = Site::keeping().await;
            site.0.clock = || NOW.get();
            set_time(from);
            site.lfg(json!([at("before", &after(-60), "夏の散歩"), at("l0", &after(-50), "雪の海")])).await;
            // Counted before its text was kept, and with another text by now.
            site.keep(false).await;
            site.lfg(json!([at("old", &after(-40), "夏の海")])).await;
            site.keep(true).await;
            site.lfg(json!([at("old", &after(-40), "雪の散歩")])).await;
            if slips {
                site.use_zone(from, zone).await;
            }
            set_time(back);
            site.lfg(json!([
                at("l1", &after(5), "夏の海は、とても青いね。"),
                at("l2", &after(15), "海と海"),
                at("l3", &after(40), "雪の海と散歩"),
                at("l4", &after(55), "散歩"),
            ]))
            .await;
            let mut wrong = vec![];
            if slips {
                wrong = site.numbers_and_days().await;
                site.use_zone(back, "Europe/London").await;
            }
            let mut steps = vec![site.numbers_and_days().await];
            assert_ne!(steps[0], wrong, "{zone} from {from}: it was wrong before");
            // A line changes, one is taken back, and all are counted again.
            site.lfg(json!([at("l1", &after(5), "雪の夏")])).await;
            steps.push(site.numbers_and_days().await);
            let mut gone = at("l3", &after(40), "雪の海と散歩");
            gone["interface_text"] = json!(1);
            site.lfg(json!([gone])).await;
            steps.push(site.numbers_and_days().await);
            let told = site.call(Method::POST, "/lines/recount", Value::Null).await;
            assert_eq!(told["changed"], 0, "{zone} from {from}, slips {slips}: {told}");
            steps.push(site.numbers_and_days().await);
            found.push(steps);
        }
        for (step, (slip, never)) in found[0].iter().zip(&found[1]).enumerate() {
            assert_eq!(slip, never, "{zone} from {from}, step {step}");
        }
    }
}
