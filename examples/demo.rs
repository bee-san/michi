//! A Michi with a made-up log, to look at the pages and to check them:
//!
//!     cargo run --example demo -- --story
//!     cargo run --example demo
//!
//! The first is the one to show: `story/mod.rs`. The rest of this file is the
//! one that `scripts/ui-check.mjs` goes by.
//!
//! It is always Friday 18 December 2026, 20:00 in London, when it starts, and
//! the log is the same each time. Nothing is kept. `--empty` starts with a new
//! database, `--cards` with a log that has only Anki in it, and `--db copy.db` with a copy of a real one and the real time.
//! `--now` moves the made-up log so that it ends today, at the real time: a
//! language model knows the date, and is confused by another one.
//!
//! `--years 8` begins the log eight years earlier, with another novel every four
//! months: what a page has to carry one day.
//!
//! `--save log.db` only writes the made-up log to a file. `--db log.db --friday`
//! opens it on that Friday, which is quicker than making it once more:
//! `scripts/bench.mjs` begins again before each press that changes something.
//!
//! No other site is asked: what they say about its titles is made up as well.
//! So are the titles and the covers. None of them is a real work, and a new one
//! shouldn't be either: look for its name first.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use anyhow::Context;
use chrono::{DateTime, Datelike, Days, Duration, NaiveDate, Utc};
use clap::Parser;
use michi::api::{self, App};
use michi::kanji::By;
use michi::kept::Store;
use michi::lookup::Ask;
use michi::model::{Entry, GoalKind, Hidden, IngestSource, PlanKind, PlanUnit, Source, new_id, utc_text};
use michi::plans::{self, Plan};
use michi::{achievements, db, devices, fields::Fields, goals, ingest, rest, titles, totals::Log};
use rusqlite::{Connection, params};
use serde_json::{Value, json};

#[path = "../tests/common/dictionary.rs"]
mod dictionary;
#[path = "story/mod.rs"]
mod story;

#[derive(Parser)]
struct Options {
    #[arg(long, default_value_t = 27899)]
    port: u16,
    #[arg(long)]
    empty: bool,
    /// Only reviews in Anki, all the time: a log without a title
    #[arg(long)]
    cards: bool,
    #[arg(long)]
    db: Option<PathBuf>,
    /// The copy is a made-up log, so it is the Friday of the demo
    #[arg(long, requires = "db")]
    friday: bool,
    /// Write the made-up log to this new file, and end
    #[arg(long, conflicts_with_all = ["db", "story"])]
    save: Option<PathBuf>,
    /// The real dictionary, to count the words of a file. The one of the demo has 30 words
    #[arg(long)]
    dictionary: Option<PathBuf>,
    /// A folder for a token that may change the log (`change.token`) and one
    /// that can only read (`read.token`)
    #[arg(long)]
    tokens: Option<PathBuf>,
    #[arg(long)]
    now: bool,
    /// How many years the log begins earlier
    #[arg(long, default_value_t = 0)]
    years: u64,
    /// Three months with twelve invented titles. POST /demo/next moves the day on, and /demo/reset begins it again
    #[arg(long, conflicts_with_all = ["empty", "cards", "db", "now", "years"])]
    story: bool,
    /// Begin the story after so many of its six steps
    #[arg(long, default_value_t = 0, requires = "story")]
    step: usize,
    /// The day it is in the story, in place of 2026-12-18
    #[arg(long, requires = "story")]
    day: Option<NaiveDate>,
}

static STARTED: OnceLock<Instant> = OnceLock::new();
/// How many days the log is moved. Not set without `--now`.
static MOVED: OnceLock<i64> = OnceLock::new();

fn clock() -> DateTime<Utc> {
    if let Some(at) = story::clock() {
        return at;
    }
    if MOVED.get().is_some() {
        return Utc::now();
    }
    let start: DateTime<Utc> = "2026-12-18T20:00:00Z".parse().expect("it is a time");
    start + Duration::milliseconds(STARTED.get_or_init(Instant::now).elapsed().as_millis() as i64)
}

/// The same numbers each time (SplitMix64).
struct Dice(u64);

impl Dice {
    /// From `low` to `high`, both included.
    fn roll(&mut self, low: i64, high: i64) -> i64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        low + ((mixed ^ (mixed >> 31)) % (high - low + 1) as u64) as i64
    }
}

const ANKI: usize = 0;
const NOVEL: usize = 1;
const READING: usize = 2;
const WATCHING: usize = 3;
const LISTENING: usize = 4;
const STUDY: usize = 5;

struct Filler<'a> {
    conn: &'a Store,
    activities: Vec<String>,
}

