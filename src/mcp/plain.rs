//! Days, spans and times the way people say them, and lengths the way they are
//! read out.

use chrono::{DateTime, Datelike, Days, NaiveDate, NaiveTime, Utc, Weekday};
use serde_json::{Value, json};

use crate::days::Calendar;
use crate::error::{Error, Result};
use crate::fields::{Fields, YEARS, refuse};
use crate::progress::length;
use crate::spans::Span;
use crate::totals::Log;

const SEND_A_DAY: &str =
    "Send “today”, “yesterday”, “3 days ago”, a weekday such as “monday”, or a date such as 2026-12-18.";

const SEND_A_SPAN: &str = "Send “this week”, “last week”, “this month”, “last month”, “this year”, “last year”, \
                           “last 7 days”, “all”, a month such as 2026-11, or a day. For other days, send “from” and “to”.";

const SEND_A_TIME: &str = "Send a time on a 24-hour clock, such as 21:30.";

/// `None` if nobody would call this a day.
fn day_from(text: &str, today: NaiveDate) -> Option<NaiveDate> {
    let text = text.trim().to_lowercase();
    if let Ok(day) = NaiveDate::parse_from_str(&text, "%Y-%m-%d") {
        return YEARS.contains(&day.year()).then_some(day);
    }
    match text.as_str() {
        "today" | "tonight" | "now" => return Some(today),
        "yesterday" | "last night" => return Some(today - Days::new(1)),
        "the day before yesterday" | "day before yesterday" => return Some(today - Days::new(2)),
        _ => {}
    }
    if let Some(number) = text.strip_suffix(" days ago").or(text.strip_suffix(" day ago")) {
        let number: u64 = number.trim().parse().ok()?;
        return today.checked_sub_days(Days::new(number)).filter(|day| YEARS.contains(&day.year()));
    }
    let (last, name) = match text.strip_prefix("last ") {
        Some(name) => (true, name),
        None => (false, text.strip_prefix("this ").or(text.strip_prefix("on ")).unwrap_or(&text)),
    };
    let weekday: Weekday = name.parse().ok()?;
    let ago = today.weekday().days_since(weekday);
    Some(today - Days::new(u64::from(if last && ago == 0 { 7 } else { ago })))
}

/// A day that isn't still to come.
pub fn day(fields: &mut Fields, name: &'static str, today: NaiveDate) -> Result<Option<NaiveDate>> {
    let Some(sent) = fields.text(name, 100)? else { return Ok(None) };
    let day = day_from(&sent, today).ok_or_else(|| refuse(name, &sent.into(), SEND_A_DAY))?;
    if day > today {
        return Err(Error::field(
            name,
            format!("{day} is still to come: today is {}. Send a day that has begun.", with_weekday(today)),
        ));
    }
    Ok(Some(day))
}

fn span_from(text: &str, log: &Log) -> Option<Span> {
    let today = log.today;
    if let Some(day) = day_from(text, today) {
        return Span::period("day", day);
    }
    let text = text.trim().to_lowercase().replace('_', " ");
    if let Some((year, month)) = text.split_once('-') {
        let day = NaiveDate::from_ymd_opt(year.parse().ok()?, month.parse().ok()?, 1)?;
        return Span::period("month", day).filter(|_| YEARS.contains(&day.year()));
    }
    if ["all", "all time", "ever", "everything"].contains(&text.as_str()) {
        return Some(Span::everything(log));
    }
    let (which, rest) = text.split_once(' ')?;
    if let Some(number) = rest.strip_suffix(" days")
        && ["last", "past"].contains(&which)
    {
        let number: u64 = number.trim().parse().ok().filter(|number| (1..=3660).contains(number))?;
        return Some(Span::between(today - Days::new(number - 1), today));
    }
    let this = Span::period(rest, today)?;
    match which {
        "this" => Some(this),
        "last" | "previous" => Span::period(rest, this.from - Days::new(1)),
        _ => None,
    }
}

