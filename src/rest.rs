//! Rest days: days they chose that don't end a streak (docs/GOALS.md).

use chrono::{Days, NaiveDate};
use rusqlite::{Connection, params};
use serde::Serialize;

/// Days in a row with the same note.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Rest {
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub days: i64,
    pub note: String,
}

/// Every rest day, oldest first.
pub fn days(conn: &Connection) -> rusqlite::Result<Vec<(NaiveDate, String)>> {
    conn.prepare_cached("SELECT day, note FROM rest_days ORDER BY day")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect()
}

/// The same as spans, the latest first.
pub fn spans(days: Vec<(NaiveDate, String)>) -> Vec<Rest> {
    let mut spans: Vec<Rest> = Vec::new();
    for (day, note) in days {
        match spans.last_mut() {
            Some(last) if last.note == note && last.to + Days::new(1) == day => {
                last.to = day;
                last.days += 1;
            }
            _ => spans.push(Rest { from: day, to: day, days: 1, note }),
        }
    }
    spans.reverse();
    spans
}

/// Makes each of these days a rest day, or an ordinary one again (no note).
/// Both ends included.
pub fn set(conn: &Connection, from: NaiveDate, to: NaiveDate, note: Option<&str>) -> rusqlite::Result<()> {
    let Some(note) = note else {
        conn.execute("DELETE FROM rest_days WHERE day BETWEEN ?1 AND ?2", params![from, to])?;
        return Ok(());
    };
    let mut put = conn.prepare_cached(
        "INSERT INTO rest_days (day, note) VALUES (?1, ?2) ON CONFLICT DO UPDATE SET note = excluded.note",
    )?;
    for day in from.iter_days().take_while(|day| *day <= to) {
        put.execute(params![day, note])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_in_a_row_with_one_note_are_one_span() {
        let days = [("2026-05-31", "Exams"), ("2026-06-01", "Exams"), ("2026-06-02", ""), ("2026-06-04", "")];
        let days = days.map(|(day, note)| (day.parse().unwrap(), note.to_owned())).to_vec();
        let found: Vec<_> = spans(days)
            .into_iter()
            .map(|rest| (rest.from.to_string(), rest.to.to_string(), rest.days, rest.note))
            .collect();
        let expected = [
            ("2026-06-04", "2026-06-04", 1, ""),
            ("2026-06-02", "2026-06-02", 1, ""),
            ("2026-05-31", "2026-06-01", 2, "Exams"),
        ];
        assert_eq!(found, expected.map(|(from, to, days, note)| (from.into(), to.into(), days, note.into())));
    }
}