impl Filler<'_> {
    #[allow(clippy::too_many_arguments)]
    fn add(
        &self,
        activity: usize,
        title: &str,
        source: Source,
        day: NaiveDate,
        (hour, minute): (i64, i64),
        minutes: i64,
        chars: i64,
    ) -> anyhow::Result<()> {
        // Summer time, near enough for a made-up log.
        let offset = if (4..=10).contains(&day.month()) { 60 } else { 0 };
        let midnight = day.and_time(chrono::NaiveTime::MIN).and_utc();
        let start_at = midnight + Duration::minutes(hour * 60 + minute - offset);
        if start_at + Duration::minutes(minutes) > clock() {
            return Ok(());
        }
        db::insert_entry(
            self.conn,
            &Entry {
                id: new_id(),
                activity_id: self.activities[activity].clone(),
                title: title.into(),
                start_at,
                end_at: Some(start_at + Duration::minutes(minutes)),
                utc_offset_min: offset as i32,
                seconds: Some(minutes as f64 * 60.0),
                chars,
                lines: chars / 28,
                cards_mined: if source == Source::Gsm { minutes / 18 } else { 0 },
                source,
                via: None,
                device_id: None,
                detail: None,
                edited: false,
                hidden: Hidden::No,
                source_key: Some(format!("{}:{}", source.as_str(), utc_text(start_at))),
                updated_at: start_at,
            },
        )?;
        Ok(())
    }

    fn anki(&self, day: NaiveDate, cards: i64, known: i64) -> anyhow::Result<()> {
        self.conn.execute(
            "INSERT INTO anki_days VALUES (?1, ?2, ?3, ?4, 0.88, 10, ?5, ?6)",
            params![day, cards * 5 / 4, cards, cards * 9, known, utc_text(clock())],
        )?;
        // From the day itself and not from the dice, so that the rest of the log stays.
        let turn = i64::from(day.num_days_from_ce()) * 7 % 13;
        let remembered = (cards * (780 + (known / 40).min(90) + turn * 7) / 1000).min(cards);
        self.conn.execute(
            "INSERT INTO anki_reviews VALUES (?1, ?2, ?3, ?4)",
            params![day, cards, remembered, cards as f64 * (15.0 - turn as f64 / 4.0)],
        )?;
        let (learning, young) = (12 + turn, 260 + turn * 6 + known / 9);
        self.conn.execute(
            "INSERT INTO anki_stages VALUES (?1, ?2, ?3, ?4, ?5)",
            params![day, 420 + known / 3, learning, young, (known * 11 / 10 - young).max(0)],
        )?;
        Ok(())
    }

    /// What Anki has now: cards that come back, what became of those they made,
    /// and where they are from.
    fn cards(&self, first: NaiveDate, today: NaiveDate, known: i64, alone: bool) -> anyhow::Result<()> {
        for ago in 0..3 {
            self.conn.execute(
                "INSERT INTO anki_due VALUES (?1, ?2)",
                params![today - Days::new(ago), 21 - ago as i64 * 6],
            )?;
        }
        for ahead in 1..=60 {
            let cards = 24 + 900 / (ahead as i64 + 7) + ahead as i64 * 5 % 17;
            self.conn
                .execute("INSERT INTO anki_due VALUES (?1, ?2)", params![today + Days::new(ahead), cards])?;
        }
        for ago in 0..3 {
            self.conn.execute(
                "INSERT INTO anki_counts VALUES (?1, 7000, 0, 0, 0, ?2, ?3)",
                params![today - Days::new(ago), 180 - ago as i64, utc_text(clock() - Duration::minutes(9))],
            )?;
        }
        if alone {
            let deck = "INSERT INTO anki_origins VALUES ('deck', '日本語::Beginner 1.5k', 1500, 1320)";
            self.conn.execute(deck, [])?;
            return Ok(());
        }
        for day in first.iter_days().take_while(|day| *day <= today) {
            let (n, ago) = (i64::from(day.num_days_from_ce()), (today - day).num_days());
            let cards = (n * 5 % 11).min(9);
            if cards == 0 {
                continue;
            }
            // The younger they are, the more are still to come.
            let new = cards * (120 - ago).max(0) / 120;
            let suspended = i64::from(n % 9 == 0 && new < cards);
            let known = (cards - new - suspended) * (60 + n % 4 * 10) / 100;
            self.conn.execute(
                "INSERT INTO anki_mined VALUES (?1, ?2, ?3, ?4, ?5)",
                params![day, cards, known, new, suspended],
            )?;
        }
        for (kind, name, cards, right) in [
            ("deck", "日本語::Mining", 2480, known - 1320),
            ("deck", "日本語::Beginner 1.5k", 1500, 1320),
            ("game", "潮待ち島の郵便屋", 912, 520),
            ("game", "KumogaokaTenmonbunoWasuremono", 804, 690),
            ("show", "hitsuji toge", 96, 71),
            ("show", "ryu to amu fuyu no mafura", 58, 19),
            ("game", "夜店通りのロボット２(FullHD)", 37, 12),
        ] {
            self.conn.execute(
                "INSERT INTO anki_origins VALUES (?1, ?2, ?3, ?4)",
                params![kind, name, cards, right.clamp(0, cards)],
            )?;
        }
        Ok(())
    }
}

fn day(text: &str) -> NaiveDate {
    let day: NaiveDate = text.parse().expect("it is a day");
    day + Duration::days(MOVED.get().copied().unwrap_or(0))
}

/// Three goals with an end: to finish this title, to read this much, and one
/// that starts with the year.
fn plan(conn: &Connection, title: &str) -> anyhow::Result<()> {
    let novel: String = conn.query_row("SELECT id FROM titles WHERE name = ?1", [title], |row| row.get(0))?;
    let made = [
        (PlanKind::Title, None, "2026-12-18", "2027-04-30"),
        (PlanKind::Characters, Some(1_000_000), "2026-11-01", "2027-01-31"),
        (PlanKind::Minutes, Some(700 * 60), "2027-01-01", "2027-12-31"),
    ];
    for (kind, target, from, to) in made {
        let plan = Plan {
            id: new_id(),
            kind,
            target,
            activity_id: None,
            title: (kind == PlanKind::Title).then(|| novel.clone()),
            from: day(from),
            to: day(to),
            unit: (kind == PlanKind::Title).then_some(PlanUnit::Characters),
            length: None,
            reached_on: None,
        };
        plans::put(conn, &plan, &utc_text(clock()))?;
    }
    Ok(())
}

