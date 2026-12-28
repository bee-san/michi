//! Stretches of reading or watching, and how they get into the log.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use anyhow::Context;
use chrono::SubsecRound;
use rusqlite::Connection;
use serde_json::Value;

use super::records::{MILLISECOND, Record, SECOND, Work, Works, moment};
use crate::days::DayFinder;
use crate::db;
use crate::ingest::{Batch, Report, amount};
use crate::model::{Entry, Hidden, Source, new_id};

/// A run ends where this much time goes uncredited, as in Tidepool. A shorter
/// break stays inside it, without counting.
const BREAK: i64 = 300 * SECOND;

/// A card belongs to a run that ended up to this long before it was made, as
/// in LearnFromGames.
pub const CARD_WAITS: i64 = 30 * 60 * SECOND;

/// How long a line or page was read for, and whether the run ends with it
/// whatever comes next.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Credit {
    pub time: i64,
    pub ends: bool,
}

/// What becomes one entry. Times are in microseconds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Run {
    /// Its `source_key`. A run of lines has none of its own: see [`Old::key`].
    pub key: Option<String>,
    pub work: String,
    pub start: i64,
    pub end: i64,
    pub counted: i64,
    pub chars: i64,
    pub lines: i64,
    pub cards: i64,
}

/// Puts records, in order, into runs. A run ends where the game or book
/// changes, where 5 minutes or more go uncredited, or where its credit says so.
pub fn runs(records: &[&Record], credits: &[Credit]) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    let mut ended = true;
    for (record, credit) in records.iter().zip(credits) {
        let goes_on = |run: &Run| !ended && run.work == record.work && record.at - run.end < BREAK;
        if !runs.last().is_some_and(goes_on) {
            runs.push(Run { work: record.work.clone(), start: record.at, end: record.at, ..Run::default() });
        }
        let run = runs.last_mut().expect("there is one now");
        run.end = run.end.max(record.at + credit.time);
        run.counted += credit.time;
        run.chars += record.chars;
        run.lines += record.lines;
        run.cards += record.cards;
        ended = credit.ends;
    }
    runs
}

/// Gives what a line alone has to the run of the same game before it: a last
/// line has no time of its own, and would be an entry of 0 seconds.
pub fn join_lone_lines(runs: Vec<Run>) -> Vec<Run> {
    let mut joined: Vec<Run> = Vec::new();
    for run in runs {
        match joined.iter_mut().rev().find(|before| before.work == run.work) {
            Some(before) if run.counted < SECOND => {
                before.chars += run.chars;
                before.lines += run.lines;
                before.cards += run.cards;
            }
            _ => joined.push(run),
        }
    }
    joined
}

/// Adds cards to the run they were made in: the last one of the same work
/// that had begun. A card made later, from an old line, is an entry without
/// time, so that it counts on the day it was made.
pub fn add_cards<'a>(runs: &mut Vec<Run>, cards: impl Iterator<Item = &'a Record>, source: Source) {
    let mut starts: HashMap<String, BTreeMap<i64, usize>> = HashMap::new();
    for (index, run) in runs.iter().enumerate() {
        starts.entry(run.work.clone()).or_default().insert(run.start, index);
    }
    for card in cards {
        let run = starts
            .get(&card.work)
            .and_then(|starts| starts.range(..=card.at).next_back())
            .map(|(_, &index)| index)
            .filter(|&index| card.at < runs[index].end + CARD_WAITS);
        match run {
            Some(index) => runs[index].cards += card.cards,
            None => runs.push(Run {
                key: Some(format!("{}:{}", source.as_str(), card.id)),
                work: card.work.clone(),
                start: card.at,
                end: card.at,
                cards: card.cards,
                ..Run::default()
            }),
        }
    }
}

/// How an entry shows a work.
pub struct Shown {
    /// The built-in key of the activity.
    pub activity: &'static str,
    pub title: String,
    pub detail: Option<Value>,
}

/// The entries a source already has.
struct Old {
    /// By `source_key`: the ID, and whether they changed or deleted it.
    entries: HashMap<String, (String, bool)>,
    /// The keys of runs, by work and start in milliseconds.
    starts: HashMap<String, BTreeMap<i64, String>>,
}

impl Old {
    fn read(conn: &Connection, source: Source) -> rusqlite::Result<Self> {
        let mut old = Self { entries: HashMap::new(), starts: HashMap::new() };
        let mut statement = conn.prepare_cached(
            "SELECT source_key, id, edited = 1 OR hidden = ?2 FROM entries
             WHERE source = ?1 AND via IS NULL AND source_key IS NOT NULL",
        )?;
        let mut rows = statement.query((source, Hidden::Deleted))?;
        while let Some(row) = rows.next()? {
            let key: String = row.get(0)?;
            if let Some((work, start)) = key
                .strip_prefix(source.as_str())
                .and_then(|key| key.strip_prefix(':'))
                .and_then(|key| key.rsplit_once(':'))
                && let Ok(start) = start.parse()
            {
                old.starts.entry(work.to_owned()).or_default().insert(start, key.clone());
            }
            old.entries.insert(key, (row.get(1)?, row.get(2)?));
        }
        Ok(old)
    }

