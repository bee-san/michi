//! When they study and the most there has been, on made-up logs and without a
//! database.

use chrono::{DateTime, Days, Duration, NaiveDate, Utc};
use chrono_tz::Tz;
use michi::days::Calendar;
use michi::habits::{Cell, When, bests, shades, when};
use michi::model::{Entry, Hidden, Source, new_id};
use michi::totals::{Facts, Log};

fn at(text: &str) -> DateTime<Utc> {
    text.parse().unwrap()
}

fn day(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

fn entry(source: Source, start: &str, minutes: i64) -> Entry {
    let start = at(start);
    Entry {
        id: new_id(),
        activity_id: "reading".into(),
        title: String::new(),
        start_at: start,
        end_at: Some(start + Duration::minutes(minutes)),
        utc_offset_min: 0,
        seconds: Some(minutes as f64 * 60.0),
        chars: 0,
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

fn read(start: &str, minutes: i64) -> Entry {
    entry(Source::Gsm, start, minutes)
}

fn log_in(zones: Vec<(DateTime<Utc>, Tz)>, mut entries: Vec<Entry>) -> Log {
    let calendar = Calendar::new(4, zones).unwrap();
    for entry in entries.iter_mut().filter(|entry| entry.utc_offset_min == 0) {
        entry.utc_offset_min = calendar.offset_at(entry.start_at);
    }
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

fn log(entries: Vec<Entry>) -> Log {
    log_in(vec![(DateTime::UNIX_EPOCH, Tz::Europe__London)], entries)
}

fn always(log: &Log) -> Option<When> {
    when(log, day("2020-01-01"), log.today)
}

/// The cells with some time: weekday (Monday is 0), hour, minutes, days.
fn used(when: &When) -> Vec<(usize, u32, i64, usize)> {
    let mut used = Vec::new();
    for (hour, days) in &when.hours {
        for (weekday, Cell { seconds, days }) in
            days.iter().enumerate().filter(|(_, cell)| cell.seconds > 0.0)
        {
            used.push((weekday, *hour, (seconds / 60.0).round() as i64, *days));
        }
    }
    used.sort_unstable();
    used
}

/// The same on 15 days in a row, from Friday 4 December on.
fn fortnight(start: &str, minutes: i64) -> Vec<Entry> {
    (4..=18).map(|date| read(&format!("2026-12-{date:02}T{start}:00Z"), minutes)).collect()
}

#[test]
fn the_hours_are_against_the_days_of_the_week() {
    let found = always(&log(fortnight("10:30", 60))).unwrap();
    assert_eq!(found.hours.iter().map(|(hour, _)| *hour).collect::<Vec<_>>()[..3], [4, 5, 6]);
    assert_eq!(found.hours.last().unwrap().0, 3);
    // Three Fridays, and two of each other day.
    assert_eq!(found.weekdays, [2, 2, 2, 2, 3, 2, 2]);
    let used = used(&found);
    assert_eq!(used.len(), 14);
    assert_eq!((used[0], used[8]), ((0, 10, 60, 2), (4, 10, 90, 3)));
    // Half an hour on an average day, everywhere, is in the middle.
    assert_eq!(found.steps, [15 * 60, 30 * 60, 60 * 60]);
}

#[test]
fn a_night_belongs_to_the_evening_before() {
    // From 23:30 on Friday to 01:30 on Saturday, and so on.
    let evenings = (1..=14).map(|week| {
        let friday = day("2026-12-18") - Days::new(7 * week);
        read(&format!("{friday}T23:30:00+00:00"), 120)
    });
    // In winter only, so that the clock is that of UTC.
    let evenings: Vec<_> = evenings.collect();
    let london = log(evenings);
    let found = always(&london).unwrap();
    assert!(used(&found).iter().all(|(weekday, ..)| *weekday == 4), "all of it is Friday's");
}

#[test]
fn the_clock_is_the_one_where_they_were() {
    // 01:00 UTC is 10:00 in Tokyo, where they were from the 11th on.
    let zones =
        vec![(DateTime::UNIX_EPOCH, Tz::Europe__London), (at("2026-12-10T12:00:00Z"), Tz::Asia__Tokyo)];
    let mut entries = vec![];
    for date in 1..=9 {
        entries.push(read(&format!("2026-12-{date:02}T10:00:00Z"), 60));
    }
    for date in 11..=17 {
        entries.push(read(&format!("2026-12-{date:02}T01:00:00Z"), 60));
    }
    let found = always(&log_in(zones, entries)).unwrap();
    assert!(used(&found).iter().all(|(_, hour, ..)| *hour == 10), "{:?}", used(&found));

    // An entry can say that they were somewhere the zones don't know of.
    let mut abroad = fortnight("01:00", 60);
    abroad.iter_mut().for_each(|entry| entry.utc_offset_min = 540);
    let found = always(&log(abroad)).unwrap();
    assert!(used(&found).iter().all(|(_, hour, ..)| *hour == 10), "{:?}", used(&found));

    // And when the clocks change, 20:00 stays 20:00.
    let summer = (20..=31).map(|date| (3, date)).chain((1..=9).map(|date| (4, date)));
    let entries = summer.map(|(month, date)| {
        let hour = if (month, date) >= (3, 29) { 19 } else { 20 };
        read(&format!("2026-{month:02}-{date:02}T{hour}:00:00Z"), 60)
    });
    let found = always(&log(entries.collect())).unwrap();
    assert!(used(&found).iter().all(|(_, hour, ..)| *hour == 20), "{:?}", used(&found));
}

#[test]
fn a_habit_needs_two_weeks_and_adds_up_to_the_log() {
    let mut entries = fortnight("10:30", 45);
    assert!(always(&log(entries[..13].to_vec())).is_none());
    // A surer entry over a part of one: each minute counts once.
    entries.push(entry(Source::Timer, "2026-12-18T10:45:00Z", 120));
    let log = log(entries);
    let found = always(&log).unwrap();
    let all: i64 = used(&found).iter().map(|(_, _, minutes, _)| minutes).sum();
    assert_eq!(all * 60, log.sum(day("2026-01-01"), log.today).seconds);
    // Outside of the days that were asked for there is nothing.
    assert!(when(&log, day("2026-12-10"), day("2026-12-18")).is_none());
}

#[test]
fn the_bests_are_the_most_there_has_been() {
    let mut entries = fortnight("10:30", 45);
    // Two on the 8th: together the longest day, neither of them the longest session.
    entries.push(read("2026-12-08T14:00:00Z", 50));
    // The longest session, though a timer has a part of it.
    entries.push(read("2026-11-30T10:00:00Z", 70));
    entries.push(entry(Source::Timer, "2026-11-30T10:00:00Z", 10));
    let log = log(entries);
    let all = bests(&log, None, None);
    let (_, began, seconds) = all.session.unwrap();
    assert_eq!((began, seconds), (day("2026-11-30"), 3600), "without what the timer has");
    assert_eq!(all.seconds, Some((day("2026-12-08"), 95 * 60)));
    // From Monday the 7th to Sunday the 13th.
    assert_eq!(all.week, Some((day("2026-12-07"), (7 * 45 + 50) * 60)));
    assert_eq!((all.characters, all.cards, all.month), (None, None, None), "none, and only two months");
    // A year has the weeks that begin in it.
    let later = bests(&log, Some(day("2026-12-08")), None);
    assert_eq!((later.week, later.seconds), (None, Some((day("2026-12-08"), 95 * 60))));
}

#[test]
fn a_timer_that_runs_is_no_session_yet() {
    let mut entries = fortnight("10:30", 45);
    entries.push(Entry { end_at: None, seconds: None, ..entry(Source::Timer, "2026-12-18T12:00:00Z", 0) });
    let log = log(entries);
    assert_eq!(bests(&log, None, None).session.unwrap().2, 45 * 60);
    assert_eq!(bests(&log, None, None).seconds, Some((day("2026-12-18"), (45 + 480) * 60)));
}

#[test]
fn shades_are_only_there_for_what_there_is() {
    let log = log(fortnight("10:30", 45));
    let shades = shades(&log);
    assert!(shades.seconds.is_some());
    assert_eq!((shades.characters, shades.cards), (None, None));
}
