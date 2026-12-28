//! The demo to show: three months of somebody's Japanese, with twelve titles
//! that don't exist and covers drawn for them (`scripts/covers.mjs`).
//!
//!     cargo run --example demo -- --story
//!
//! It begins on a morning with nothing in the log yet, and one novel that is
//! nearly read. Each `POST /demo/next` moves the clock on to the next of
//! [`STEPS`], and `POST /demo/reset` goes back to the morning.

use std::sync::{Mutex, PoisonError};

use super::*;

struct Made {
    /// The place in `Filler::activities`.
    activity: usize,
    source: Source,
    name: &'static str,
    romaji: &'static str,
    english: &'static str,
    kind: &'static str,
    author: &'static str,
    story: &'static str,
    cover: &'static [u8],
}

const GAMES: usize = 6;

macro_rules! made {
    ($activity:expr, $source:ident, $cover:literal, $name:literal, $romaji:literal, $english:literal, $kind:literal, $author:literal, $story:literal) => {
        Made {
            activity: $activity,
            source: Source::$source,
            name: $name,
            romaji: $romaji,
            english: $english,
            kind: $kind,
            author: $author,
            story: $story,
            cover: include_bytes!(concat!("covers/", $cover, ".jpg")),
        }
    };
}

#[rustfmt::skip]
const TITLES: [Made; 12] = [
    made!(NOVEL, Gsm, "lighthouse", "潮風の灯台守", "Shiokaze no Tōdaimori", "The Keeper of Shiokaze Light", "Visual novel", "Studio Hamakaze",
        "The last lighthouse on the coast is to be switched off in September. Nagi takes the job of its keeper for one summer, and finds that somebody has been answering the light from the sea."),
    made!(NOVEL, Gsm, "thaw", "雪どけ駅の十七分", "Yukidoke-eki no Jūnanafun", "Seventeen Minutes at Thaw Station", "Visual novel", "Studio Hamakaze",
        "One train a day stops here, for seventeen minutes. A story in thirty short chapters, one for each day of the thaw."),
    made!(NOVEL, Gsm, "bookboat", "夜ふけの貸本船", "Yofuke no Kashihonbune", "The Midnight Lending Boat", "Visual novel", "Tsukimachi Works",
        "A boat full of books comes down the river after midnight. The fee for borrowing one is a story that nobody has heard yet."),
    made!(WATCHING, Telly, "bathhouse", "銭湯ロケット部", "Sentō Roketto-bu", "Sento Rocket Club", "Anime", "",
        "Four pupils want to reach space. The only chimney in town that is tall enough belongs to the bathhouse."),
    made!(WATCHING, Telly, "ramen", "ラーメン銀河食堂", "Rāmen Ginga Shokudō", "Cosmic Noodle Stop", "Anime", "",
        "The smallest noodle shop of the galaxy has eight seats, and never two guests from the same planet."),
    made!(WATCHING, Telly, "foxpost", "きつね坂の郵便屋さん", "Kitsunezaka no Yūbin’ya-san", "The Postman of Fox Slope", "Anime", "",
        "A fox takes over the post round of a mountain village. He can’t read yet, so everybody helps."),
    made!(GAMES, Lfg, "mine", "カンテラと深い穴", "Kantera to Fukai Ana", "Lantern Below", "Game", "",
        "Dig, talk to whoever lives down there, and be back before the oil runs out."),
    made!(GAMES, Lfg, "moss", "苔むし王国ものがたり", "Kokemushi Ōkoku Monogatari", "A Tale of Moss", "Game", "",
        "A castle that was forgotten for a thousand years, and the small green creature that kept it tidy."),
    made!(GAMES, Lfg, "lastbus", "最終バスは迷宮ゆき", "Saishū Basu wa Meikyū-yuki", "Last Bus to the Labyrinth", "Game", "",
        "You fell asleep on the bus. Every stop is another floor, and the driver is very polite."),
    made!(READING, Gromit, "tofucat", "豆腐屋の三毛", "Tōfuya no Mike", "The Tofu Shop’s Calico", "Novel", "小春 うた子",
        "A year in a shopping street, told by the cat who sleeps in front of the tofu shop."),
    made!(READING, Gromit, "greenhouse", "雨やどりの温室", "Amayadori no Onshitsu", "The Greenhouse in the Rain", "Novel", "水無瀬 しずく",
        "Whoever waits for the rain to stop in the old greenhouse leaves with a plant, and with something to look after."),
    made!(READING, Gromit, "clock", "日暮堂の止まり時計", "Higuredō no Tomaridokei", "The Stopped Clocks of Higuredo", "Novel", "朝倉 小夜",
        "The clockmaker of Higuredo repairs every clock but those that stopped at the right moment."),
];
// The places in TITLES.
const LIGHTHOUSE: usize = 0;
const THAW: usize = 1;
const BOOKBOAT: usize = 2;
const BATHHOUSE: usize = 3;
const RAMEN: usize = 4;
const FOXPOST: usize = 5;
const MINE: usize = 6;
const MOSS: usize = 7;
const LASTBUS: usize = 8;
const TOFUCAT: usize = 9;
const GREENHOUSE: usize = 10;
const CLOCK: usize = 11;

