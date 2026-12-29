//! Reads the fields of a request, from JSON or from the address, so that every
//! refusal names the field, shows what was sent and says what to send.

use std::collections::HashMap;
use std::ops::RangeInclusive;

use axum::http::StatusCode;
use chrono::{DateTime, Datelike, NaiveDate, SubsecRound, Utc};
use serde_json::{Map, Value};

use crate::error::{Error, Result};

/// A moment as a device sent it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sent {
    pub at: DateTime<Utc>,
    /// Minutes ahead of UTC. `None` if the time ended with a Z, which says
    /// when something was but not where.
    pub offset: Option<i32>,
}

/// Fields are taken one by one. [`Fields::finish`] then refuses any that are
/// left, so a misspelt name isn't dropped without a word. `null` is the same
/// as leaving a field out.
pub struct Fields {
    values: Map<String, Value>,
    known: Vec<&'static str>,
}

impl Fields {
    fn new(values: Map<String, Value>) -> Self {
        Self { values, known: Vec::new() }
    }

    /// An empty body has no fields.
    pub fn from_json(body: &[u8]) -> Result<Self> {
        let refuse = |message: String| Err(Error::new(StatusCode::BAD_REQUEST, message));
        if body.trim_ascii().is_empty() {
            return Ok(Self::new(Map::new()));
        }
        match serde_json::from_slice(body) {
            Ok(Value::Object(values)) => Ok(Self::new(values)),
            Ok(_) => refuse("The body isn’t a JSON object. Send one, such as {\"minutes\": 25}.".into()),
            Err(error) => {
                refuse(format!("The body isn’t valid JSON: {error}. Check the quotes and commas there."))
            }
        }
    }

    pub fn from_query(query: HashMap<String, String>) -> Self {
        Self::new(query.into_iter().map(|(name, value)| (name, value.into())).collect())
    }

    /// One object from the list in the field `list`.
    pub fn from_item(item: Value, list: &str) -> Result<Self> {
        match item {
            Value::Object(values) => Ok(Self::new(values)),
            other => {
                Err(Error::field(list, format!("“{list}” has {} in it. Send only objects.", shown(&other))))
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    /// Whether a field was sent as `null`, for where that says something.
    pub fn is_null(&self, name: &str) -> bool {
        self.values.get(name) == Some(&Value::Null)
    }

    /// Whether a field is just this word, which then stands for its value.
    pub fn says(&mut self, name: &'static str, word: &str) -> bool {
        let said = self.values.get(name).and_then(Value::as_str) == Some(word);
        if said {
            self.values.shift_remove(name);
        }
        said
    }

    /// Reads a field with `read`, or refuses it with `what` to send.
    fn read<T>(
        &mut self,
        name: &'static str,
        what: &str,
        read: impl Fn(&Value) -> Option<T>,
    ) -> Result<Option<T>> {
        self.known.push(name);
        match self.values.shift_remove(name).filter(|value| !value.is_null()) {
            None => Ok(None),
            Some(value) => read(&value).map(Some).ok_or_else(|| refuse(name, &value, what)),
        }
    }

    /// Text without the spaces around it, at most `max` characters.
    pub fn text(&mut self, name: &'static str, max: usize) -> Result<Option<String>> {
        let what = format!("Send text of at most {max} characters.");
        self.read(name, &what, |value| {
            let text = value.as_str()?.trim();
            (text.chars().count() <= max && !text.contains('\0')).then(|| text.to_owned())
        })
    }

    pub fn whole(&mut self, name: &'static str, range: RangeInclusive<i64>) -> Result<Option<i64>> {
        let what = format!("Send a whole number from {} to {}.", range.start(), range.end());
        self.read(name, &what, |value| value.as_i64().filter(|number| range.contains(number)))
    }

    pub fn yes_no(&mut self, name: &'static str) -> Result<Option<bool>> {
        self.read(name, "Send true or false.", Value::as_bool)
    }

    pub fn list(&mut self, name: &'static str) -> Result<Option<Vec<Value>>> {
        self.read(name, "Send a list.", |value| value.as_array().cloned())
    }

    pub fn day(&mut self, name: &'static str) -> Result<Option<NaiveDate>> {
        self.read(name, SEND_A_DAY, |value| parse_day(value.as_str()?))
    }

    /// A moment. It has to say its offset from UTC, or nobody knows when it was.
    pub fn time(&mut self, name: &'static str) -> Result<Option<Sent>> {
        let what = "Send a time with its offset from UTC, such as 2026-12-18T13:05:00+00:00.";
        self.read(name, what, |value| {
            let text = value.as_str()?;
            let time = DateTime::parse_from_rfc3339(text).ok()?;
            let offset = time.offset().local_minus_utc() / 60;
            (YEARS.contains(&time.year()) && (-720..=840).contains(&offset)).then(|| Sent {
                at: time.to_utc().trunc_subsecs(3),
                offset: (!text.ends_with(['Z', 'z'])).then_some(offset),
            })
        })
    }

    /// Refuses fields nobody took.
    pub fn finish(self) -> Result<()> {
        let Some(name) = self.values.keys().next() else { return Ok(()) };
        let known: Vec<_> = self.known.iter().map(|name| format!("“{name}”")).collect();
        let what = if known.is_empty() {
            "This call takes no fields.".to_owned()
        } else {
            format!("This call takes {}.", known.join(", "))
        };
        Err(Error::field(name, format!("There is no field “{name}” here. {what}")))
    }
}

/// Days and times in other years are mistakes. These are also far enough from
/// the ends of the calendar that adding to them can't fail.
pub const YEARS: RangeInclusive<i32> = 2000..=2100;

const SEND_A_DAY: &str = "Send a day from 2000 to 2100, such as 2026-12-18.";

fn parse_day(text: &str) -> Option<NaiveDate> {
    let day = NaiveDate::parse_from_str(text, "%Y-%m-%d").ok()?;
    (text.len() == 10 && YEARS.contains(&day.year())).then_some(day)
}

/// A day that is part of the address.
pub fn day_in_address(text: &str) -> Result<NaiveDate> {
    parse_day(text).ok_or_else(|| refuse("day", &text.into(), SEND_A_DAY))
}

/// Refuses a field that has to be there and isn't.
pub fn need<T>(value: Option<T>, name: &str, what: &str) -> Result<T> {
    value.ok_or_else(|| Error::field(name, format!("“{name}” is missing. {what}")))
}

pub fn refuse(name: &str, value: &Value, what: &str) -> Error {
    Error::field(name, format!("“{name}” is {}. {what}", shown(value)))
}

/// A value for an error message, cut if it is long.
pub fn shown(value: &Value) -> String {
    let text = match value {
        Value::String(text) if text.is_empty() => return "empty".to_owned(),
        Value::String(text) => format!("“{text}”"),
        Value::Array(_) => return "a list".to_owned(),
        Value::Object(_) => return "an object".to_owned(),
        other => other.to_string(),
    };
    if text.chars().count() <= 60 {
        return text;
    }
    let start: String = text.chars().take(60).collect();
    format!("{start}…” ({} characters)", text.chars().count() - 2)
}