/// A year and a half: a slow start, a break in summer, and twelve days in a
/// row up to today.
fn fill(conn: &mut Store, cards_alone: bool, years: u64) -> anyhow::Result<()> {
    let activities = db::activities(conn)?.into_iter().map(|activity| activity.id).collect();
    let today = day("2026-12-18");
    let filler = Filler { conn, activities };
    let mut dice = Dice(7);
    let mut known = 0;
    let first = day("2025-06-02") - Days::new(years * 365);
    for day in first.iter_days().take_while(|day| *day < today) {
        let before = (self::day("2025-06-02") - day).num_days().max(0);
        let since = (day - self::day("2025-06-02")).num_days().max(0);
        let to_go = (today - day).num_days();
        let goal = if day < self::day("2026-11-02") { 60 } else { 120 };
        let holiday = (self::day("2026-08-03")..=self::day("2026-08-19")).contains(&day);
        let total = if holiday || (to_go > 12 && dice.roll(1, 100) <= 14) || to_go == 13 {
            0
        } else if to_go <= 12 || dice.roll(1, 100) <= 62 {
            goal + dice.roll(2, 55)
        } else {
            goal * dice.roll(20, 90) / 100
        };
        if total == 0 {
            // Some days have only reviews that took no time worth noting.
            continue;
        }
        let anki = if cards_alone { total } else { dice.roll(14, 34).min(total) };
        let cards = anki * dice.roll(36, 46) / 10;
        known += dice.roll(-2, 11) + since / 90;
        filler.anki(day, cards, known)?;
        filler.add(ANKI, "", Source::Anki, day, (8, dice.roll(0, 40)), anki, 0)?;
        let mut left = total - anki;
        let first = left * dice.roll(50, 80) / 100;
        if first > 4 {
            let earlier = format!("冬ごもりの書架 {}", before / 120 + 1);
            let novel = match since {
                _ if before > 0 => &earlier,
                ..300 => "Kumogaoka Tenmonbu no Wasuremono",
                _ => "潮待ち島の郵便屋",
            };
            let speed = 110 + since / 8 + dice.roll(-12, 12);
            filler.add(NOVEL, novel, Source::Gsm, day, (18, dice.roll(0, 30)), first, first * speed)?;
            left -= first;
        }
        if left > 4 {
            let minute = dice.roll(0, 20);
            match dice.roll(0, 6) {
                0 | 1 => {
                    filler.add(READING, "鯨の切手", Source::Gromit, day, (22, minute), left, left * 140)?
                }
                2..=4 => filler.add(
                    WATCHING,
                    "Hitsuji Toge, episode 5",
                    Source::Telly,
                    day,
                    (22, minute),
                    left,
                    left * 74,
                )?,
                5 => filler.add(LISTENING, "こたつ通信局", Source::Timer, day, (12, minute), left, 0)?,
                _ => filler.add(STUDY, "Grammar notes", Source::Added, day, (12, minute), left, 0)?,
            }
        }
    }
    known += 9;
    filler.anki(today, 140, known)?;
    filler.cards(first, today, known, cards_alone)?;
    filler.add(ANKI, "", Source::Anki, today, (8, 10), 24, 0)?;
    filler.add(ANKI, "", Source::Anki, today, (12, 40), 16, 0)?;
    if !cards_alone {
        filler.add(NOVEL, "潮待ち島の郵便屋", Source::Gsm, today, (13, 5), 55, 9800)?;
        filler.add(WATCHING, "竜と編む冬のマフラー, episode 12", Source::Telly, today, (18, 30), 35, 2600)?;
    }

    let set = |kind, target, from| goals::set(filler.conn, kind, None, Some(target), from, clock());
    let november = day("2026-11-02");
    set(GoalKind::DailyMinutes, 60, first)?;
    set(GoalKind::DailyMinutes, 120, november)?;
    set(GoalKind::WeeklyMinutes, 16 * 60, november)?;
    set(GoalKind::WeeklyDays, 6, november)?;
    set(GoalKind::DailyCards, 120, november)?;
    set(GoalKind::DailyCharacters, 15_000, november)?;
    rest::set(filler.conn, day("2026-12-26"), day("2026-12-27"), Some("Visiting family"))?;

    let say = |title: &str, words: serde_json::Value| -> anyhow::Result<()> {
        let log = Log::read(filler.conn, clock())?;
        let activities = db::activities(filler.conn)?;
        let notes = titles::Notes::read(filler.conn)?;
        let all = titles::titles(&log, &activities, &notes);
        let found = all.iter().find(|other| other.name == title).context("the title is in the log")?;
        let fields = Fields::from_json(words.to_string().as_bytes());
        fields
            .and_then(|fields| titles::change(filler.conn, clock(), &found.id, fields))
            .map_err(|error| anyhow::anyhow!(error.message))
    };
    let finished = day("2026-03-27");
    if !cards_alone {
        say(
            "Kumogaoka Tenmonbu no Wasuremono",
            json!({ "status": "finished", "day": finished, "length": 960_000 }),
        )?;
        say("潮待ち島の郵便屋", json!({ "status": "reading", "day": day("2026-03-29") }))?;
        say("こたつ通信局", json!({ "status": "paused", "day": day("2026-12-02") }))?;
        plan(filler.conn, "潮待ち島の郵便屋")?;
    }

    for (name, ago) in [("Chat bot", 0), ("Study bot", 3)] {
        devices::add(filler.conn, name)?;
        filler.conn.execute(
            "UPDATE devices SET created_at = ?2, last_seen_at = ?3 WHERE name = ?1",
            params![
                name,
                utc_text(clock() - Days::new(30)),
                utc_text(clock() - Days::new(ago) - Duration::minutes(4)),
            ],
        )?;
    }
    devices::add(filler.conn, "Old bot")?;
    devices::revoke(filler.conn, "Old bot")?;
    for (id, name, cards) in
        [(1, "日本語::Mining", 6120), (2, "日本語::Beginner 1.5k", 1500), (3, "歴史", 800)]
    {
        filler.conn.execute("INSERT INTO anki_decks VALUES (?1, ?2, ?3)", params![id, name, cards])?;
    }
    // As if Michi had looked every day, so that what this week brought is new.
    db::set_setting(conn, achievements::SINCE, &day("2026-12-12").to_string())?;
    db::set_setting(conn, achievements::LOOKED_FOR, &achievements::keys())?;
    note_run(conn, IngestSource::Anki, Ok("48,210 reviews on 460 days, the last one on 2026-12-18."))?;
    note_run(conn, IngestSource::Gsm, Ok("398 entries on 398 days, the last one on 2026-12-18."))?;
    note_run(
        conn,
        IngestSource::Telly,
        Err("The file isn’t Telly’s: it has no table “episodes_played”. Upload telly-log.sqlite."),
    )?;
    conn.execute(
        "UPDATE ingest_runs SET started_at = ?1, finished_at = ?1",
        [utc_text(clock() - Duration::minutes(9))],
    )?;
    conn.execute(
        "UPDATE ingest_sources SET last_run_at = ?1 WHERE last_run_at IS NOT NULL",
        [utc_text(clock() - Duration::minutes(9))],
    )?;
    Ok(())
}

