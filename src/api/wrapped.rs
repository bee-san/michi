//! `/wrapped`: a month, a year or any days as a handful of cards, one fact each.
//!
//! A card has three pieces of text: what comes before the fact, the fact, and
//! what comes after it. Cards that name a title have a second version that
//! doesn't, because pictures of them get shared. What is there from too little
//! isn't there at all.

use std::collections::HashMap;

use axum::Json;
use axum::extract::State;
use chrono::{Datelike, Days, NaiveDate};
use rusqlite::Connection;
use serde_json::{Value, json};

use super::series::{Period, periods};
use super::titles::Shelf;
use super::{App, Params};
use crate::error::Result;
use crate::habits::when;
use crate::ingest::amount;
use crate::model::Activity;
use crate::progress::{grouped, length};
use crate::recap::Cards;
use crate::spans::{Span, period};
use crate::totals::{Log, Sum};
use crate::words::{self, Vocabulary};
use crate::{db, milestones, speed};

/// The most cards between the first and the last one.
const MOST: usize = 7;
/// Which of them stay if there are more, the first ones first.
const FIRST: [&str; 10] =
    ["title", "finished", "kanji", "faster", "when", "characters", "best_day", "streak", "cards", "words"];

/// The least there has to be for a card.
const LEAST_TITLE: i64 = 3600;
const LEAST_CHARACTERS: i64 = 1_000;
const LEAST_CARDS: i64 = 100;
const LEAST_KANJI: usize = 3;
const LEAST_WORDS: i64 = 10;
const LEAST_STREAK: i64 = 5;
/// The most of days is one of so many that had some.
const LEAST_DAYS: i64 = 7;
/// Their speed: so much reading in both stretches, and so many percent.
const LEAST_READING: f64 = 5.0 * 3600.0;
const LEAST_PERCENT: i64 = 5;
/// Nearly every word is new in the first weeks of counting.
const WORDS_SETTLE: u64 = 30;

/// A novel of the usual length.
const NOVEL: i64 = 100_000;

const MOST_KANJI: usize = 3000;
const MOST_FINISHED: usize = 12;
/// The most days of which the calendar of the best day has all.
const MOST_DAYS: i64 = 400;

/// What a stretch of days is called: “December 2026”, “2026”, “9 – 15 March 2026”.
fn name(range: &str, span: &Span) -> String {
    let (from, to) = (span.from, span.to);
    match range {
        "all" => "Everything so far".into(),
        "year" => from.format("%Y").to_string(),
        "month" => from.format("%B %Y").to_string(),
        _ if from == to => from.format("%-d %B %Y").to_string(),
        _ if (from.year(), from.month()) == (to.year(), to.month()) => {
            format!("{} – {}", from.day(), to.format("%-d %B %Y"))
        }
        _ if from.year() == to.year() => format!("{} – {}", from.format("%-d %B"), to.format("%-d %B %Y")),
        _ => format!("{} – {}", from.format("%-d %B %Y"), to.format("%-d %B %Y")),
    }
}

/// The stretch before, in a sentence: “in 2025”, “in November”.
fn name_before(range: &str, from: NaiveDate, to: NaiveDate) -> String {
    match range {
        "year" => format!("in {}", from.format("%Y")),
        "month" => format!("in {}", from.format("%B")),
        "week" => "in the week before".into(),
        _ => format!("in the {} before", amount((to - from).num_days() + 1, "day", "days")),
    }
}

/// From a hundred hours on, minutes only make it longer.
fn time(seconds: i64) -> String {
    length(if seconds >= 360_000 { seconds / 3600 * 60 } else { seconds / 60 })
}

fn days(number: i64) -> String {
    amount(number, "day", "days")
}

fn card(kind: &str, lead: &str, big: String, after: String) -> Value {
    json!({ "kind": kind, "lead": lead, "big": big, "after": after, "hidden": null })
}

