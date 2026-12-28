//! The tools: what each is called, what a model reads about it, and what it
//! takes. The words here decide whether a model picks the right one, so try
//! them on a real one after a change (docs/MCP.md, “Try it with a model”).

use std::sync::Arc;

use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use rmcp::model::{JsonObject, Tool, ToolAnnotations};
use rusqlite::Connection;
use serde_json::{Value, json};

use super::{change, look};
use crate::error::{Error, Result};
use crate::fields::Fields;
use crate::model::Activity;

type Run = fn(&mut Connection, DateTime<Utc>, Option<String>, Fields) -> Result<Value>;

pub struct Kind {
    name: &'static str,
    title: &'static str,
    pub only_reads: bool,
    /// Whether it can replace or take away something that is there.
    destructive: bool,
    pub run: Run,
}

const fn reads(name: &'static str, title: &'static str, run: Run) -> Kind {
    Kind { name, title, only_reads: true, destructive: false, run }
}

const fn adds(name: &'static str, title: &'static str, run: Run) -> Kind {
    Kind { name, title, only_reads: false, destructive: false, run }
}

const fn changes(name: &'static str, title: &'static str, run: Run) -> Kind {
    Kind { name, title, only_reads: false, destructive: true, run }
}

static KINDS: [Kind; 14] = [
    reads("today", "Today and the streak", look::today),
    reads("summary", "Totals of a week, a month or any days", look::summary),
    reads("entries", "The entries of one day", look::entries),
    reads("goals", "Goals and how far they are", look::goals),
    reads("achievements", "Achievements", look::achievements),
    reads("data_sources", "When each app last sent data", look::data_sources),
    adds("log_time", "Log study time", change::log_time),
    adds("start_timer", "Start the timer", change::start_timer),
    adds("stop_timer", "Stop the timer", change::stop_timer),
    changes("change_entry", "Correct an entry", change::change_entry),
    changes("remove_entry", "Remove an entry", change::remove_entry),
    adds("restore_entry", "Bring back a removed entry", change::restore_entry),
    changes("set_goal", "Set or change a goal", change::set_goal),
    changes("end_goal", "End a goal", change::end_goal),
];

pub fn find(name: &str) -> Result<&'static Kind> {
    KINDS.iter().find(|kind| kind.name == name).ok_or_else(|| {
        let names: Vec<_> = KINDS.iter().map(|kind| kind.name).collect();
        Error::new(
            StatusCode::NOT_FOUND,
            format!("There is no tool “{name}”. Use one of {}.", names.join(", ")),
        )
    })
}

pub fn only_reads(name: &str) -> bool {
    find(name).is_ok_and(|kind| kind.only_reads)
}

/// What belongs to each activity a new database has.
fn what_it_is(builtin: Option<&str>) -> &'static str {
    match builtin {
        Some("anki") => " (flashcard reviews)",
        Some("visual_novels") => " (visual novels and every other game)",
        Some("reading") => " (books, manga, articles)",
        Some("watching") => " (anime, films, YouTube)",
        Some("listening") => " (podcasts, audiobooks, music)",
        Some("study") => " (lessons with a tutor or teacher, grammar, textbooks)",
        _ => "",
    }
}

const DAY: &str =
    "“today”, “yesterday”, “3 days ago”, a weekday such as “monday” (the last one), or 2026-12-18";
const CLOCK: &str = "The user's local time on a 24-hour clock, such as 21:30. Times after midnight and before the day ends \
                     (01:30) belong to the night at the end of that day";

fn text(description: impl Into<String>) -> Value {
    json!({ "type": "string", "description": description.into() })
}

fn whole(from: i64, to: i64, description: &str) -> Value {
    json!({ "type": "integer", "minimum": from, "maximum": to, "description": description })
}

