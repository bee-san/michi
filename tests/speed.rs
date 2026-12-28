//! The rules for reading speed, on made-up logs and without a database.

use chrono::{DateTime, Days, Duration, NaiveDate, Utc};
use michi::days::Calendar;
use michi::model::{Activity, Entry, Hidden, Source, new_id};
use michi::speed::{Kind, LEAST, kinds, of_entry};
use michi::totals::{Facts, Log};

fn at(text: &str) -> DateTime<Utc> {
    text.parse().unwrap()
}

fn day(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

/// The activities are called what they are: “visual_novels” and so on.
fn activities() -> Vec<Activity> {
    let builtin = ["anki", "visual_novels", "reading", "watching", "listening", "study"];
    let activity = |name: &str, builtin: Option<&str>| Activity {
        id: name.into(),
        name: name.into(),
        colour: 0,
        builtin: builtin.map(Into::into),
        position: 0,
        archived: false,
    };
    let mut all: Vec<_> = builtin.iter().map(|name| activity(name, Some(name))).collect();
    all.push(activity("manga", None));
    all
}

fn entry(kind: &str, source: Source, start: &str, minutes: i64, chars: i64) -> Entry {
    let start = at(start);
    Entry {
        id: new_id(),
        activity_id: kind.into(),
        title: "Summer Pockets".into(),
        start_at: start,
        end_at: Some(start + Duration::minutes(minutes)),
        utc_offset_min: 0,
        seconds: Some(minutes as f64 * 60.0),
        chars,
        lines: 0,
        cards_mined: 0,
        source,
        via: None,
        device_id: None,
        detail: None,
        edited: false,
        hidden: Hidden::No,
        source_key: None,
        updated_at: start,
    }
}

fn novel(start: &str, minutes: i64, chars: i64) -> Entry {
    entry("visual_novels", Source::Gsm, start, minutes, chars)
}

fn log(entries: Vec<Entry>) -> Log {
    let calendar = Calendar::new(4, vec![(DateTime::UNIX_EPOCH, chrono_tz::Tz::Europe__London)]).unwrap();
    let facts = Facts {
        calendar,
        goals: vec![],
        entries,
        day_chars: vec![],
        cards: vec![],
        rest: Default::default(),
    };
    Log::new(facts, at("2026-12-18T20:00:00Z"))
}

/// The speed of the only kind in a log on 18 December.
fn on_friday(entries: Vec<Entry>) -> Option<i64> {
    let log = log(entries);
    let kinds = kinds(&log, &activities());
    assert!(kinds.len() <= 1);
    kinds.first().and_then(|kind| kind.sum(day("2026-12-18"), day("2026-12-18")).speed(LEAST))
}

#[test]
fn a_speed_is_all_characters_over_all_time() {
    // 60 minutes at 6,000 an hour and 20 at 12,000. The average of the two
    // speeds would be 9,000.
    let evening = novel("2026-12-18T10:00:00Z", 60, 6000);
    let short = novel("2026-12-18T14:00:00Z", 20, 4000);
    assert_eq!(on_friday(vec![evening, short]), Some(7500));
}

#[test]
fn pauses_are_left_out_and_a_surer_entry_changes_nothing() {
    let mut read = novel("2026-12-18T10:00:00Z", 60, 6000);
    read.seconds = Some(1800.0);
    assert_eq!(of_entry(&read, &activities()), Some(12_000));
    // The timer gets the minutes of the day, but it didn't take the reading
    // any longer or shorter.
    let timer = entry("visual_novels", Source::Timer, "2026-12-18T10:00:00Z", 50, 0);
    assert_eq!(on_friday(vec![read, timer]), Some(12_000));
}

#[test]
fn only_reading_has_a_speed() {
    let friday = "2026-12-18T10:00:00Z";
    let speed = |kind, source| of_entry(&entry(kind, source, friday, 30, 5000), &activities());
    for (kind, source) in [
        ("visual_novels", Source::Gsm),
        ("visual_novels", Source::Lfg),
        ("reading", Source::Gromit),
        ("manga", Source::Added),
    ] {
        assert_eq!(speed(kind, source), Some(10_000), "{kind}");
    }
    for (kind, source) in [
        ("watching", Source::Telly),
        // An anime GSM read along with, and an episode moved to another kind.
        ("watching", Source::Gsm),
        ("reading", Source::Telly),
        ("listening", Source::Added),
    ] {
        assert_eq!(speed(kind, source), None, "{kind}");
        assert!(kinds(&log(vec![entry(kind, source, friday, 30, 5000)]), &activities()).is_empty());
    }
}

#[test]
fn too_little_reading_has_no_speed() {
    assert_eq!(on_friday(vec![]), None);
    assert_eq!(on_friday(vec![novel("2026-12-18T10:00:00Z", 9, 3000)]), None);
    assert_eq!(on_friday(vec![novel("2026-12-18T10:00:00Z", 10, 1000)]), Some(6000));
    assert_eq!(on_friday(vec![novel("2026-12-18T10:00:00Z", 60, 0)]), None);
    // A single line has characters and no time.
    let mut line = novel("2026-12-18T10:00:00Z", 0, 40);
    assert_eq!(on_friday(vec![line.clone()]), None);
    line.seconds = Some(700.0);
    assert_eq!(on_friday(vec![line]), None);
}

#[test]
fn kinds_stay_apart_and_a_night_is_split() {
    let log = log(vec![
        // From 03:00 to 05:00, so half of it is on the next day.
        novel("2026-12-17T03:00:00Z", 120, 20_000),
        entry("reading", Source::Gromit, "2026-12-17T10:00:00Z", 60, 30_000),
    ]);
    let kinds = kinds(&log, &activities());
    let of = |kind: &Kind, on: &str| kind.sum(day(on), day(on));
    assert_eq!(kinds.iter().map(|kind| kind.activity_id).collect::<Vec<_>>(), ["reading", "visual_novels"]);
    assert_eq!(of(&kinds[0], "2026-12-17").speed(LEAST), Some(30_000));
    for on in ["2026-12-16", "2026-12-17"] {
        let part = of(&kinds[1], on);
        assert_eq!((part.seconds, part.characters), (3600.0, 10_000.0), "{on}");
    }
}

#[test]
fn the_trend_looks_back_and_needs_an_hour() {
    let log = log(vec![novel("2026-12-01T10:00:00Z", 40, 4000), novel("2026-12-10T10:00:00Z", 40, 8000)]);
    let kinds = kinds(&log, &activities());
    let trend = |on| kinds[0].trend(day(on), 28);
    assert_eq!(trend("2026-12-01"), None);
    assert_eq!(trend("2026-12-10"), Some(9000));
    assert_eq!(trend("2026-12-28"), Some(9000));
    // The first one is 28 days ago now, and 40 minutes aren't enough.
    assert_eq!(trend("2026-12-29"), None);
}

#[test]
fn titles_come_by_when_they_were_read_last() {
    let named = |title: &str, mut entry: Entry| {
        entry.title = title.into();
        entry
    };
    let log = log(vec![
        named("Fast", novel("2026-12-01T10:00:00Z", 30, 10_000)),
        named("Slow", novel("2026-12-02T10:00:00Z", 60, 3000)),
        named("Slow", novel("2026-12-03T10:00:00Z", 60, 5000)),
        named("Tried", novel("2026-12-04T10:00:00Z", 29, 3000)),
        named("", novel("2026-12-04T11:00:00Z", 60, 3000)),
    ]);
    let kinds = kinds(&log, &activities());
    let titles = |from, to| -> Vec<_> {
        let titles = kinds[0].titles(day(from), day(to));
        titles.into_iter().map(|title| (title.title, title.amount.speed(0.0).unwrap())).collect()
    };
    assert_eq!(titles("2026-12-01", "2026-12-18"), [("Slow".into(), 4000), ("Fast".into(), 20_000)]);
    assert_eq!(titles("2026-12-03", "2026-12-03"), [("Slow".into(), 5000)]);
}

#[test]
fn hours_are_those_on_their_clock() {
    let mut entries = Vec::new();
    for date in 1..=3 {
        // 09:30 to 12:30 in Tokyo, where the zones don't know they were.
        let mut read = novel(&format!("2026-12-{date:02}T00:30:00Z"), 180, 18_000);
        read.utc_offset_min = 540;
        entries.push(read);
    }
    let all = |log: &Log| -> Vec<_> {
        let kinds = kinds(log, &activities());
        let hours = kinds[0].hours(log, day("2026-11-01"), day("2026-12-18"));
        hours.into_iter().map(|(hour, amount)| (hour, amount.seconds, amount.speed(0.0).unwrap())).collect()
    };
    let hour = |hour, minutes: f64| (hour, minutes * 60.0, 6000);
    assert_eq!(all(&log(entries.clone())), [hour(9, 90.0), hour(10, 180.0), hour(11, 180.0), hour(12, 90.0)]);
    // Two days are too few, however long they were.
    assert_eq!(all(&log(entries[..2].to_vec())), []);
    // In summer, and after midnight, which comes last in a day.
    let night =
        |date| Entry { utc_offset_min: 60, ..novel(&format!("2026-07-{date:02}T21:00:00Z"), 240, 24_000) };
    let nights = (1..=3).map(night).collect();
    let summer = log(nights);
    let kinds = kinds(&summer, &activities());
    let hours = kinds[0].hours(&summer, day("2026-07-01"), day("2026-07-31"));
    assert_eq!(hours.iter().map(|(hour, _)| *hour).collect::<Vec<_>>(), [22, 23, 0, 1]);
}

/// Four weeks of an hour a day up to today, and the same three months ago.
fn two_stretches(before: i64, now: i64, days: u64) -> Option<(i64, String)> {
    let today = day("2026-12-18");
    let mut entries = Vec::new();
    for ago in 0..days {
        for (start, chars) in [(today, now), (today - Days::new(91), before)] {
            entries.push(novel(&format!("{}T10:00:00Z", start - Days::new(ago)), 60, chars));
        }
    }
    let log = log(entries);
    let kinds = kinds(&log, &activities());
    kinds[0].faster(today).map(|faster| (faster.percent, faster.text()))
}

#[test]
fn faster_is_only_said_when_it_is_true_and_rests_on_enough() {
    let said = |percent| Some((percent, format!("You read {percent}% faster than three months ago.")));
    assert_eq!(two_stretches(10_000, 11_800, 28), said(18));
    assert_eq!(two_stretches(10_000, 11_860, 28), said(19));
    assert_eq!(two_stretches(10_000, 10_500, 28), said(5));
    // Nothing for noise, for the same speed, or for a slower one.
    for now in [10_490, 10_000, 7000] {
        assert_eq!(two_stretches(10_000, now, 28), None);
    }
    // Five hours on five days on both sides are the least.
    assert_eq!(two_stretches(10_000, 11_800, 5), said(18));
    assert_eq!(two_stretches(10_000, 11_800, 4), None);

    // One stretch alone, and one long day.
    let one = |entries: Vec<Entry>| {
        let log = log(entries);
        kinds(&log, &activities())[0].faster(day("2026-12-18")).is_some()
    };
    assert!(!one(vec![novel("2026-12-18T10:00:00Z", 600, 90_000)]));
    assert!(!one(vec![
        novel("2026-09-18T10:00:00Z", 600, 60_000),
        novel("2026-12-17T10:00:00Z", 600, 90_000)
    ]));
}