/// The same without a name.
fn hide(card: &mut Value, lead: &str, big: String, after: String) {
    card["hidden"] = json!({ "lead": lead, "big": big, "after": after });
}

/// A stretch of days and all that is asked about it.
struct Stretch<'a> {
    conn: &'a Connection,
    log: &'a Log,
    activities: &'a [Activity],
    shelf: &'a Shelf<'a>,
    range: &'a str,
    span: Span,
    /// The last of its days that has come.
    end: NaiveDate,
    sum: Sum,
}

impl Stretch<'_> {
    /// Days, weeks, months or years, so that there are never too many bars.
    fn rows(&self) -> (&'static str, Vec<(NaiveDate, NaiveDate)>) {
        let from = self.log.first_day().map_or(self.span.from, |first| first.max(self.span.from));
        // A month with days to come is drawn whole, and years begin with the log.
        let (from, to) = if self.range == "all" { (from, self.end) } else { (self.span.from, self.span.to) };
        let by = match (to - from).num_days() + 1 {
            ..=31 => "day",
            32..=200 => "week",
            201..=1900 => "month",
            _ => "year",
        };
        (by, periods(by, from, to))
    }

    /// One number for each row.
    fn drawn(&self, card: &mut Value, of: impl Fn(NaiveDate, NaiveDate) -> i64) {
        let (by, rows) = self.rows();
        let row =
            |(from, to): &(NaiveDate, NaiveDate)| json!({ "from": from, "to": to, "value": of(*from, *to) });
        card["by"] = json!(by);
        card["rows"] = rows.iter().map(row).collect();
    }

    fn time(&self) -> Value {
        let after = format!("with Japanese, on {}.", days(self.sum.days_with_time));
        let mut card = card("time", "You spent", time(self.sum.seconds), after);
        self.drawn(&mut card, |from, to| self.log.sum(from, to).seconds);
        card
    }

    fn title(&self) -> Option<Value> {
        let (titles, _) = self.shelf.most(self.span.from, self.end, 1);
        let title = titles.into_iter().next()?;
        let seconds = title["seconds"].as_i64().filter(|seconds| *seconds >= LEAST_TITLE)?;
        let on = days(title["days"].as_i64()?);
        let name = title["title"].as_str()?.to_owned();
        let after = format!("{} on {on}.", time(seconds));
        let mut card = card("title", "You spent the most time with", name, after);
        hide(&mut card, "One title had", time(seconds), format!("of your time, on {on}."));
        card["titles"] = json!([title]);
        Some(card)
    }

    fn characters(&self) -> Option<Value> {
        let characters = self.sum.characters;
        let novels = (characters as f64 / NOVEL as f64).round() as i64;
        let after = match novels {
            0 => "characters.".to_owned(),
            1 => "characters, about a novel’s worth.".to_owned(),
            _ => format!("characters, about {} novels’ worth.", grouped(novels)),
        };
        let mut card = card("characters", "You read", grouped(characters), after);
        card["novels"] = json!(novels);
        self.drawn(&mut card, |from, to| self.log.sum(from, to).characters);
        (characters >= LEAST_CHARACTERS).then_some(card)
    }

    /// Only good news, like everywhere: a harder book makes anyone slower.
    fn faster(&self) -> Option<Value> {
        let (from, to) = self.span.before?;
        let kinds = speed::kinds(self.log, self.activities);
        let mut read: Vec<_> = kinds
            .iter()
            .map(|kind| (kind, kind.sum(self.span.from, self.end), kind.sum(from, to)))
            .filter(|(_, now, before)| now.seconds.min(before.seconds) >= LEAST_READING)
            .collect();
        read.sort_by(|a, b| b.1.seconds.total_cmp(&a.1.seconds));
        read.into_iter().find_map(|(kind, now, before)| {
            let (now, before) = (now.speed(LEAST_READING)?, before.speed(LEAST_READING)?);
            let percent = ((now as f64 / before.max(1) as f64 - 1.0) * 100.0).round() as i64;
            let activity = self.activities.iter().find(|activity| activity.id == kind.activity_id)?;
            let lead = match kinds.len() {
                1 => "You read".to_owned(),
                _ => format!("{}: you read", activity.name),
            };
            let than = name_before(self.range, from, to);
            let after = format!("than {than}, at {} an hour.", amount(now, "character", "characters"));
            let mut card = card("faster", &lead, format!("{percent}% faster"), after);
            let before_name = match period(self.range, from) {
                Some(_) => name(self.range, &Span::between(from, to)),
                None => name("days", &Span::between(from, to)),
            };
            card["speed"] = json!({
                "now": now,
                "now_name": name(self.range, &self.span),
                "before": before,
                "before_name": before_name,
            });
            (percent >= LEAST_PERCENT).then_some(card)
        })
    }

    fn kanji(&self, cards: &Cards) -> Option<Value> {
        let new = cards.new_kanji(self.span.from, self.end);
        let known = grouped(cards.known_kanji(self.end));
        let after = if known == grouped(new.len() as i64) {
            "so far.".to_owned()
        } else if self.end == self.log.today {
            format!("and know {known} now.")
        } else {
            format!("and knew {known} at the end.")
        };
        let big = amount(new.len() as i64, "kanji", "kanji");
        let mut card = card("kanji", "You learned", big, after);
        card["kanji"] = json!(new.iter().take(MOST_KANJI).collect::<String>());
        (new.len() >= LEAST_KANJI).then_some(card)
    }

    fn words(&self) -> Result<Option<Value>> {
        let settled = words::since(self.conn)?.map(|since| since + Days::new(WORDS_SETTLE));
        if settled.is_none_or(|settled| settled > self.span.from) {
            return Ok(None);
        }
        let mut new: HashMap<NaiveDate, i64> = HashMap::new();
        for word in Vocabulary::read(self.conn)?.words {
            *new.entry(word.first().0).or_default() += 1;
        }
        let of = |from: NaiveDate, to: NaiveDate| {
            new.iter().filter(|(day, _)| (from..=to).contains(day)).map(|(_, words)| words).sum::<i64>()
        };
        let words = of(self.span.from, self.end);
        let big = amount(words, "new word", "new words");
        let mut card = card("words", "You met", big, "in what you read.".into());
        self.drawn(&mut card, of);
        Ok((words >= LEAST_WORDS).then_some(card))
    }

    fn cards(&self) -> Option<Value> {
        let on = self.log.days().range(self.span.from..=self.end).filter(|(_, day)| day.cards > 0).count();
        let big = amount(self.sum.cards, "card", "cards");
        let mut card = card("cards", "You reviewed", big, format!("on {}.", days(on as i64)));
        self.drawn(&mut card, |from, to| self.log.sum(from, to).cards);
        (self.sum.cards >= LEAST_CARDS).then_some(card)
    }

    fn best_day(&self) -> Option<Value> {
        let (day, seconds) = self.sum.best.filter(|_| self.sum.days_with_time >= LEAST_DAYS)?;
        // With the year if the name of the stretch doesn't say it.
        let one_year = self.span.from.year() == self.span.to.year();
        let big = day.format(if one_year { "%-d %B" } else { "%-d %B %Y" }).to_string();
        let after = format!("a {} with {} of Japanese.", day.format("%A"), length(seconds / 60));
        let mut card = card("best_day", "Your biggest day was", big, after);
        let whole = (self.span.to - self.span.from).num_days() < MOST_DAYS;
        let (from, to) =
            if whole { (self.span.from, self.span.to) } else { period("month", day).unwrap_or((day, day)) };
        let each = from.iter_days().take_while(|day| *day <= to).map(|day| self.log.day(day).seconds);
        card["day"] = json!(day);
        card["days"] = json!({ "from": from, "seconds": each.collect::<Vec<_>>() });
        Some(card)
    }

    fn when(&self) -> Option<Value> {
        let hours = when(self.log, self.span.from, self.end)?.hours;
        let hours: Vec<(u32, i64)> = hours
            .iter()
            .map(|(hour, days)| (*hour, days.iter().map(|cell| cell.seconds).sum::<f64>().round() as i64))
            .collect();
        let (hour, seconds) = *hours.iter().rev().max_by_key(|(_, seconds)| *seconds)?;
        let after = format!(
            "with {} between {hour:02}:00 and {:02}:00, all days together.",
            time(seconds),
            (hour + 1) % 24
        );
        let mut card = card("when", "Your busiest hour begins at", format!("{hour:02}:00"), after);
        card["hours"] =
            hours.iter().map(|(hour, seconds)| json!({ "hour": hour, "seconds": seconds })).collect();
        Some(card)
    }

    fn streak(&self) -> Option<Value> {
        let (mut now, mut start) = (0, self.span.from);
        let mut longest = (0, start, start);
        for day in self.span.from.iter_days().take_while(|day| *day <= self.end) {
            let after = self.log.streak_after(day, now);
            if after == 1 && now == 0 {
                start = day;
            }
            now = after;
            if now > longest.0 {
                longest = (now, start, day);
            }
        }
        let (number, from, to) = longest;
        let one_year = self.span.from.year() == self.span.to.year();
        let written = |day: NaiveDate| day.format(if one_year { "%-d %B" } else { "%-d %B %Y" }).to_string();
        let after = format!("in a row, from {} to {}.", written(from), written(to));
        let mut card = card("streak", "You kept going for", days(number), after);
        card["streak"] = json!({ "days": number, "from": from, "to": to });
        (number >= LEAST_STREAK).then_some(card)
    }

    fn finished(&self) -> Result<Option<Value>> {
        let within = |day: &NaiveDate| (self.span.from..=self.end).contains(day);
        let mut titles: Vec<Value> = Vec::new();
        let mut last = None;
        for milestone in milestones::all(self.conn)? {
            let day = self.log.calendar.day_of(milestone.reached_at);
            let title = milestones::finished_title(&milestone.key).filter(|_| within(&day));
            let Some(title) = title.and_then(|id| self.shelf.brief_of(id)) else { continue };
            // Two names of it can both have been finished once.
            if titles.iter().all(|other| other["id"] != title["id"]) {
                titles.push(title);
                last = Some(day);
            }
        }
        let Some(last) = last else { return Ok(None) };
        let number = amount(titles.len() as i64, "title", "titles");
        let mut card = match titles.as_slice() {
            [title] => {
                let name = title["title"].as_str().unwrap_or_default().to_owned();
                let on = format!("on {}.", last.format("%-d %B %Y"));
                let mut card = card("finished", "You finished", name, on.clone());
                hide(&mut card, "You finished", number, on);
                card
            }
            _ => {
                let mut card = card("finished", "You finished", number.clone(), "from start to end.".into());
                hide(&mut card, "You finished", number, "from start to end.".into());
                card
            }
        };
        titles.truncate(MOST_FINISHED);
        card["titles"] = json!(titles);
        Ok(Some(card))
    }

    /// The last card has the numbers of the others together.
    fn all(&self, name: &str, others: &[Value]) -> Value {
        let mut card = card("all", name, time(self.sum.seconds), "of Japanese.".into());
        let of = |kind: &str| others.iter().find(|card| card["kind"] == kind);
        let titles =
            of("finished").and_then(|card| card["titles"].as_array()).map_or(0, |list| list.len() as i64);
        let kanji = of("kanji").and_then(|card| card["big"].as_str()).unwrap_or_default();
        let streak = of("streak").and_then(|card| card["big"].as_str()).unwrap_or_default();
        let numbers = [
            ("Characters read", (self.sum.characters > 0).then(|| grouped(self.sum.characters))),
            ("Cards reviewed", (self.sum.cards > 0).then(|| grouped(self.sum.cards))),
            ("New kanji", kanji.split(' ').next().filter(|kanji| !kanji.is_empty()).map(str::to_owned)),
            (
                if titles == 1 { "Title finished" } else { "Titles finished" },
                (titles > 0).then(|| grouped(titles)),
            ),
            ("Days in a row", streak.split(' ').next().filter(|days| !days.is_empty()).map(str::to_owned)),
            ("Days with Japanese", Some(grouped(self.sum.days_with_time))),
        ];
        card["numbers"] = numbers
            .into_iter()
            .filter_map(|(name, text)| Some(json!({ "name": name, "text": text? })))
            .collect();
        card
    }
}