/// Words that are on no card, for the list of those worth one.
const NO_CARD: [&str; 34] = [
    "灯台",
    "潮風",
    "入り江",
    "木漏れ日",
    "名残",
    "面影",
    "縁側",
    "夕凪",
    "渡り廊下",
    "駄菓子",
    "朧げ",
    "佇む",
    "拗ねる",
    "呆れる",
    "頷く",
    "俯く",
    "躊躇う",
    "微睡む",
    "ふてくされる",
    "目配せ",
    "生返事",
    "上の空",
    "気まずい",
    "蝉時雨",
    "ラムネ",
    "風鈴",
    "石段",
    "鳥居",
    "帳",
    "庇う",
    "宥める",
    "煽る",
    "憚る",
    "疎い",
];

/// Words for every day with a novel or a book: many at first, and fewer the more
/// they have met. The words aren't in here, only how often each was there.
fn fill_words(conn: &Connection) -> anyhow::Result<()> {
    let days: Vec<(String, String, i64, String)> = conn
        .prepare("SELECT title, date(start_at), chars, source FROM entries WHERE source IN ('gsm', 'gromit') ORDER BY start_at")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut put_work = conn.prepare(
        "INSERT OR IGNORE INTO word_works (source, work, title, activity) VALUES ('gsm', ?1, ?1, ?2)",
    )?;
    let mut put_day = conn.prepare(
        "INSERT INTO word_days VALUES ((SELECT id FROM word_works WHERE work = ?1), ?2, ?3)
         ON CONFLICT DO UPDATE SET chars = chars + excluded.chars",
    )?;
    let mut put_word = conn.prepare("INSERT INTO words (id, key, word) VALUES (?1, ?2, ?2)")?;
    let mut put_count = conn.prepare(
        "INSERT INTO word_counts (word, work, first_day, count) VALUES (?1, (SELECT id FROM word_works WHERE work = ?2), ?3, ?4)
         ON CONFLICT DO UPDATE SET count = count + excluded.count",
    )?;
    let mut put_card = conn.prepare("INSERT INTO anki_words VALUES (?1, ?2)")?;
    let mut dice = Dice(11);
    let mut met = 0;
    for (title, day, chars, source) in days {
        put_work.execute(params![title, if source == "gromit" { "reading" } else { "visual_novels" }])?;
        put_day.execute(params![title, day, chars])?;
        for _ in 0..chars * 220 / (10_000 + met * 9) {
            met += 1;
            let special = (met % 90 == 0).then(|| NO_CARD.get(met as usize / 90 - 1)).flatten();
            let word = special.map_or_else(|| format!("語{met}"), |word| (*word).to_owned());
            put_word.execute(params![met, word])?;
            put_count.execute(params![met, title, day, dice.roll(1, 6) * dice.roll(1, 6)])?;
            if special.is_none() && dice.roll(1, 10) <= 8 {
                put_card.execute(params![word, dice.roll(1, 10) <= 8])?;
            }
        }
        // Some of those from before come again.
        for _ in 0..40.min(met) {
            put_count.execute(params![dice.roll(1, met), title, day, dice.roll(1, 3)])?;
        }
        let special = 90 * dice.roll(1, NO_CARD.len() as i64);
        if special <= met {
            put_count.execute(params![special, title, day, dice.roll(1, 3)])?;
        }
    }
    Ok(())
}