fn describe(name: &str, kinds: &str) -> (&'static str, Value, &'static [&'static str]) {
    let kind = || text(format!("What it was: {kinds}."));
    let only = || text(format!("Only this kind: {kinds}."));
    let id = || text("The whole “id” of the entry, from “today” or “entries”.");
    let goal = || {
        json!({
            "type": "string",
            "enum": ["daily_minutes", "weekly_minutes", "weekly_days", "daily_cards", "daily_characters"],
            "description": "daily_minutes is the main goal, which the streak counts. weekly_days is how many days \
                            a week reach it. daily_cards are Anki cards.",
        })
    };
    let for_kind = || {
        text(format!(
            "Only for a goal about one kind of study, with daily_minutes or weekly_minutes: {kinds}. \
             Leave it out for all Japanese together."
        ))
    };
    match name {
        "today" => (
            "How today is going: study time so far, today's goal and what is left, this week, the streak, Anki \
             cards reviewed, characters read, the running timer, and today's entries with their IDs. Use it for \
             “how am I doing?”, “did I hit my goal?”, “what's my streak?” and “is the timer running?”.",
            json!({}),
            &[],
        ),
        "summary" => (
            "Totals for one day or many, compared with the same length of time before: study time, characters, \
             Anki cards, by kind and by title, best day, days at goal. Use it for “how much did I read this \
             week?”, “what did I read?”, “how long have I spent on Persona?” (span “all”, title “Persona”), \
             “was November better than October?” and “when did I last read こころ?”. Up to 14 days are also \
             listed one by one.",
            json!({
                "span": text("“this week” (from Monday), “last week”, “this month”, “last month”, “this year”, \
                              “last year”, “last 7 days”, “last 30 days”, “all”, a month such as 2026-11, or a \
                              day such as “yesterday”. Without it and without from: this week."),
                "from": text(format!("The first day, in place of span: {DAY}.")),
                "to": text("The last day. Today if left out."),
                "kind": text(format!(
                    "Only if the user names one kind. Leave it out for “how much did I read?”: visual novels and games are \
                     reading too. One of {kinds}."
                )),
                "title": text("Only titles with these words in them. Adds “matching” with their total. Titles are \
                               as the apps have them, often in Japanese."),
            }),
            &[],
        ),
        "entries" => (
            "The single entries of one day with their IDs, times, titles and which app they came from. Use it to \
             find the entry the user wants to correct or remove, and for “what did I do yesterday evening?”.",
            json!({
                "day": text(format!("{DAY}. Today if left out.")),
                "kind": only(),
                "title": text("Only titles with these words in them."),
                "skip": whole(0, 10_000, "Leave out this many from the start, to see the rest of a long day."),
            }),
            &[],
        ),
        "goals" => (
            "Every goal with how far it is and what is left, the streak and the longest one, this week's pace, \
             the best day and week, the next milestones, goals with an end and what they mean each day, around \
             when the next round number comes, and rest days. Use it for “what are my goals?” and “how far am I \
             from my weekly goal?”.",
            json!({}),
            &[],
        ),
        "achievements" => (
            "What the user has earned, with the day of each, and how far the next ones are: hours, characters, words, \
             kanji, Anki, days, titles and a few moments. Use it for “what have I earned?”, “when did I reach \
             1,000 hours?” and “what's my next achievement?”. An earned one stays for good.",
            json!({}),
            &[],
        ),
        "data_sources" => (
            "When Anki and the other apps (GameSentenceMiner, Telly, LearnFromGames, Blood Sentence Miner, Gromit Reader, Tidepool) \
             last sent data, whether that worked, and when each bot last called. Use it when numbers seem to \
             be missing or the user asks when something last synced.",
            json!({}),
            &[],
        ),
        "log_time" => (
            "Add study time that has already happened, such as “log 40 minutes of Persona” or “log our 30 minute \
             lesson”. Without a start or end time it goes into the latest free time of the day. If the user doesn't \
             say how long it was, ask them. Don't add time an app has logged already. Calling it again with the \
             same values within 10 minutes adds nothing, so a retry is safe.",
            json!({
                "kind": kind(),
                "title": text("The name of the novel, game, show, podcast or lesson. Use the name earlier entries have, if there are any."),
                "minutes": whole(1, 1440, "How long it was, in minutes."),
                "day": text(format!("{DAY}. Today if left out.")),
                "start_time": text(format!("{CLOCK}. Only if they say when.")),
                "end_time": text("The same for the end. Two of minutes, start_time and end_time are enough."),
                "characters": whole(0, 10_000_000, "Japanese characters read, if they say so."),
                "again": json!({
                    "type": "boolean",
                    "description": "true only if the user really did the same thing twice and Michi answered already_logged.",
                }),
            }),
            &["kind"],
        ),
        "start_timer" => (
            "Start timing study that begins now. Only one timer runs at a time. For time that is over, use \
             log_time.",
            json!({ "kind": kind(), "title": text("The name of the novel, game, show, podcast or lesson.") }),
            &["kind"],
        ),
        "stop_timer" => ("Stop the running timer and log its time. Says how long it was.", json!({}), &[]),
        "change_entry" => (
            "Correct one entry: its length, times, day, title, kind or characters. Send only what changes. \
             Answers with the entry before and after. Ask the user first, unless they have just asked for this change.",
            json!({
                "id": id(),
                "kind": text(format!("The new kind: {kinds}.")),
                "title": text("The new title."),
                "minutes": whole(1, 1440, "The new length. The start stays, or the end if it would be in the future."),
                "day": text(format!("Move it to this day, at the same time and with the same length: {DAY}.")),
                "start_time": text(format!("The new start. Without minutes or day, the end stays. {CLOCK}.")),
                "end_time": text("The new end. Without minutes or day, the start stays."),
                "characters": whole(0, 10_000_000, "The new number of characters."),
            }),
            &["id"],
        ),
        "remove_entry" => (
            "Remove one entry, so its time no longer counts. Answers with the entry as it was; restore_entry \
             brings it back. Ask the user first, unless they have just asked to remove exactly this one.",
            json!({ "id": id() }),
            &["id"],
        ),
        "restore_entry" => (
            "Bring back an entry that remove_entry removed.",
            json!({ "id": text("The “id” that remove_entry answered with.") }),
            &["id"],
        ),
        "set_goal" => (
            "Set a goal, or change its target, from today on. Earlier days keep the goal they had. “2 hours a day” \
             is daily_minutes 120, “10 hours a week” is weekly_minutes 600, “5 days a week” is weekly_days 5. \
             Answers with the goal before and after.",
            json!({
                "goal": goal(),
                "target": whole(1, 1_000_000, "In the unit of the goal: minutes, days, cards or characters."),
                "for_kind": for_kind(),
            }),
            &["goal", "target"],
        ),
        "end_goal" => (
            "End a goal, so that it no longer applies from today. Earlier days keep it. Ask the user first, unless \
             they have just asked to end exactly this one. To change a target, use set_goal.",
            json!({ "goal": goal(), "for_kind": for_kind() }),
            &["goal"],
        ),
        _ => unreachable!("every tool has a description"),
    }
}

/// Every tool, with the activities they have now in the descriptions.
pub fn tools(activities: &[Activity]) -> Vec<Tool> {
    let kinds: Vec<_> = activities
        .iter()
        .filter(|activity| !activity.archived)
        .map(|activity| format!("“{}”{}", activity.name, what_it_is(activity.builtin.as_deref())))
        .collect();
    let kinds = kinds.join(", ");
    KINDS
        .iter()
        .map(|kind| {
            let (description, properties, required) = describe(kind.name, &kinds);
            let schema = json!({
                "type": "object",
                "properties": properties,
                "required": required,
                "additionalProperties": false,
            });
            let Value::Object(schema) = schema else { unreachable!("it is an object") };
            let schema: Arc<JsonObject> = Arc::new(schema);
            let annotations = ToolAnnotations::with_title(kind.title)
                .read_only(kind.only_reads)
                .destructive(kind.destructive)
                // Every one of them can be sent twice without doing it twice.
                .idempotent(true)
                .open_world(false);
            Tool::new(kind.name, description, schema).with_title(kind.title).with_annotations(annotations)
        })
        .collect()
}