/// What the last two sittings with the novel bring. Its length is what was
/// read before today and this.
const LAST_PAGES: [i64; 2] = [8_600, 6_200];

/// What each step says it did, and the time it is afterwards.
pub const STEPS: [(&str, (i64, i64)); 6] = [
    ("Anki: 26 minutes, 104 cards", (8, 35)),
    ("潮風の灯台守: 50 minutes, 8,600 characters", (13, 5)),
    ("きつね坂の郵便屋さん: episode 10, 24 minutes", (18, 27)),
    ("苔むし王国ものがたり: 35 minutes", (19, 40)),
    ("潮風の灯台守: 36 minutes, up to the last page", (21, 10)),
    ("潮風の灯台守 is finished", (21, 12)),
];
const MORNING: (i64, i64) = (7, 45);

/// The time it is in the story, and when that was set.
static AT: Mutex<Option<(DateTime<Utc>, Instant)>> = Mutex::new(None);

/// `None` in the other demos.
pub fn clock() -> Option<DateTime<Utc>> {
    let (at, since) = (*AT.lock().unwrap_or_else(PoisonError::into_inner))?;
    Some(at + Duration::milliseconds(since.elapsed().as_millis() as i64))
}

fn today() -> NaiveDate {
    day("2026-12-18")
}

fn turn_to((hour, minute): (i64, i64)) {
    let at = today().and_time(chrono::NaiveTime::MIN).and_utc() + Duration::minutes(hour * 60 + minute);
    *AT.lock().unwrap_or_else(PoisonError::into_inner) = Some((at, Instant::now()));
}

fn filler(conn: &Connection) -> rusqlite::Result<Filler<'_>> {
    Ok(Filler { conn, activities: db::activities(conn)?.into_iter().map(|activity| activity.id).collect() })
}

impl Filler<'_> {
    fn sit(
        &self,
        title: usize,
        episode: Option<i64>,
        day: NaiveDate,
        at: (i64, i64),
        minutes: i64,
        chars: i64,
    ) -> anyhow::Result<()> {
        let made = &TITLES[title];
        let name = episode
            .map_or_else(|| made.name.to_owned(), |episode| format!("{}, episode {episode}", made.name));
        self.add(made.activity, &name, made.source, day, at, minutes, chars)
    }
}

/// Which episode of which show was on after so many before it.
fn show(seen: i64) -> Option<(usize, i64)> {
    [BATHHOUSE, RAMEN, FOXPOST].get(seen as usize / 12).map(|show| (*show, seen % 12 + 1))
}

