//! The tools that only read.

use chrono::{DateTime, Days, NaiveDate, Utc};
use rusqlite::Connection;
use serde_json::{Value, json};

use super::plain::{self, here, local, put_time, tidy, with_weekday};
use crate::api::achievements_json;
use crate::entries::find_activity;
use crate::error::Result;
use crate::fields::Fields;
use crate::goals::Goal;
use crate::ingest::amount;
use crate::model::{Activity, Entry, GoalKind, IngestSource, Source};
use crate::progress::{length, pace, progress, streak_text};
use crate::totals::{Log, Title};
use crate::{db, devices, milestones};

/// The most entries, titles and single days in one answer.
const MOST_ENTRIES: usize = 30;
const MOST_TITLES: usize = 12;
const MOST_DAYS: i64 = 14;

fn app(source: Source) -> &'static str {
    match source {
        Source::Auto => "Tidepool",
        Source::Anki => "Anki",
        Source::Gsm => "GameSentenceMiner",
        Source::Telly => "Telly",
        Source::Lfg => "LearnFromGames",
        Source::Bsm => "Blood Sentence Miner",
        Source::Gromit => "Gromit Reader",
        Source::Toggl => "Toggl",
        Source::Added => "added by hand",
        Source::Timer => "timer",
    }
}

fn name_of(activities: &[Activity], id: &str) -> String {
    activities.iter().find(|activity| activity.id == id).map_or(String::new(), |found| tidy(&found.name))
}

/// An entry with its times as they saw them on the clock.
pub fn entry_json(entry: &Entry, activities: &[Activity], now: DateTime<Utc>) -> Value {
    let seconds = entry
        .seconds
        .map_or_else(|| (entry.end_or(now) - entry.start_at).num_seconds(), |s| s.round() as i64);
    let mut answer = json!({
        "id": entry.id,
        "kind": name_of(activities, &entry.activity_id),
        "title": tidy(&entry.title),
        "start": local(entry.start_at, entry.utc_offset_min),
        "end": entry.end_at.map(|end| local(end, entry.utc_offset_min)),
    });
    put_time(&mut answer, seconds);
    answer["characters"] = json!(entry.chars);
    if entry.cards_mined > 0 {
        answer["cards_mined"] = json!(entry.cards_mined);
    }
    answer["from"] = json!(app(entry.source));
    if entry.end_at.is_none() {
        answer["running"] = json!(true);
    }
    answer
}

fn kinds_json(seconds: &std::collections::BTreeMap<String, i64>, activities: &[Activity]) -> Vec<Value> {
    let mut kinds: Vec<_> = seconds.iter().filter(|(_, seconds)| **seconds > 0).collect();
    kinds.sort_by_key(|(_, seconds)| -**seconds);
    let kinds = kinds.into_iter().map(|(id, seconds)| {
        let mut kind = json!({ "kind": name_of(activities, id) });
        put_time(&mut kind, *seconds);
        kind
    });
    kinds.collect()
}

/// Entries of a day that go with a kind and a title, from `skip` on. Says so
/// if there are more than it shows.
fn entries_json(
    log: &Log,
    activities: &[Activity],
    day: NaiveDate,
    only: &Only,
    skip: usize,
    notes: &mut Vec<String>,
) -> (Vec<Value>, usize) {
    let mut all = log.entries_on(day);
    all.retain(|(entry, _)| only.fits(&entry.activity_id, &entry.title));
    let count = all.len();
    let shown: Vec<_> = all
        .into_iter()
        .skip(skip)
        .take(MOST_ENTRIES)
        .map(|(entry, counted)| {
            let mut answer = entry_json(entry, activities, log.now);
            if answer["minutes"] != json!(counted / 60) {
                answer["minutes_counted_this_day"] = json!(counted / 60);
            }
            answer
        })
        .collect();
    if shown.len() + skip < count {
        notes.push(format!(
            "Only {} of {count} entries are shown. For the next ones, call “entries” with day {day} and skip {}.",
            shown.len(),
            skip + shown.len()
        ));
    }
    (shown, count)
}

/// Narrows entries and titles down.
struct Only {
    activity_id: Option<String>,
    /// In small letters.
    title: Option<String>,
}