/// The days in `span`, or in `from` and `to`. This week if nothing was sent.
pub fn span(fields: &mut Fields, log: &Log) -> Result<Span> {
    let sent = fields.text("span", 100)?;
    let from = day(fields, "from", log.today)?;
    let to = fields.text("to", 100)?;
    if sent.is_some() && (from.is_some() || to.is_some()) {
        return Err(Error::field("span", "“span” doesn’t go with “from” and “to”. Send one or the other."));
    }
    if let Some(sent) = sent {
        let span = span_from(&sent, log).ok_or_else(|| refuse("span", &sent.into(), SEND_A_SPAN))?;
        if span.from > log.today {
            return Err(Error::field(
                "span",
                format!(
                    "That is still to come: today is {}. Send days that have begun.",
                    with_weekday(log.today)
                ),
            ));
        }
        return Ok(span);
    }
    let Some(from) = from else {
        return match to {
            Some(_) => Err(Error::field("from", "“from” is missing. Send the first day too.")),
            None => span_from("this week", log).ok_or_else(|| Error::field("span", SEND_A_SPAN)),
        };
    };
    // An end that is still to come only means “until now”.
    let to = match to {
        Some(to) => {
            day_from(&to, log.today).ok_or_else(|| refuse("to", &to.into(), SEND_A_DAY))?.min(log.today)
        }
        None => log.today,
    };
    if to < from {
        return Err(Error::field("to", format!("“to” ({to}) is before “from” ({from}). Swap them.")));
    }
    Ok(Span::between(from, to))
}

pub fn clock(fields: &mut Fields, name: &'static str) -> Result<Option<NaiveTime>> {
    let Some(sent) = fields.text(name, 100)? else { return Ok(None) };
    let time =
        NaiveTime::parse_from_str(&sent, "%H:%M").or_else(|_| NaiveTime::parse_from_str(&sent, "%H:%M:%S"));
    time.map(Some).map_err(|_| refuse(name, &sent.into(), SEND_A_TIME))
}

/// “Friday 2026-12-18”.
pub fn with_weekday(day: NaiveDate) -> String {
    day.format("%A %Y-%m-%d").to_string()
}

/// “2026-12-18 21:30”, where they were.
pub fn local(at: DateTime<Utc>, offset_min: i32) -> String {
    (at.naive_utc() + chrono::Duration::minutes(offset_min.into())).format("%Y-%m-%d %H:%M").to_string()
}

pub fn here(calendar: &Calendar, at: DateTime<Utc>) -> String {
    local(at, calendar.offset_at(at))
}

/// Puts a length into an answer twice: as a number, and as text to say.
pub fn put_time(answer: &mut Value, seconds: i64) {
    answer["minutes"] = json!(seconds / 60);
    answer["time"] = json!(length(seconds / 60));
}

/// The longest text from another app that is passed on.
const LONGEST: usize = 200;

/// Text from other apps: on one line, and not endless.
pub fn tidy(text: &str) -> String {
    let line = |letter: char| if letter.is_control() { ' ' } else { letter };
    let mut short: String = text.chars().take(LONGEST).map(line).collect();
    if text.chars().nth(LONGEST).is_some() {
        short.push('…');
    }
    short
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_are_understood_the_way_people_say_them() {
        // A Friday.
        let today = "2026-12-18".parse().unwrap();
        for (text, expected) in [
            ("today", "2026-12-18"),
            (" Yesterday ", "2026-12-17"),
            ("3 days ago", "2026-12-15"),
            ("1 day ago", "2026-12-17"),
            ("friday", "2026-12-18"),
            ("last friday", "2026-12-11"),
            ("Monday", "2026-12-14"),
            ("last monday", "2026-12-14"),
            ("on sat", "2026-12-12"),
            ("2026-02-28", "2026-02-28"),
        ] {
            assert_eq!(day_from(text, today).map(|day| day.to_string()).as_deref(), Some(expected), "{text}");
        }
        for text in [
            "",
            "someday",
            "2026-02-30",
            "18/12/2026",
            "1999-01-01",
            "-1 days ago",
            "99999999 days ago",
            "last ",
        ] {
            assert_eq!(day_from(text, today), None, "{text}");
        }
    }

    #[test]
    fn text_from_other_apps_is_one_short_line() {
        assert_eq!(tidy("こころ\nx\u{7}"), "こころ x ");
        assert_eq!(tidy(&"あ".repeat(300)).chars().count(), LONGEST + 1);
    }
}