/// Three months up to yesterday, with everything that isn't words or kanji.
pub fn fill(conn: &mut Connection) -> anyhow::Result<()> {
    turn_to(MORNING);
    db::add_activity(conn, "Games", Some(GAMES as i64))?;
    let first = day("2026-09-21");
    let filler = filler(conn)?;
    let mut dice = Dice(5);
    let mut known = 1_410;
    let mut episodes = 0;
    for (n, day) in first.iter_days().take_while(|day| *day < today()).enumerate() {
        let (n, to_go) = (n as i64, (today() - day).num_days());
        // Every day of the last three weeks reaches the goal, so that there is a streak.
        if to_go > 22 && (dice.roll(1, 100) <= 13 || to_go == 23) {
            continue;
        }
        let anki = dice.roll(17, 29);
        known += dice.roll(1, 10);
        filler.anki(day, anki * dice.roll(38, 44) / 10, known)?;
        filler.add(ANKI, "", Source::Anki, day, (8, dice.roll(0, 25)), anki, 0)?;

        let mut others = anki;

        // Nine episodes of the third show are over by today.
        let due = (n + 1) * 33 / 88;
        if episodes < due
            && let Some((show, episode)) = show(episodes)
        {
            filler.sit(show, Some(episode), day, (18, dice.roll(0, 20)), 24, dice.roll(2_700, 3_300))?;
            episodes += 1;
            others += 24;
        }
        if n % 7 >= 4 || dice.roll(1, 100) <= 34 {
            let game = match n {
                ..34 => LASTBUS,
                34..66 => MINE,
                _ => MOSS,
            };
            let minutes = dice.roll(25, 70);
            others += minutes;
            filler.sit(game, None, day, (19, dice.roll(0, 12)), minutes, minutes * dice.roll(58, 84))?;
        }
        if n % 3 == 1 {
            let book = match n {
                ..40 => TOFUCAT,
                40..58 => CLOCK,
                _ => GREENHOUSE,
            };
            let minutes = dice.roll(18, 40);
            others += minutes;
            filler.sit(
                book,
                None,
                day,
                (12, dice.roll(15, 35)),
                minutes,
                minutes * (118 + n / 2 + dice.roll(-8, 8)),
            )?;
        }

        let novel = match n {
            ..19 => THAW,
            19..44 => BOOKBOAT,
            _ => LIGHTHOUSE,
        };
        let mut minutes = if n < 42 { dice.roll(30, 58) } else { dice.roll(46, 74) };
        if to_go <= 22 {
            minutes = minutes.max(dice.roll(121, 128) - others);
        }
        filler.sit(
            novel,
            None,
            day,
            (20, dice.roll(30, 50)),
            minutes,
            minutes * (96 + n * 3 / 4 + dice.roll(-9, 9)),
        )?;
    }

    let set = |kind, target, from| {
        goals::set(filler.conn, kind, None, Some(target), from, clock().expect("it is set"))
    };
    set(GoalKind::DailyMinutes, 90, first)?;
    set(GoalKind::DailyMinutes, 120, day("2026-11-02"))?;
    set(GoalKind::WeeklyMinutes, 14 * 60, first)?;
    set(GoalKind::DailyCards, 80, first)?;
    set(GoalKind::DailyCharacters, 8_000, first)?;

    let status = [
        (LIGHTHOUSE, "reading"),
        (THAW, "finished"),
        (BOOKBOAT, "finished"),
        (BATHHOUSE, "finished"),
        (RAMEN, "finished"),
        (LASTBUS, "finished"),
        (MINE, "paused"),
        (TOFUCAT, "finished"),
        (CLOCK, "paused"),
    ];
    for (title, status) in status {
        let edge = if title == LIGHTHOUSE { "min" } else { "max" };
        let since: NaiveDate = filler.conn.query_row(
            &format!("SELECT {edge}(date(start_at)) FROM entries WHERE title LIKE ?1 || '%'"),
            [TITLES[title].name],
            |row| row.get(0),
        )?;
        say(filler.conn, title, json!({ "status": status, "day": since }))?;
    }
    let mut lengths = vec![];
    with_ids(filler.conn, |title, id, characters| lengths.push((title, id.to_owned(), characters)))?;
    for (title, id, characters) in lengths {
        let now = clock().expect("it is set");
        match title {
            LIGHTHOUSE => {
                let length = characters + LAST_PAGES.iter().sum::<i64>();
                say(filler.conn, title, json!({ "length": length }))?;
            }
            THAW | BOOKBOAT | TOFUCAT => say(filler.conn, title, json!({ "length": characters }))?,
            GREENHOUSE => say(filler.conn, title, json!({ "length": 98_000 }))?,
            CLOCK => say(filler.conn, title, json!({ "length": 121_000 }))?,
            _ => {}
        }
        let made = &TITLES[title];
        let facts = [
            ("japanese", made.name),
            ("romaji", made.romaji),
            ("english", made.english),
            ("type", made.kind),
            ("author", made.author),
            ("description", made.story),
        ];
        let facts: Vec<_> = facts
            .iter()
            .filter(|(_, text)| !text.is_empty())
            .map(|(name, text)| (*name, Some((*text).to_owned())))
            .collect();
        michi::facts::fix(filler.conn, now, &[&id], &facts)?;
        let picture = michi::pictures::cover(made.cover).map_err(|error| anyhow::anyhow!(error))?;
        michi::facts::set_cover(filler.conn, now, &id, Some(&picture))?;
    }

    cards(filler.conn, first, known)?;
    devices::add(filler.conn, "Chat bot")?;
    for (id, name, cards) in [(1, "日本語::Mining", 2_140), (2, "日本語::Beginner 1.5k", 1_500)] {
        filler.conn.execute("INSERT INTO anki_decks VALUES (?1, ?2, ?3)", params![id, name, cards])?;
    }
    note_run(conn, IngestSource::Anki, Ok("31,480 reviews on 78 days, the last one on 2026-12-17."))?;
    note_run(conn, IngestSource::Gsm, Ok("78 entries on 78 days, the last one on 2026-12-17."))?;
    note_run(conn, IngestSource::Telly, Ok("33 entries on 33 days, the last one on 2026-12-17."))?;
    note_run(conn, IngestSource::Lfg, Ok("46 entries on 46 days, the last one on 2026-12-17."))?;
    let at = utc_text(clock().expect("it is set") - Duration::minutes(9));
    conn.execute("UPDATE ingest_runs SET started_at = ?1, finished_at = ?1", [&at])?;
    conn.execute("UPDATE ingest_sources SET last_run_at = ?1 WHERE last_run_at IS NOT NULL", [&at])?;
    db::set_setting(conn, "words_since", &first.to_string())?;
    Ok(())
}

