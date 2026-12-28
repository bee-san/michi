//! Goals and the days they applied. totals.rs works out what counts towards
//! them, progress.rs how far they are, and milestones.rs what they led to.

use std::ops::RangeInclusive;

use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::model::{GoalKind, new_id, utc_text};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Goal {
    pub id: String,
    pub kind: GoalKind,
    /// `None` for all Japanese.
    pub activity_id: Option<String>,
    /// Minutes, days, cards or characters, as `kind` says.
    pub target: i64,
    /// The first day it applied.
    pub effective_from: NaiveDate,
    /// The first day it no longer applied. `None` if it still does.
    pub effective_to: Option<NaiveDate>,
}

impl Goal {
    pub fn applies_on(&self, day: NaiveDate) -> bool {
        self.effective_from <= day && self.effective_to.is_none_or(|end| day < end)
    }
}

impl GoalKind {
    /// Whether it can be for one activity.
    pub fn takes_activity(self) -> bool {
        matches!(self, Self::DailyMinutes | Self::WeeklyMinutes)
    }

    /// The targets that make sense.
    pub fn targets(self) -> RangeInclusive<i64> {
        match self {
            Self::DailyMinutes => 1..=24 * 60,
            Self::WeeklyMinutes => 1..=7 * 24 * 60,
            Self::WeeklyDays => 1..=7,
            Self::DailyCards => 1..=10_000,
            Self::DailyCharacters => 1..=1_000_000,
        }
    }
}

const COLUMNS: &str = "id, kind, activity_id, target, effective_from, effective_to";

fn goal_from(row: &Row<'_>) -> rusqlite::Result<Goal> {
    Ok(Goal {
        id: row.get(0)?,
        kind: row.get(1)?,
        activity_id: row.get(2)?,
        target: row.get(3)?,
        effective_from: row.get(4)?,
        effective_to: row.get(5)?,
    })
}

/// Every goal there has been, oldest first.
pub fn all(conn: &Connection) -> rusqlite::Result<Vec<Goal>> {
    conn.prepare_cached(&format!("SELECT {COLUMNS} FROM goals ORDER BY effective_from, id"))?
        .query_map([], goal_from)?
        .collect()
}

/// The goals that applied on a day.
pub fn goals_on(conn: &Connection, day: NaiveDate) -> rusqlite::Result<Vec<Goal>> {
    Ok(all(conn)?.into_iter().filter(|goal| goal.applies_on(day)).collect())
}

/// Sets a goal from today on, or ends it (no target). Days before today keep
/// the goal they had.
pub fn set(
    conn: &Connection,
    kind: GoalKind,
    activity_id: Option<&str>,
    target: Option<i64>,
    today: NaiveDate,
    now: DateTime<Utc>,
) -> rusqlite::Result<()> {
    let current = conn
        .prepare_cached(&format!(
            "SELECT {COLUMNS} FROM goals WHERE kind = ?1 AND activity_id IS ?2 AND effective_to IS NULL"
        ))?
        .query_row(params![kind, activity_id], goal_from)
        .optional()?;
    if let Some(goal) = current {
        if Some(goal.target) == target {
            return Ok(());
        }
        if goal.effective_from < today {
            conn.execute("UPDATE goals SET effective_to = ?2 WHERE id = ?1", params![goal.id, today])?;
        } else {
            // It never applied on an earlier day, so there is nothing to keep.
            conn.execute("DELETE FROM goals WHERE id = ?1", [goal.id])?;
        }
    }
    if let Some(target) = target {
        conn.execute(
            "INSERT INTO goals (id, kind, activity_id, target, effective_from, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![new_id(), kind, activity_id, target, today, utc_text(now)],
        )?;
    }
    Ok(())
}