    /// The `source_key` for a run, which is no longer left over then. A run of
    /// lines is named after its first one. If lines from before that come
    /// later, or two runs become one, the entry that is there goes on, above
    /// all one they changed or deleted.
    fn key(&mut self, source: Source, run: &Run) -> String {
        let key = run.key.clone().unwrap_or_else(|| {
            let (start, end) = (run.start / MILLISECOND, run.end / MILLISECOND);
            let new = || format!("{}:{}:{start}", source.as_str(), run.work);
            let Some(starts) = self.starts.get_mut(&run.work) else { return new() };
            let inside: Vec<_> = starts
                .range(start..=end)
                .filter(|(at, _)| **at == start || **at < end)
                .map(|(at, key)| (*at, key.clone()))
                .collect();
            let by_hand = inside.iter().find(|(_, key)| self.entries.get(key).is_some_and(|entry| entry.1));
            let Some((at, key)) = by_hand.or(inside.first()) else { return new() };
            starts.remove(at);
            key.clone()
        });
        self.entries.remove(&key);
        key
    }
}

/// Makes the entries of a source what its runs say.
pub fn write(
    conn: &Connection,
    batch: &Batch,
    source: Source,
    works: &Works,
    runs: Vec<Run>,
    show: impl Fn(&Work) -> Shown,
) -> anyhow::Result<Report> {
    let calendar = db::calendar(conn)?;
    let activities: HashMap<String, String> = db::activities(conn)?
        .into_iter()
        .filter_map(|activity| Some((activity.builtin?, activity.id)))
        .collect();
    let mut old = Old::read(conn, source)?;
    let mut report = Report::default();
    let mut finder = DayFinder::new(&calendar);
    let mut days = BTreeSet::new();
    let (mut characters, mut cards) = (0, 0);
    let number = runs.len();
    for run in runs {
        let shown = show(works.get(&run.work).unwrap_or(&Work::default()));
        // As exact as the database is.
        let (start, end) = (moment(run.start).trunc_subsecs(3), moment(run.end).trunc_subsecs(3));
        let entry = Entry {
            id: new_id(),
            activity_id: activities
                .get(shown.activity)
                .with_context(|| format!("The built-in activity {} is missing", shown.activity))?
                .clone(),
            title: shown.title,
            start_at: start,
            end_at: Some(end),
            utc_offset_min: calendar.offset_at(start),
            seconds: Some(run.counted.clamp(0, run.end - run.start) as f64 / SECOND as f64),
            chars: run.chars,
            lines: run.lines,
            cards_mined: run.cards,
            source,
            via: None,
            device_id: batch.device_id.clone(),
            detail: shown.detail,
            edited: false,
            hidden: Hidden::No,
            source_key: Some(old.key(source, &run)),
            updated_at: batch.now,
        };
        report.put(conn, &entry)?;
        days.insert(finder.day(start));
        characters += run.chars;
        cards += run.cards;
    }
    // What is left was joined to another run, or its lines are gone.
    for (id, _) in old.entries.into_values().filter(|(_, by_hand)| !by_hand) {
        conn.execute("DELETE FROM entries WHERE id = ?1", [id])?;
        report.counts.updated += 1;
    }
    report.note = Some(match days.last() {
        None => "Nothing that counts yet.".to_owned(),
        Some(last) => format!(
            "{} on {}, the last one on {last}. {} and {} mined.",
            amount(number as i64, "entry", "entries"),
            amount(days.len() as i64, "day", "days"),
            amount(characters, "character", "characters"),
            amount(cards, "card", "cards"),
        ),
    });
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(work: &str, second: i64) -> Record {
        Record { work: work.into(), at: second * SECOND, chars: 10, lines: 1, ..Record::default() }
    }

    fn found(lines: &[(Record, i64, bool)]) -> Vec<Run> {
        let records: Vec<_> = lines.iter().map(|line| &line.0).collect();
        let credits: Vec<_> =
            lines.iter().map(|line| Credit { time: line.1 * SECOND, ends: line.2 }).collect();
        runs(&records, &credits)
    }

    #[test]
    fn a_run_ends_at_another_game_a_long_break_or_a_marked_one() {
        let runs = found(&[
            (line("a", 0), 10, false),
            // 299 s uncredited is a pause, 300 s a break.
            (line("a", 309), 10, false),
            (line("a", 619), 10, false),
            (line("b", 640), 10, false),
            (line("b", 660), 10, true),
            (line("b", 670), 0, false),
        ]);
        let times: Vec<_> =
            runs.iter().map(|run| (run.work.as_str(), run.start / SECOND, run.end / SECOND)).collect();
        assert_eq!(times, [("a", 0, 319), ("a", 619, 629), ("b", 640, 670), ("b", 670, 670)]);
        assert_eq!((runs[0].counted, runs[0].chars, runs[0].lines), (20 * SECOND, 20, 2));

        let joined = join_lone_lines(runs);
        assert_eq!(joined.iter().map(|run| run.lines).collect::<Vec<_>>(), [2, 1, 3]);
    }

    #[test]
    fn a_card_belongs_to_the_run_it_was_made_in_or_just_after() {
        let mut runs =
            found(&[(line("a", 0), 60, true), (line("a", 1000), 60, true), (line("b", 1100), 60, true)]);
        let card = |work: &str, second: i64| Record {
            id: format!("card:{second}"),
            cards: 1,
            chars: 0,
            lines: 0,
            ..line(work, second)
        };
        let cards =
            [card("a", 30), card("a", 999), card("a", 1500), card("a", 2859), card("a", 2860), card("c", 5)];
        add_cards(&mut runs, cards.iter(), Source::Lfg);
        assert_eq!(runs.iter().map(|run| run.cards).collect::<Vec<_>>(), [2, 2, 0, 1, 1]);
        assert_eq!(runs[3].key.as_deref(), Some("lfg:card:2860"));
        assert_eq!((runs[4].start, runs[4].end, runs[4].counted), (5 * SECOND, 5 * SECOND, 0));
    }
}