/// Lines with those words, made up for this demo.
const LINES: [&str; 16] = [
    "「灯台まで歩こうか。潮風が気持ちいいよ」",
    "入り江の向こうに、白い灯台が見える。",
    "木漏れ日の中で、少女は佇む。",
    "夏の名残を惜しむように、風鈴が鳴った。",
    "どこか面影がある。そう思って、俯く。",
    "縁側でラムネを飲む。蝉時雨がうるさいくらいだ。",
    "夕凪の海は、鏡みたいに静かだった。",
    "渡り廊下で目配せされて、気まずい。",
    "駄菓子屋の前で、妹がふてくされる。",
    "「もう、すぐ拗ねるんだから」と呆れる。",
    "石段を上ると、古い鳥居があった。",
    "生返事ばかりで、上の空だ。",
    "躊躇うこともなく、彼女は頷く。",
    "夜の帳が下りて、灯台に明かりがともる。",
    "庇うつもりが、かえって煽ることになった。",
    "潮風に吹かれながら微睡む。",
];

/// The text of a few lines for each of the last days with a novel.
fn fill_lines(conn: &Connection) -> anyhow::Result<()> {
    let works: Vec<(i64, String)> = conn
        .prepare("SELECT work, day FROM word_days ORDER BY day DESC, work LIMIT 60")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut dice = Dice(37);
    let mut line = 0;
    for (work, day) in works.into_iter().rev() {
        let evening = day.parse::<NaiveDate>()?.and_hms_opt(18, 0, 0).context("it is a time")?.and_utc();
        for minute in 0..dice.roll(2, 5) {
            line += 1;
            let text = LINES[dice.roll(0, LINES.len() as i64 - 1) as usize];
            conn.execute(
                "INSERT INTO lines (id, line, work, app_id, at_us, day, counted, text) VALUES (?1, ?1, ?2, ?1, ?3, ?4, 0, ?5)",
                params![line, work, (evening + Duration::minutes(minute * 7)).timestamp_micros(), day, text],
            )?;
            // They count as counted, but not how: counting again leaves them alone.
            conn.execute("INSERT INTO word_lines (id) VALUES (?1)", [line])?;
            conn.execute("INSERT INTO kanji_lines (id) VALUES (?1)", [line])?;
            for word in NO_CARD {
                let Some(at) = text.find(word) else { continue };
                let place = text[..at].chars().count() * 256 + word.chars().count();
                conn.execute(
                    "INSERT INTO line_words (word, line, count, place) SELECT id, ?2, 1, ?3 FROM words WHERE word = ?1",
                    params![word, line, place as i64],
                )?;
            }
        }
    }
    michi::lines::set_keep(conn, true)?;
    Ok(())
}

/// Kanji by how common they are: the more common, the longer they have known them.
/// Half of the words are made of two kanji next to each other on that list, so
/// they aren't words, only as many as there would be.
/// `already` is how many were known on the first day.
fn fill_kanji(conn: &Connection, cards_alone: bool, already: usize) -> anyhow::Result<()> {
    let days: Vec<NaiveDate> = conn
        .prepare("SELECT day FROM anki_days ORDER BY day")?
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let kanji: Vec<char> = By::Common.groups().iter().flat_map(|group| group.kanji.clone()).collect();
    let mut dice = Dice(23);
    let mut words: BTreeMap<String, i64> = BTreeMap::new();
    for (rank, sign) in kanji.iter().enumerate() {
        // Those that are on no card, which is most of the rare ones.
        if dice.roll(0, 2600) < rank as i64 - 500 {
            continue;
        }
        let level = match dice.roll(0, 700) - rank as i64 {
            ..-700 => 1,
            -700..-420 => 2,
            -420..-250 => 3,
            _ => 4,
        };
        words.insert(sign.to_string(), level);
        for near in 1..=dice.roll(0, 4) as usize {
            if let Some(other) = kanji.get(rank + near * 3) {
                words.insert(format!("{sign}{other}"), (level - near as i64 / 2).max(1));
            }
        }
    }
    let mut put_word = conn.prepare("INSERT INTO anki_card_words VALUES (?1, ?2)")?;
    for word in &words {
        put_word.execute(params![word.0, word.1])?;
    }
    let mut put_known = conn.prepare("INSERT INTO anki_kanji_known VALUES (?1, ?2, ?3)")?;
    let is_known = |sign: &&char| words.iter().any(|(word, level)| *level >= 3 && word.contains(**sign));
    for (known, sign) in kanji.iter().filter(is_known).enumerate() {
        let day = match known.checked_sub(already) {
            None => 0,
            Some(known) => (known * days.len() / 900 + dice.roll(0, 30) as usize).min(days.len() - 1),
        };
        put_known.execute(params![sign.to_string(), days[day], true])?;
        // Some went and came back.
        if known % 9 == 0 && day + 24 < days.len() {
            put_known.execute(params![sign.to_string(), days[day + 10], false])?;
            put_known.execute(params![sign.to_string(), days[day + 24], true])?;
        }
    }
    for (id, name, notes, fields, field, examples) in [
        (
            11,
            "Sentence",
            4980,
            r#"["Expression","Reading","Sentence","Meaning"]"#,
            Some("Expression"),
            r#"["灯台","潮風","面影"]"#,
        ),
        (
            12,
            "Beginner 1.5k",
            1500,
            r#"["Word","Word Reading","Sentence"]"#,
            Some("Word"),
            r#"["海","青い","食べる"]"#,
        ),
        (13, "Grammar", 60, r#"["Key","Title"]"#, None, "[]"),
    ] {
        conn.execute(
            "INSERT INTO anki_note_types VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![id, name, notes, fields, field, examples],
        )?;
    }
    if cards_alone {
        return Ok(());
    }
    // The last three weeks, when the lines came with their text.
    let mut put_read = conn.prepare(
        "INSERT INTO kanji_read VALUES (?1, (SELECT id FROM word_works WHERE work = ?2), ?3, ?4)
         ON CONFLICT DO UPDATE SET count = count + excluded.count",
    )?;
    let works: Vec<(String, NaiveDate)> = conn
        .prepare("SELECT w.work, d.day FROM word_days d JOIN word_works w ON w.id = d.work ORDER BY d.day DESC, w.work LIMIT 24")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (work, day) in works {
        for _ in 0..240 {
            let rank = dice.roll(0, 49) * dice.roll(1, 50);
            put_read.execute(params![kanji[rank as usize].to_string(), work, day, dice.roll(1, 5)])?;
        }
    }
    Ok(())
}

/// A cover for the picture or the medium with this ID, drawn for this demo.
fn cover_of(id: &str) -> &'static [u8] {
    match id {
        "1" | "900078" | "900400" => include_bytes!("covers/island.jpg"),
        "2" | "900159" => include_bytes!("covers/sky.jpg"),
        "3" | "4" | "902222" | "966713" => include_bytes!("covers/camp.jpg"),
        "940963" => include_bytes!("covers/journey.jpg"),
        _ => include_bytes!("covers/book.jpg"),
    }
}