/// Cards that come back, and what became of those that were made.
fn cards(conn: &Connection, first: NaiveDate, known: i64) -> anyhow::Result<()> {
    for ahead in 0..=60 {
        let cards = 31 + 640 / (ahead as i64 + 8) + ahead as i64 * 5 % 13;
        conn.execute("INSERT INTO anki_due VALUES (?1, ?2)", params![today() + Days::new(ahead), cards])?;
    }
    conn.execute(
        "INSERT INTO anki_counts VALUES (?1, 3640, 0, 0, 0, 64, ?2)",
        params![today(), utc_text(clock().expect("it is set"))],
    )?;
    for day in first.iter_days().take_while(|day| *day < today()) {
        let (n, ago) = (i64::from(day.num_days_from_ce()), (today() - day).num_days());
        let cards = 3 + n * 5 % 9;
        let new = cards * (70 - ago).max(0) / 90;
        let known = (cards - new) * (62 + n % 4 * 9) / 100;
        conn.execute("INSERT INTO anki_mined VALUES (?1, ?2, ?3, ?4, 0)", params![day, cards, known, new])?;
    }
    for (kind, name, cards, right) in [
        ("deck", "日本語::Mining", 2_140, known - 1_290),
        ("deck", "日本語::Beginner 1.5k", 1_500, 1_290),
        ("game", TITLES[LIGHTHOUSE].name, 268, 141),
        ("game", TITLES[BOOKBOAT].name, 187, 139),
        ("game", TITLES[THAW].name, 122, 104),
        ("game", TITLES[MOSS].name, 61, 22),
        ("show", TITLES[FOXPOST].name, 44, 19),
    ] {
        conn.execute("INSERT INTO anki_origins VALUES (?1, ?2, ?3, ?4)", params![kind, name, cards, right])?;
    }
    Ok(())
}

/// The number in [`TITLES`], the ID and the characters of each title there is.
fn with_ids(conn: &Connection, mut each: impl FnMut(usize, &str, i64)) -> anyhow::Result<()> {
    let log = Log::read(conn, clock().expect("it is set"))?;
    let activities = db::activities(conn)?;
    let notes = titles::Notes::read(conn)?;
    for title in titles::titles(&log, &activities, &notes) {
        let number = TITLES.iter().position(|made| made.name == title.name);
        each(
            number.with_context(|| format!("{} isn't in the story", title.name))?,
            &title.id,
            title.characters(),
        );
    }
    Ok(())
}

fn say(conn: &Connection, title: usize, words: Value) -> anyhow::Result<()> {
    let mut id = None;
    with_ids(conn, |number, found, _| {
        if number == title {
            id = Some(found.to_owned());
        }
    })?;
    let id = id.with_context(|| format!("{} is in the log", TITLES[title].name))?;
    Fields::from_json(words.to_string().as_bytes())
        .and_then(|fields| titles::change(conn, clock().expect("it is set"), &id, fields))
        .map_err(|error| anyhow::anyhow!(error.message))
}

/// Does the step with this number, from 0. The clock moves first, since time
/// that hasn't come can't be in the log.
pub fn step(conn: &Connection, number: usize) -> anyhow::Result<()> {
    turn_to(STEPS[number].1);
    let filler = filler(conn)?;
    let today = today();
    match number {
        0 => {
            let known: i64 =
                conn.query_row("SELECT known_cards FROM anki_days ORDER BY day DESC LIMIT 1", [], |row| {
                    row.get(0)
                })?;
            filler.anki(today, 104, known + 7)?;
            filler.add(ANKI, "", Source::Anki, today, (8, 5), 26, 0)
        }
        1 => filler.sit(LIGHTHOUSE, None, today, (12, 12), 50, LAST_PAGES[0]),
        2 => filler.sit(FOXPOST, Some(10), today, (18, 1), 24, 3_050),
        3 => filler.sit(MOSS, None, today, (19, 2), 35, 2_500),
        4 => filler.sit(LIGHTHOUSE, None, today, (20, 32), 36, LAST_PAGES[1]),
        _ => say(conn, LIGHTHOUSE, json!({ "status": "finished", "day": today })),
    }
}

/// Back to the morning, for the clock.
pub fn begin() {
    turn_to(MORNING);
}