impl Only {
    const ALL: Self = Self { activity_id: None, title: None };

    fn take(conn: &Connection, fields: &mut Fields) -> Result<Self> {
        let kind = fields.text("kind", 200)?.filter(|kind| !kind.is_empty());
        let title = fields.text("title", 500)?.filter(|title| !title.is_empty());
        Ok(Self {
            activity_id: kind.map(|kind| find_kind(conn, &kind)).transpose()?.map(|found| found.id),
            title: title.map(|title| title.to_lowercase()),
        })
    }

    fn is_all(&self) -> bool {
        self.activity_id.is_none() && self.title.is_none()
    }

    fn fits(&self, activity_id: &str, title: &str) -> bool {
        self.activity_id.as_deref().is_none_or(|id| id == activity_id)
            && self.title.as_deref().is_none_or(|words| title.to_lowercase().contains(words))
    }
}

/// The activity with this name. Refuses others with the names there are.
pub fn find_kind(conn: &Connection, sent: &str) -> Result<Activity> {
    find_activity(conn, sent).map_err(|mut error| {
        if error.field.is_some() {
            let names: Vec<_> = db::activities(conn)
                .unwrap_or_default()
                .into_iter()
                .filter(|activity| !activity.archived)
                .map(|activity| format!("“{}”", activity.name))
                .collect();
            error.message = format!("There is no kind “{}”. Use one of {}.", tidy(sent), names.join(", "));
            error.field = Some("kind".into());
        }
        error
    })
}

/// The totals of a day, for the answers of tools that changed it.
pub fn day_json(log: &Log, day: NaiveDate) -> Value {
    let total = log.day(day);
    let mut answer = json!({ "day": with_weekday(day) });
    put_time(&mut answer, total.seconds);
    if let Some(target) = log.target(GoalKind::DailyMinutes, None, day) {
        answer["goal_minutes"] = json!(target);
        answer["goal_reached"] = json!(log.reached(day));
        if day == log.today {
            answer["goal_text"] = json!(progress(log, GoalKind::DailyMinutes, None, target).text);
        }
    }
    if day == log.today {
        answer["streak_days"] = json!(log.streak().days);
    }
    answer
}

fn streak_json(log: &Log) -> Value {
    let streak = log.streak();
    json!({
        "days": streak.days,
        "includes_today": streak.includes_today,
        "longest_days": streak.longest,
        "days_at_goal_in_last_30": streak.at_goal_last_30,
        "text": streak_text(&streak),
    })
}

/// This week so far, against its goal and earlier weeks.
fn week_json(log: &Log) -> Value {
    let monday = crate::days::week_start(log.today);
    let sum = log.sum(monday, log.today);
    let mut answer = json!({ "from": monday });
    put_time(&mut answer, sum.seconds);
    answer["days_at_goal"] = json!(sum.days_at_goal);
    if let Some(target) = log.target(GoalKind::WeeklyMinutes, None, log.today) {
        let progress = progress(log, GoalKind::WeeklyMinutes, None, target);
        answer["goal_minutes"] = json!(target);
        answer["left_minutes"] = json!(progress.left);
        answer["goal_text"] = json!(progress.text);
    }
    answer["pace_text"] = json!(pace(log).map(|pace| pace.text));
    answer
}

/// Milestones of the last days that no page has shown. Reading them here
/// doesn't take the news away from the pages.
fn new_milestones(conn: &Connection, log: &Log) -> Result<Vec<String>> {
    milestones::update(conn, log)?;
    let new = milestones::all(conn)?.into_iter().filter(|milestone| !milestone.seen);
    Ok(new.map(|milestone| tidy(&milestone.name())).collect())
}