/// What Jiten says about one of its kinds of media.
fn deck(id: u32, kind: u32, names: [&str; 3], year: u32, characters: u32, story: &str, more: Value) -> Value {
    let mut deck = json!({
        "deckId": id, "mediaType": kind, "originalTitle": names[0], "romajiTitle": names[1], "englishTitle": names[2],
        "releaseDate": format!("{year}-04-07T00:00:00"), "coverName": format!("https://cdn.jiten.moe/{id}/cover.jpg"),
        "characterCount": characters, "childrenDeckCount": 0, "difficulty": 2, "difficultyRaw": 2.07, "genres": [4, 12, 14],
        "aliases": [], "links": [], "description": story,
    });
    for (name, value) in more.as_object().into_iter().flatten() {
        deck[name] = value.clone();
    }
    deck
}

// Long enough to be folded, so that the button below has something to do, on a
// wide window as well as on a phone.
const ISLAND: &str = "A young postman takes over the round on a small island, where letters can only be \
    delivered while the tide is out. Every house on the way has one that was never sent.\n\nSpring turns \
    into summer, the bag gets lighter, and one envelope keeps coming back. There are long walks along the \
    shore, a lighthouse that nobody looks after, and people who have time to talk.";
const SKY: &str = "On the last night of term, the astronomy club left something on the roof of its school. Ten \
    years later, all five of them climb the hill again to look for it.\n\nThe telescope still works, and so \
    does the radio. But what they left isn’t where any of them remembers it, and each remembers another \
    thing. They have until the clouds come back.";
const LUNCH: &str = "Four friends take turns cooking in a hut on a mountain pass that opens only for lunch. \
    There is one pot, one long table, and a flock of sheep that is always early.\n\nEach day has another \
    guest, another soup, and a view that is worth the walk. When the first snow comes, they have to decide \
    who stays up there for the winter.";
const SCARF: &str = "In a village deep in the snow, somebody asks the only knitter for a scarf. It is for a \
    dragon with a cold, so it has to be forty metres long, and done before the thaw.\n\nThe wool runs out in \
    the second week. So she sets off with one needle and a very large customer, to find a sheep that is said \
    to live behind the last mountain.";
const WHALE: &str = "The clerk of a post office by the sea collects stamps with animals on them. One morning, a \
    letter comes with a whale that is in no catalogue, and with her own handwriting on it.";
const BIRDS: &str = "A station with no trains still prints a timetable: for the birds that pass in autumn. Each \
    book follows one line of it, and the people who wait below.";

fn jiten(url: &str) -> Value {
    let vndb = |id: &str| json!({ "links": [{ "linkType": 2, "url": format!("https://vndb.org/{id}") }] });
    let island = ["潮待ち島の郵便屋", "Shiomachijima no Yubinya", "The Postman of Shiomachi Island"];
    let winter =
        ["潮待ち島の郵便屋 冬の便", "Shiomachijima no Yubinya Fuyu no Bin", "Shiomachi Island: Winter Post"];
    let sky =
        ["雲ヶ丘天文部の忘れもの", "Kumogaoka Tenmonbu no Wasuremono", "What the Astronomy Club Left Behind"];
    let lunch = |english| ["ひつじ峠の昼ごはん", "Hitsuji Toge", english];
    let scarf = ["竜と編む冬のマフラー", "Ryu to Amu Fuyu no Mafura", "A Scarf for the Dragon"];
    let birds = ["渡り鳥の時刻表", "Wataridori no Jikokuhyo", "A Timetable for Birds"];
    let twelve = |hard: f64| json!({ "childrenDeckCount": 12, "difficultyRaw": hard });
    let all = [
        (
            "%E6%BD%AE%E5%BE%85%E3%81%A1%E5%B3%B6",
            deck(900_078, 7, island, 2018, 1_800_000, ISLAND, vndb("v920424")),
        ),
        (
            "%E6%BD%AE%E5%BE%85%E3%81%A1%E5%B3%B6",
            deck(900_400, 7, winter, 2020, 2_300_000, ISLAND, vndb("v920424")),
        ),
        ("Kumogaoka", deck(900_159, 7, sky, 2014, 875_641, SKY, vndb("v912849"))),
        ("%E9%9B%B2%E3%83%B6%E4%B8%98", deck(900_159, 7, sky, 2014, 875_641, SKY, vndb("v912849"))),
        ("Hitsuji%20Toge", deck(902_222, 1, lunch("Lunch at Sheep Pass"), 2018, 38_681, LUNCH, twelve(2.07))),
        ("Hitsuji%20Toge", deck(966_713, 2, lunch("Sheep Pass"), 2020, 34_300, LUNCH, twelve(2.07))),
        (
            "%E7%AB%9C%E3%81%A8%E7%B7%A8%E3%82%80",
            deck(940_963, 1, scarf, 2023, 102_481, SCARF, json!({ "difficultyRaw": 2.7 })),
        ),
        (
            "%E9%AF%A8%E3%81%AE%E5%88%87%E6%89%8B",
            deck(924_797, 4, ["鯨の切手", "Kujira no Kitte", ""], 1998, 154_412, WHALE, json!({})),
        ),
        (
            "%E6%B8%A1%E3%82%8A%E9%B3%A5",
            deck(955_031, 4, birds, 2000, 1_831_060, BIRDS, json!({ "childrenDeckCount": 24 })),
        ),
    ];
    let wanted = |words: &str, deck: &Value| {
        url.contains(&format!("titleFilter={words}")) || url.ends_with(&format!("deckIds={}", deck["deckId"]))
    };
    let mut found: Vec<_> =
        all.into_iter().filter(|(words, deck)| wanted(words, deck)).map(|(_, deck)| deck).collect();
    // One of them is there twice, by both of its names.
    found.dedup();
    json!({ "totalItems": found.len(), "data": found })
}

