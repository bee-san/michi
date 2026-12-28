//! Stretches of days: a day, a week, a month, a year, everything, or from one
//! day to another, each with the stretch before it to compare with.

use chrono::{Datelike, Days, Months, NaiveDate};

use crate::days::week_start;
use crate::totals::Log;

/// Days next to each other, both ends included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub from: NaiveDate,
    pub to: NaiveDate,
    /// The first and last day of the one before. `None` if this is everything.
    pub before: Option<(NaiveDate, NaiveDate)>,
}

/// The first and last day of the period of this kind that a day is in.
pub fn period(range: &str, day: NaiveDate) -> Option<(NaiveDate, NaiveDate)> {
    let (from, next) = match range {
        "day" => (day, day + Days::new(1)),
        "week" => (week_start(day), week_start(day) + Days::new(7)),
        "month" => (day.with_day(1)?, day.with_day(1)? + Months::new(1)),
        "year" => (day.with_ordinal(1)?, day.with_ordinal(1)? + Months::new(12)),
        _ => return None,
    };
    Some((from, next - Days::new(1)))
}

impl Span {
    /// The `day`, `week`, `month` or `year` a day is in.
    pub fn period(range: &str, day: NaiveDate) -> Option<Self> {
        let (from, to) = period(range, day)?;
        Some(Self { from, to, before: period(range, from - Days::new(1)) })
    }

    /// From one day to another. The one before has as many days.
    pub fn between(from: NaiveDate, to: NaiveDate) -> Self {
        let end = from - Days::new(1);
        Self { from, to, before: Some((end - (to - from), end)) }
    }

    /// From the first day with anything on it until today.
    pub fn everything(log: &Log) -> Self {
        Self { from: log.first_day().unwrap_or(log.today).min(log.today), to: log.today, before: None }
    }

    /// How many of its days have come, today included.
    pub fn days_so_far(&self, today: NaiveDate) -> i64 {
        ((self.to.min(today) - self.from).num_days() + 1).max(0)
    }

    /// What the one before had when it was as old as this one is now. `None`
    /// if this one is over, or if there is none before.
    pub fn seconds_before_at_same_point(&self, log: &Log) -> Option<i64> {
        let (from, to) = self.before?;
        (self.from..=self.to).contains(&log.today).then(|| log.seconds_at_same_point(from, to, self.from))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_span_comes_with_the_one_before() {
        let day = |text: &str| text.parse::<NaiveDate>().unwrap();
        let span = |from, to, before: (&str, &str)| Span {
            from: day(from),
            to: day(to),
            before: Some((day(before.0), day(before.1))),
        };
        assert_eq!(
            Span::period("month", day("2026-03-31")),
            Some(span("2026-03-01", "2026-03-31", ("2026-02-01", "2026-02-28")))
        );
        assert_eq!(
            Span::between(day("2026-12-12"), day("2026-12-18")),
            span("2026-12-12", "2026-12-18", ("2026-12-05", "2026-12-11"))
        );
        assert_eq!(
            Span::between(day("2026-12-18"), day("2026-12-18")).before,
            Some((day("2026-12-17"), day("2026-12-17")))
        );
        assert_eq!(Span::period("decade", day("2026-12-18")), None);
    }
}