pub fn today(conn: &mut Connection, now: DateTime<Utc>, _: Option<String>, fields: Fields) -> Result<Value> {
    fields.finish()?;
    let log = Log::read(conn, now)?;
    let activities = db::activities(conn)?;
    let today = log.today;
    let total = log.day(today);
    let mut notes = Vec::new();
    let (entries, count) = entries_json(&log, &activities, today, &Only::ALL, 0, &mut notes);
    let mut answer = json!({
        "day": with_weekday(today),
        "now": here(&log.calendar, now),
        "day_ends": here(&log.calendar, log.calendar.day_start(today + Days::new(1))),
    });
    put_time(&mut answer, total.seconds);
    answer["goal"] = json!(log.target(GoalKind::DailyMinutes, None, today).map(|target| {
        let progress = progress(&log, GoalKind::DailyMinutes, None, target);
        json!({
            "target_minutes": target,
            "left_minutes": progress.left,
            "reached": progress.reached,
            "text": progress.text,
        })
    }));
    // What each goal with an end asks for today, in the same time and reading.
    let parts = plans_json(conn, &log, &activities)?;
    answer["goals_with_an_end"] =
        parts.into_iter().filter(|plan| !plan["today"].is_null()).collect::<Vec<_>>().into();
    answer["streak"] = streak_json(&log);
    answer["week"] = week_json(&log);
    answer["anki_cards_reviewed"] = json!(total.cards);
    answer["characters"] = json!(total.characters);
    answer["cards_mined"] = json!(total.cards_mined);
    answer["kinds"] = json!(kinds_json(&total.activities, &activities));
    answer["timer"] = json!(log.timer().map(|timer| entry_json(timer, &activities, now)));
    answer["entries"] = json!(entries);
    answer["entries_in_all"] = json!(count);
    answer["new_milestones"] = json!(new_milestones(conn, &log)?);
    answer["notes"] = json!(notes);
    Ok(answer)
}

fn title_json(title: &Title, activities: &[Activity]) -> Value {
    let mut answer = json!({ "kind": name_of(activities, &title.activity_id), "title": tidy(&title.title) });
    put_time(&mut answer, title.seconds);
    answer["characters"] = json!(title.characters);
    if title.cards_mined > 0 {
        answer["cards_mined"] = json!(title.cards_mined);
    }
    answer["last_day"] = json!(with_weekday(title.last_day));
    answer
}

/// “33 min more than”, “2 h less than”, “the same as”.
fn difference(seconds: i64, before: i64) -> (i64, String) {
    let minutes = seconds / 60 - before / 60;
    let text = match minutes {
        0 => "The same as".to_owned(),
        more if more > 0 => format!("{} more than", length(more)),
        less => format!("{} less than", length(-less)),
    };
    (minutes, text)
}