/// Answers in the place of Jiten, VNDB, TVmaze and Open Library.
fn made_up_site(ask: &Ask) -> anyhow::Result<Vec<u8>> {
    if ask.url.ends_with(".jpg") {
        // “t.vndb.org/1.jpg” and “cdn.jiten.moe/900078/cover.jpg”
        let mut numbers = ask.url.split(|letter: char| !letter.is_ascii_digit());
        return Ok(cover_of(numbers.rfind(|number| !number.is_empty()).unwrap_or_default()).to_vec());
    }
    let novel = |id: &str, title: &str, japanese: &str, story: &str, sexual: f64, picture: u32| {
        json!({
            "id": id, "title": title, "alttitle": japanese, "released": "2018-06-29",
            "titles": [{ "lang": "ja", "title": japanese, "latin": title, "official": true }],
            "description": story,
            "image": { "url": format!("https://t.vndb.org/{picture}.jpg"),
                "thumbnail": format!("https://t.vndb.org/{picture}.jpg"),
                "sexual": sexual, "violence": 0, "votecount": 9 },
            "tags": (["Romance", "Drama", "Slice of Life", "Comedy"].map(|name|
                json!({ "name": name, "category": "cont", "rating": 2.5, "spoiler": 0 }))),
            "extlinks": [{ "label": "Wikipedia (ja)", "url": "https://ja.wikipedia.org/" }],
        })
    };
    let show = |id: u32, name: &str, kind: &str, picture: u32| {
        let address = format!("https://static.tvmaze.com/{picture}.jpg");
        json!({
            "id": id, "url": format!("https://www.tvmaze.com/shows/{id}"), "name": name, "type": kind,
            "language": "Japanese", "genres": ["Comedy", "Adventure"], "premiered": "2018-01-04",
            "image": { "medium": address, "original": address }, "summary": "<p>Soup, sheep and a mountain pass.</p>",
            "_embedded": { "akas": [{ "name": "ひつじ峠の昼ごはん", "country": { "code": "JP" } }] },
        })
    };
    let shows =
        [show(933_900, "Lunch at Sheep Pass", "Animation", 4), show(953_783, "Hitsuji Toge", "Scripted", 3)];
    let answer = if ask.url.starts_with("https://api.jiten.moe") {
        jiten(&ask.url)
    } else if ask.url.starts_with("https://api.vndb.org") {
        let body: Value = serde_json::from_str(ask.body.as_deref().unwrap_or_default())?;
        // The cover of the second one is marked, so that it waits until they choose it.
        let all = [
            novel("v920424", "Shiomachijima no Yubinya", "潮待ち島の郵便屋", ISLAND, 0.0, 1),
            novel("v912849", "Kumogaoka Tenmonbu no Wasuremono", "雲ヶ丘天文部の忘れもの", SKY, 1.2, 2),
        ];
        let wanted = body["filters"][2].as_str().unwrap_or_default();
        json!({ "results": all.iter().filter(|novel| novel["title"] == wanted || novel["id"] == wanted).collect::<Vec<_>>() })
    } else if let Some(id) = ask.url.strip_prefix("https://api.tvmaze.com/shows/") {
        shows.into_iter().find(|show| id.starts_with(&show["id"].to_string())).context("no such show")?
    } else if ask.url.starts_with("https://api.tvmaze.com/search") {
        let lunch = ask.url.contains("Toge") || ask.url.contains("%E3%81%B2%E3%81%A4%E3%81%98");
        json!(shows.iter().filter(|_| lunch).map(|show| json!({ "show": show })).collect::<Vec<_>>())
    } else {
        let book = |id: &str, cover: Option<u32>| {
            json!({ "key": format!("/works/{id}"), "title": "鯨の切手",
            "author_name": ["湯ノ沢こよみ"], "first_publish_year": 1998, "cover_i": cover })
        };
        json!({ "docs": [book("OL9000001W", None), book("OL9000002W", None)] })
    };
    Ok(answer.to_string().into_bytes())
}