pub async fn wrapped(State(app): State<App>, Params(mut params): Params) -> Result<Json<Value>> {
    let chosen = Period::take(&mut params)?;
    params.finish()?;
    app.run(move |conn, now| {
        let log = Log::read(conn, now)?;
        let activities = db::activities(conn)?;
        let shelf = Shelf::read(conn, &log, &activities)?;
        milestones::update(conn, &log)?;
        let span = chosen.span(&log);
        let end = span.to.min(log.today);
        let going_on = (span.from..=span.to).contains(&log.today) && chosen.range != "all";
        let name = name(&chosen.range, &span);
        let mut cards = Vec::new();
        let sum = log.sum(span.from, end);
        // Less than a minute is nothing to look back on.
        if sum.seconds >= 60 {
            let stretch = Stretch {
                conn,
                log: &log,
                activities: &activities,
                shelf: &shelf,
                range: &chosen.range,
                span,
                end,
                sum,
            };
            let anki = Cards::read(conn)?;
            // In the order they are turned.
            let all: Vec<Value> = [
                stretch.best_day(),
                stretch.title(),
                stretch.characters(),
                stretch.faster(),
                stretch.kanji(&anki),
                stretch.cards(),
                stretch.words()?,
                stretch.when(),
                stretch.streak(),
                stretch.finished()?,
            ]
            .into_iter()
            .flatten()
            .collect();
            let there: Vec<_> =
                FIRST.iter().filter(|kind| all.iter().any(|card| card["kind"] == **kind)).collect();
            let shown = &there[..there.len().min(MOST)];
            let last = stretch.all(&if going_on { format!("{name} so far") } else { name.clone() }, &all);
            cards.push(stretch.time());
            cards.extend(all.into_iter().filter(|card| shown.iter().any(|kind| card["kind"] == **kind)));
            // It would only repeat one or two.
            if cards.len() > 2 {
                cards.push(last);
            }
        }
        Ok(Json(json!({
            "range": chosen.range,
            "from": span.from,
            "to": span.to,
            "name": name,
            "over": !going_on && span.to < log.today,
            "cards": cards,
        })))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stretch_has_the_shortest_name_that_is_clear() {
        let day = |text: &str| text.parse::<NaiveDate>().unwrap();
        let of = |range: &str, from: &str, to: &str| {
            let span = Span::between(day(from), day(to));
            (name(range, &span), name_before(range, day(from), day(to)))
        };
        assert_eq!(of("year", "2026-01-01", "2026-12-31"), ("2026".into(), "in 2026".into()));
        assert_eq!(of("month", "2026-12-01", "2026-12-31"), ("December 2026".into(), "in December".into()));
        assert_eq!(
            of("week", "2026-03-09", "2026-03-15"),
            ("9 – 15 March 2026".into(), "in the week before".into())
        );
        assert_eq!(of("days", "2026-03-30", "2026-04-02").0, "30 March – 2 April 2026");
        assert_eq!(
            of("days", "2025-12-30", "2026-01-02"),
            ("30 December 2025 – 2 January 2026".into(), "in the 4 days before".into())
        );
        assert_eq!(of("day", "2026-03-09", "2026-03-09").0, "9 March 2026");
    }

    #[test]
    fn long_times_have_no_minutes() {
        assert_eq!(time(359_940), "99 h 59 min");
        assert_eq!(time(360_000 + 1800), "100 h");
    }
}