pub fn summary(
    conn: &mut Connection,
    now: DateTime<Utc>,
    _: Option<String>,
    mut fields: Fields,
) -> Result<Value> {
    let log = Log::read(conn, now)?;
    let activities = db::activities(conn)?;
    let span = plain::span(&mut fields, &log)?;
    let only = Only::take(conn, &mut fields)?;
    fields.finish()?;
    let sum = log.sum(span.from, span.to);
    let days = span.days_so_far(log.today);
    let going_on = (span.from..=span.to).contains(&log.today);
    let mut notes = Vec::new();

    let mut answer = json!({
        "from": with_weekday(span.from),
        "to": with_weekday(span.to.min(log.today)),
        "days": days,
        "includes_today": going_on,
    });
    put_time(&mut answer, sum.seconds);
    answer["average_minutes_a_day"] = json!(sum.seconds / 60 / days.max(1));
    answer["anki_cards_reviewed"] = json!(sum.cards);
    answer["characters"] = json!(sum.characters);
    answer["cards_mined"] = json!(sum.cards_mined);
    answer["days_with_time"] = json!(sum.days_with_time);
    answer["days_at_goal"] = json!(sum.days_at_goal);
    // The goal a span had at its end.
    let goal = |to: NaiveDate| log.target(GoalKind::DailyMinutes, None, to.min(log.today));
    answer["daily_goal_minutes"] = json!(goal(span.to));
    let known = db::known_cards(conn)?.range(..=span.to).next_back().map(|(_, cards)| *cards);
    answer["anki_cards_known_at_the_end"] = json!(known);
    answer["best_day"] = json!(sum.best.map(|(day, seconds)| {
        let mut best = json!({ "day": with_weekday(day) });
        put_time(&mut best, seconds);
        best
    }));
    answer["kinds"] = json!(kinds_json(&sum.activities, &activities));

    // A search also finds a title of which there are only cards.
    let of =
        |from, to| if only.title.is_some() { log.titles_and_cards(from, to) } else { log.titles(from, to) };
    let mut titles = of(span.from, span.to);
    titles.retain(|title| only.fits(&title.activity_id, &title.title));
    if !only.is_all() {
        let mut matching = json!({ "titles": titles.len() });
        put_time(&mut matching, titles.iter().map(|title| title.seconds).sum());
        matching["characters"] = json!(titles.iter().map(|title| title.characters).sum::<i64>());
        matching["cards_mined"] = json!(titles.iter().map(|title| title.cards_mined).sum::<i64>());
        if let Some((from, to)) = span.before {
            let before = log.titles(from, to);
            let before = before.iter().filter(|title| only.fits(&title.activity_id, &title.title));
            matching["minutes_in_all_of_the_span_before"] =
                json!(before.map(|title| title.seconds).sum::<i64>() / 60);
        }
        answer["matching"] = matching;
        notes.push("“matching” and “titles” are only about the kind or title you asked for. All other numbers are for everything.".to_owned());
        if titles.is_empty() {
            let all = log.titles(span.from, span.to);
            let names: Vec<_> = all
                .iter()
                .filter(|title| !title.title.is_empty())
                .take(MOST_TITLES)
                .map(|title| format!("“{}”", tidy(&title.title)))
                .collect();
            let others = if names.is_empty() { "none".to_owned() } else { names.join(", ") };
            notes.push(format!(
                "Nothing here matches. The titles of these days: {others}. The same thing can have a Japanese title. \
                 If it isn’t there, try the span “all”."
            ));
        }
    }
    let shown: Vec<_> = titles.iter().take(MOST_TITLES).map(|title| title_json(title, &activities)).collect();
    if shown.len() < titles.len() {
        notes.push(format!(
            "Only the {} titles with the most time are shown, of {}. Send “title” or “kind” to find others.",
            shown.len(),
            titles.len()
        ));
    }
    answer["titles"] = json!(shown);

    if let Some((from, to)) = span.before {
        let before = log.sum(from, to);
        let mut json = json!({ "from": with_weekday(from), "to": with_weekday(to) });
        put_time(&mut json, before.seconds);
        json["anki_cards_reviewed"] = json!(before.cards);
        json["characters"] = json!(before.characters);
        let length = (to - from).num_days() + 1;
        json["average_minutes_a_day"] = json!(before.seconds / 60 / length);
        json["days_at_goal"] = json!(before.days_at_goal);
        json["daily_goal_minutes"] = json!(goal(to));
        if goal(to) != goal(span.to) {
            notes.push(
                "The daily goal was another one in the span before, so “days_at_goal” of the two can’t be compared."
                    .to_owned(),
            );
        }
        json["kinds"] = json!(kinds_json(&before.activities, &activities));
        let same_point = span.seconds_before_at_same_point(&log);
        if let Some(seconds) = same_point {
            json["minutes_by_this_point"] = json!(seconds / 60);
            notes.push(
                "Today isn’t over, so “compared” looks at the span before only up to the same point. \
                 Its other numbers are for all of it."
                    .to_owned(),
            );
        }
        let (minutes, text) = difference(sum.seconds, same_point.unwrap_or(before.seconds));
        answer["before"] = json;
        answer["compared"] = json!({
            "minutes": minutes,
            "text": format!(
                "{text} {} before{}.",
                if span.from == span.to { "the day" } else { "the span" },
                if same_point.is_some() { " had at the same point" } else { "" }
            ),
        });
    }
    if days > 1 && days <= MOST_DAYS {
        let day_json = |day: NaiveDate| {
            let total = log.day(day);
            let mut json = json!({ "day": with_weekday(day) });
            put_time(&mut json, total.seconds);
            json["characters"] = json!(total.characters);
            json["anki_cards_reviewed"] = json!(total.cards);
            json
        };
        answer["each_day"] = span.from.iter_days().take(days as usize).map(day_json).collect();
    }
    answer["notes"] = json!(notes);
    Ok(answer)
}