fn note_run(conn: &mut Connection, source: IngestSource, went: Result<&str, &str>) -> anyhow::Result<()> {
    let run = ingest::start_run(conn, source)?;
    let counts = ingest::Counts { added: 1, updated: 1, skipped: 396 };
    let report = went.map(|note| ingest::Report { counts, problems: vec![], note: Some(note.into()) });
    ingest::finish_run(conn, &run, report.as_ref().map_err(|error| *error))?;
    Ok(())
}

/// Serves the story, with two more addresses to move it on and to begin again.
async fn tell(options: Options) -> anyhow::Result<()> {
    use axum::routing::post;
    if let Some(wanted) = options.day {
        MOVED.set((wanted - day("2026-12-18")).num_days()).expect("it is set once");
    }
    let last = story::STEPS.len();
    anyhow::ensure!(options.step <= last, "--step is at most {last}");
    let folder = tempfile::tempdir()?;
    let mut conn = Store::new(db::open(&folder.path().join("0.db"))?);
    story::fill(&mut conn)?;
    let tx = conn.transaction()?;
    fill_words(&tx)?;
    fill_kanji(&tx, false, 640)?;
    fill_lines(&tx)?;
    tx.commit()?;
    let mut app = App::new(conn, "localhost");
    app.clock = clock;
    app.words = Some(options.dictionary.unwrap_or_else(dictionary::path));

    // Somebody has looked before, so what was reached in these months is no news.
    let look = axum::http::Request::get("/api/v1/today")
        .header("host", "localhost")
        .body(axum::body::Body::empty())?;
    let looked = tower::ServiceExt::oneshot(api::router(app.clone()), look).await?;
    anyhow::ensure!(looked.status().is_success(), "/today answers {}", looked.status());
    let start = folder.path().join("start.db");
    let plain = |error: michi::error::Error| anyhow::anyhow!(error.message);
    let saved = start.to_string_lossy().into_owned();
    app.run(move |conn, now| {
        for table in ["milestones", "achievements"] {
            conn.execute(&format!("UPDATE {table} SET seen_at = ?1"), [utc_text(now)])?;
        }
        conn.execute("VACUUM INTO ?1", [saved])?;
        Ok(())
    })
    .await
    .map_err(plain)?;

    /// Steps done, and how often it began.
    type At = Arc<tokio::sync::Mutex<(usize, u32)>>;
    let at: At = Arc::default();
    let next = |app: App, at: At| async move {
        let mut at = at.lock().await;
        let Some((what, _)) = story::STEPS.get(at.0) else {
            return Ok("That was the last step. POST /demo/reset begins again.\n".to_owned());
        };
        let step = at.0;
        app.run(move |conn, _| Ok(story::step(conn, step)?)).await?;
        at.0 += 1;
        michi::error::Result::Ok(format!("{}/{}  {what}\n", at.0, story::STEPS.len()))
    };
    for _ in 0..options.step {
        print!("{}", next(app.clone(), at.clone()).await.map_err(plain)?);
    }
    let reset = {
        let (app, at, folder) = (app.clone(), at.clone(), folder.path().to_owned());
        move || async move {
            let mut at = at.lock().await;
            *at = (0, at.1 + 1);
            let file = folder.join(format!("{}.db", at.1));
            app.run(move |conn, _| {
                std::fs::copy(start, &file).map_err(anyhow::Error::from)?;
                *conn = Store::new(db::open(&file)?);
                story::begin();
                Ok("Back to the morning.\n")
            })
            .await
        }
    };
    let router = api::router(app.clone())
        .route("/demo/next", post(move || next(app.clone(), at.clone())))
        .route("/demo/reset", post(reset));
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", options.port)).await?;
    println!("The demo is on http://{}", listener.local_addr()?);
    axum::serve(listener, router).await?;
    Ok(())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let options = Options::parse();
    if options.story {
        return tell(options).await;
    }
    if options.now {
        let days = (Utc::now().date_naive() - day("2026-12-18")).num_days();
        MOVED.set(days).expect("it is set once");
    }
    let folder = tempfile::tempdir()?;
    let file = folder.path().join("michi.db");
    if let Some(copy) = &options.db {
        std::fs::copy(copy, &file).with_context(|| format!("Can't copy {}", copy.display()))?;
    }
    let mut conn = Store::new(db::open(&file)?);
    if options.db.is_none() && !options.empty {
        fill(&mut conn, options.cards, options.years)?;
        db::set_setting(&conn, "words_since", "2026-12-01")?;
        let tx = conn.transaction()?;
        fill_words(&tx)?;
        fill_kanji(&tx, options.cards, 0)?;
        fill_lines(&tx)?;
        tx.commit()?;
    }
    if let Some(file) = &options.save {
        conn.execute("VACUUM INTO ?1", [file.to_string_lossy()])?;
        return Ok(());
    }
    if let Some(folder) = &options.tokens {
        std::fs::write(folder.join("change.token"), devices::add(&conn, "Demo bot")?)?;
        std::fs::write(folder.join("read.token"), devices::add_read_only(&conn, "Demo reader")?)?;
    }
    let mut app = App::new(conn, "localhost");
    if options.db.is_none() || options.friday {
        app.clock = clock;
    }
    app.words = Some(options.dictionary.unwrap_or_else(dictionary::path));
    app.ask = Some(Arc::new(made_up_site));
    // Once, before anybody looks, so that the pages are the same each time.
    app.look_up_new().await.map_err(|error| anyhow::anyhow!(error.message))?;
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", options.port)).await?;
    println!("The demo is on http://{}", listener.local_addr()?);
    axum::serve(listener, api::router(app)).await?;
    Ok(())
}
