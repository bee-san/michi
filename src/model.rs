//! What the tables hold (docs/SCHEMA.md), as Rust types.

use chrono::{DateTime, SecondsFormat, Utc};
use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ToSql, ToSqlOutput, ValueRef};
use serde::{Deserialize, Serialize};

/// A new ID. UUIDv7, so rows made later sort later.
pub fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}

/// An instant as the database keeps it: UTC with milliseconds and a Z.
pub fn utc_text(at: DateTime<Utc>) -> String {
    at.to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// An enum kept in the database, and sent in JSON, as a fixed word.
macro_rules! words {
    ($(#[$meta:meta])* $name:ident { $($(#[$variant_meta:meta])* $variant:ident = $word:literal,)+ }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum $name {
            $($(#[$variant_meta])* #[serde(rename = $word)] $variant,)+
        }

        impl $name {
            pub const ALL: &[Self] = &[$(Self::$variant),+];

            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $word,)+
                }
            }

            pub fn parse(word: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|value| value.as_str() == word)
            }
        }

        impl ToSql for $name {
            fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
                Ok(self.as_str().into())
            }
        }

        impl FromSql for $name {
            fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
                Self::parse(value.as_str()?).ok_or(FromSqlError::InvalidType)
            }
        }
    };
}

words! {
    /// What made an entry.
    Source {
        /// Tidepool's rules for windows and sites.
        Auto = "auto",
        Anki = "anki",
        /// GameSentenceMiner.
        Gsm = "gsm",
        Telly = "telly",
        /// LearnFromGames.
        Lfg = "lfg",
        /// LearnFromGames Desktop. The ID is from its first name, and stays because the log has it.
        Bsm = "bsm",
        /// Gromit Reader.
        Gromit = "gromit",
        Toggl = "toggl",
        /// Added by hand.
        Added = "added",
        Timer = "timer",
    }
}

words! {
    /// Who can send data to `/ingest/{source}`.
    IngestSource {
        Anki = "anki",
        Gsm = "gsm",
        Telly = "telly",
        Lfg = "lfg",
        Gromit = "gromit",
        Tidepool = "tidepool",
        Bsm = "bsm",
    }
}

impl IngestSource {
    /// Whether the app also runs on phones, so that they can have it on several
    /// devices with a log each. The others are on their PC only.
    pub fn is_on_phones(self) -> bool {
        matches!(self, Self::Telly | Self::Lfg)
    }
}

words! {
    /// What a goal counts.
    GoalKind {
        DailyMinutes = "daily_minutes",
        WeeklyMinutes = "weekly_minutes",
        /// Days in a week that reach the daily goal.
        WeeklyDays = "weekly_days",
        DailyCards = "daily_cards",
        DailyCharacters = "daily_characters",
    }
}

words! {
    /// What a goal with an end counts.
    PlanKind {
        Minutes = "minutes",
        Characters = "characters",
        Cards = "cards",
        /// Words on their cards that they know.
        KnownWords = "known_words",
        /// Every character of one title.
        Title = "title",
    }
}

words! {
    /// What the length of a title to finish is in.
    PlanUnit {
        Characters = "characters",
        Minutes = "minutes",
        Episodes = "episodes",
    }
}

words! {
    /// Where a cover and facts come from.
    Origin {
        /// GameSentenceMiner, on their own machine.
        Gsm = "gsm",
        Jiten = "jiten",
        Vndb = "vndb",
        Tvmaze = "tvmaze",
        OpenLibrary = "openlibrary",
    }
}

words! {
    /// What there is to say about the cover of a title.
    Cover {
        /// From where the facts are, or from another source.
        Source = "source",
        /// Their own picture.
        Own = "own",
        /// They want none.
        None = "none",
    }
}

words! {
    /// How a title is going.
    Status {
        /// Also for what is watched or listened to.
        Reading = "reading",
        Finished = "finished",
        Paused = "paused",
        Dropped = "dropped",
    }
}

/// Whether an entry counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Hidden {
    #[default]
    No = 0,
    /// A copy of time that another entry already counts.
    Copy = 1,
    /// Deleted by them. Reading the source again must not bring it back.
    Deleted = 2,
}

impl ToSql for Hidden {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok((*self as i64).into())
    }
}

impl FromSql for Hidden {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        match value.as_i64()? {
            0 => Ok(Self::No),
            1 => Ok(Self::Copy),
            2 => Ok(Self::Deleted),
            other => Err(FromSqlError::OutOfRange(other)),
        }
    }
}

/// Something Japanese time is spent on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Activity {
    pub id: String,
    pub name: String,
    /// A chart palette slot, 0 to 7.
    pub colour: u8,
    /// Set on the six default activities, and what sources point at.
    pub builtin: Option<String>,
    pub position: i64,
    pub archived: bool,
}

/// One row of the log.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub id: String,
    pub activity_id: String,
    pub title: String,
    pub start_at: DateTime<Utc>,
    /// `None` while a timer runs, like `seconds`.
    pub end_at: Option<DateTime<Utc>>,
    pub utc_offset_min: i32,
    pub seconds: Option<f64>,
    pub chars: i64,
    pub lines: i64,
    pub cards_mined: i64,
    pub source: Source,
    /// The app that passed it on, if the source didn't send it itself.
    pub via: Option<String>,
    pub device_id: Option<String>,
    /// A JSON object.
    pub detail: Option<serde_json::Value>,
    pub edited: bool,
    pub hidden: Hidden,
    pub source_key: Option<String>,
    pub updated_at: DateTime<Utc>,
}

impl Entry {
    /// When it ended, or now for a running timer. Never before it started,
    /// also if the clock was put back.
    pub fn end_or(&self, now: DateTime<Utc>) -> DateTime<Utc> {
        self.end_at.unwrap_or(now).max(self.start_at)
    }
}