pub fn entries(
    conn: &mut Connection,
    now: DateTime<Utc>,
    _: Option<String>,
    mut fields: Fields,
) -> Result<Value> {
    let log = Log::read(conn, now)?;
    let activities = db::activities(conn)?;
    let day = plain::day(&mut fields, "day", log.today)?.unwrap_or(log.today);
    let only = Only::take(conn, &mut fields)?;
    let skip = fields.whole("skip", 0..=10_000)?.unwrap_or(0) as usize;
    fields.finish()?;
    let mut notes = Vec::new();
    let (entries, count) = entries_json(&log, &activities, day, &only, skip, &mut notes);
    if count == 0 && !only.is_all() {
        let all = log.entries_on(day).len();
        notes.push(format!(
            "Nothing on this day matches. Without “kind” and “title”, it has {}.",
            amount(all as i64, "entry", "entries")
        ));
    }
    let mut answer = day_json(&log, day);
    let total = log.day(day);
    answer["characters"] = json!(total.characters);
    answer["anki_cards_reviewed"] = json!(total.cards);
    answer["entries"] = json!(entries);
    answer["entries_in_all"] = json!(count);
    answer["notes"] = json!(notes);
    Ok(answer)
}

fn unit(kind: GoalKind) -> &'static str {
    match kind {
        GoalKind::DailyMinutes | GoalKind::WeeklyMinutes => "minutes",
        GoalKind::WeeklyDays => "days",
        GoalKind::DailyCards => "Anki cards",
        GoalKind::DailyCharacters => "characters",
    }
}

/// A goal, with how far it is now.
pub fn goal_json(log: &Log, activities: &[Activity], goal: &Goal) -> Value {
    let progress = progress(log, goal.kind, goal.activity_id.as_deref(), goal.target);
    json!({
        "goal": goal.kind,
        "for_kind": goal.activity_id.as_deref().map(|id| name_of(activities, id)),
        "target": goal.target,
        "unit": unit(goal.kind),
        "since": goal.effective_from,
        "done": progress.done,
        "left": progress.left,
        "reached": progress.reached,
        "text": progress.text,
    })
}

/// Goals with an end, in the few words a chat needs.
fn plans_json(conn: &Connection, log: &Log, activities: &[Activity]) -> Result<Vec<Value>> {
    let short = |plan: Value| {
        json!({
            "goal": plan["kind"],
            "title": plan["title"],
            "for_kind": plan["activity"],
            "from": plan["from"],
            "by": plan["to"],
            "state": plan["state"],
            "target": plan["target"],
            "done": plan["done"],
            "unit": plan["unit"],
            "a_day": plan["a_day"],
            "today": plan["today"],
            "text": plan["text"],
            "heading": plan["heading"]["text"],
        })
    };
    Ok(crate::api::plans::plans_json(conn, log, activities)?.into_iter().map(short).collect())
}

pub fn goals(conn: &mut Connection, now: DateTime<Utc>, _: Option<String>, fields: Fields) -> Result<Value> {
    fields.finish()?;
    let log = Log::read(conn, now)?;
    let activities = db::activities(conn)?;
    let mut current: Vec<_> = log.goals.iter().filter(|goal| goal.effective_to.is_none()).collect();
    current.sort_by_key(|goal| {
        (GoalKind::ALL.iter().position(|kind| *kind == goal.kind), goal.activity_id.is_some())
    });
    let best = |day: Option<(NaiveDate, i64)>, name: &str| {
        day.map(|(day, seconds)| {
            let mut best = json!({ name: with_weekday(day) });
            put_time(&mut best, seconds);
            best
        })
    };
    let new = new_milestones(conn, &log)?;
    let next = milestones::next(&log, &milestones::all(conn)?)
        .into_iter()
        .map(|next| json!({ "name": next["name"], "done": next["done"], "left": next["left"] }));
    let mut notes = Vec::new();
    if log.target(GoalKind::DailyMinutes, None, log.today).is_none() {
        notes.push("There is no daily goal, so a day with at least one minute counts for the streak.");
    }
    Ok(json!({
        "day": with_weekday(log.today),
        "goals": current.into_iter().map(|goal| goal_json(&log, &activities, goal)).collect::<Vec<_>>(),
        "goals_with_an_end": plans_json(conn, &log, &activities)?,
        "heading": crate::heading::next_numbers(&log).iter().map(|next| next["text"].clone()).collect::<Vec<_>>(),
        "rest_days": crate::rest::spans(crate::rest::days(conn)?),
        "streak": streak_json(&log),
        "week": week_json(&log),
        "best_day": best(log.first_day().and_then(|first| log.sum(first, log.today).best), "day"),
        "best_week": best(log.best_week(), "from"),
        "next_milestones": next.collect::<Vec<_>>(),
        "new_milestones": new,
        "notes": notes,
    }))
}

/// What is earned and what is next, without the drawings of the pages.
pub fn achievements(
    conn: &mut Connection,
    now: DateTime<Utc>,
    _: Option<String>,
    fields: Fields,
) -> Result<Value> {
    fields.finish()?;
    let answer = achievements_json(conn, now)?;
    let mut notes = Vec::new();
    if answer["on"] == false {
        notes.push("The user has switched achievements off in Settings, so don’t bring them up.");
    }
    let (mut earned, mut open) = (Vec::new(), Vec::new());
    let groups = answer["groups"].as_array().into_iter().flatten();
    for one in groups.flat_map(|group| group["achievements"].as_array().into_iter().flatten()) {
        let mut short = json!({ "name": one["name"] });
        for (name, value) in [("what", &one["what"]), ("title", &one["title"])] {
            if let Some(text) = value.as_str() {
                short[name] = json!(tidy(text));
            }
        }
        match one["day"].as_str() {
            Some(day) => {
                short["day"] = json!(day);
                earned.push(short);
            }
            None => {
                short["progress"] = one["text"].clone();
                open.push(short);
            }
        }
    }
    earned.sort_by_key(|one| std::cmp::Reverse(one["day"].as_str().map(str::to_owned)));
    let nearest = answer["nearest"].as_array().into_iter().flatten().map(|one| one["name"].clone());
    Ok(json!({
        "earned_in_all": earned.len(),
        "earned": earned,
        "nearest": nearest.collect::<Vec<_>>(),
        "not_yet": open,
        "secret_ones_left": answer["secrets"],
        "notes": notes,
    }))
}

pub fn data_sources(
    conn: &mut Connection,
    now: DateTime<Utc>,
    _: Option<String>,
    fields: Fields,
) -> Result<Value> {
    fields.finish()?;
    let calendar = db::calendar(conn)?;
    let at = |at: Option<DateTime<Utc>>| at.map(|at| here(&calendar, at));
    let mut sources = Vec::new();
    for &source in IngestSource::ALL {
        let name = Source::parse(source.as_str()).map_or("Tidepool", app);
        let answer = conn
            .prepare_cached("SELECT status, last_run_at, detail FROM ingest_sources WHERE name = ?1")?
            .query_row([source], |row| {
                let status = match row.get::<_, String>(0)?.as_str() {
                    "never" => "has never sent anything",
                    "ok" => "worked",
                    _ => "had a problem, see detail",
                };
                Ok(json!({
                    "app": name,
                    "last_time": status,
                    "last_sent_or_checked": at(row.get(1)?),
                    "detail": row.get::<_, Option<String>>(2)?.as_deref().map(tidy),
                }))
            })?;
        sources.push(answer);
    }
    let devices: Vec<_> = devices::devices(conn)?
        .into_iter()
        .filter(|device| device.revoked_at.is_none())
        .map(|device| json!({ "name": tidy(&device.name), "last_called": at(device.last_seen_at) }))
        .collect();
    Ok(json!({
        "now": here(&calendar, now),
        "sources": sources,
        "devices": devices,
        "notes": ["Michi looks for new Anki reviews by itself every 15 minutes, once the user has synced Anki. \
                   Telly, LearnFromGames, Blood Sentence Miner and Tidepool send by themselves if that is switched on in their settings. \
                   Any app’s file can be uploaded on Michi’s Settings page.",
                  "“devices” are only those with a token, mostly bots. Apps send without one."],
    }))
}
